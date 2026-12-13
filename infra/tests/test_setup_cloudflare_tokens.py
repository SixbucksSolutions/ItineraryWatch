"""Tests of the setup command's Cloudflare token helpers (E0.10-T02-S02, D168, D179, D181).

RFC 2119 keywords; the capitals are load-bearing. No test reaches Cloudflare: `CloudflareAccount`
below is a small account that answers through `tests/setup_fakes.FakeCloudflare`, in Cloudflare's
documented shapes, each cited beside its route. It also checks who asks, as Cloudflare does: the
owner's token is good for `/user/tokens*` only, the lookup token for the zone and Workers reads, and
the setup token for its zone's DNS records, so that a call made with the wrong token stops the test.
The other two test files of the story build on it.

Every id is plainly false (32 hex digits of a pattern), every token value is made up, and the only
domain is `example.com`. **No token value MAY reach an output, an exception or the saved file**, and
`assert_no_values` searches for them.
"""

import io
import itertools
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from typing import TYPE_CHECKING

import httpx
import pytest

from itinerarywatch_setup.cloudflare_tokens import (
    delete_token,
    find_token,
    list_tokens,
    mint_token,
    permission_group_ids,
    roll_token,
)
from itinerarywatch_setup.errors import CheckRefused, CommandError, ProviderRefused
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import (
    Aws,
    Cdk,
    Clerk,
    Cloudflare,
    Gh,
    Providers,
    cloudflare_factory,
)
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stages import Context
from tests.setup_fakes import (
    CloudflareRequest,
    FakeCloudflare,
    FakeGh,
    FakeRunner,
    cloudflare_refusal,
    cloudflare_success,
)
from tests.setup_rig import owner_values

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable
    from pathlib import Path

    from itinerarywatch_setup.dns import DnsWriterFactory

DOMAIN = "example.com"
OTHER_DOMAIN = "other.example.com"
# The owner's "Create additional tokens" token: made up, and good for `/user/tokens*` only.
OWNER_TOKEN = "made-up-owner-token-0001"  # noqa: S105 - A placeholder, never a real token.
ZONE_ID = "a" * 28 + "0001"
OTHER_ZONE_ID = "c" * 28 + "0003"
ACCOUNT_ID = "b" * 28 + "0002"
MARK = f"itinerarywatch {DOMAIN}"
FORK = "example-owner/example-fork"
STEP = "cloudflare"
# The resource keys of Cloudflare's "Create API tokens via API" page
# (https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/).
ZONE_KEY = f"com.cloudflare.api.account.zone.{ZONE_ID}"
ACCOUNT_KEY = f"com.cloudflare.api.account.{ACCOUNT_ID}"
EVERY_ZONE = "com.cloudflare.api.account.zone.*"
EVERY_ACCOUNT = "com.cloudflare.api.account.*"
# The permission groups' names, as the permission groups page lists them; the ids are made up.
GROUP_NAMES = (
    "DNS Read",
    "DNS Write",
    "Zone Read",
    "Zone Settings Write",
    "Account Settings Read",
    "Account Settings Write",
    "Workers Scripts Read",
    "Workers Scripts Write",
    "Workers Routes Write",
    "User Details Read",
)
GROUP_IDS = {name: f"{index:032x}" for index, name in enumerate(GROUP_NAMES, start=1)}
LOOKUP_NAME = f"itinerarywatch-lookup {DOMAIN}"
SETUP_NAME = f"itinerarywatch-setup {DOMAIN}"
DNS_NAME = f"itinerarywatch-dns {DOMAIN}"
WORKERS_NAME = f"itinerarywatch-workers {DOMAIN}"
# Tokens that are not the command's: Terry's own bare names, and another domain's.
FOREIGN_NAMES = (
    "itinerarywatch-dns",
    "itinerarywatch-workers",
    "itinerarywatch-lookup",
    "itinerarywatch-setup",
    f"itinerarywatch-dns {OTHER_DOMAIN}",
    f"itinerarywatch-workers {OTHER_DOMAIN}",
    f"itinerarywatch-lookup {OTHER_DOMAIN}",
    f"itinerarywatch-setup {OTHER_DOMAIN}",
    f"{DNS_NAME} extra",
    "my laptop",
)
DNS_PAGE = 100
LOOKUP_MINUTES = 15
SETUP_MINUTES = 120
EXPIRY_SLACK = timedelta(minutes=3)


def as_dict(value: object) -> dict[str, object]:
    """Return `value` as a dict, failing the test when it is not one."""
    assert isinstance(value, dict)
    return {str(key): item for key, item in value.items()}


def as_list(value: object) -> list[object]:
    """Return `value` as a list, failing the test when it is not one."""
    assert isinstance(value, list)
    return value


def grants(body: object) -> set[tuple[str, str, str]]:
    """Flatten a token's policies into `(resource key, resource value, permission group id)`.

    Each policy MUST allow, as the create-via-API page's example does.
    """
    found: set[tuple[str, str, str]] = set()
    for policy in as_list(as_dict(body).get("policies")):
        policy_dict = as_dict(policy)
        assert policy_dict["effect"] == "allow"
        for key, value in as_dict(policy_dict["resources"]).items():
            for group in as_list(policy_dict["permission_groups"]):
                found.add((key, str(value), str(as_dict(group)["id"])))
    return found


def wanted(*pairs: tuple[str, str]) -> set[tuple[str, str, str]]:
    """Return the grants of `(resource key, group name)` pairs, each on the resource `*`."""
    return {(key, "*", GROUP_IDS[name]) for key, name in pairs}


def assert_expires_in(body: object, minutes: int) -> None:
    """Fail unless the body's `expires_on` is ISO 8601 in UTC, `minutes` ahead of now."""
    expires = as_dict(body).get("expires_on")
    assert isinstance(expires, str)
    assert expires.endswith("Z")
    ahead = datetime.fromisoformat(expires) - datetime.now(UTC)
    assert abs(ahead - timedelta(minutes=minutes)) < EXPIRY_SLACK


@dataclass
class TokenRecord:
    """One token the account holds, with the secret value it was given."""

    id: str
    name: str
    value: str
    body: dict[str, object] | None = None


@dataclass
class CloudflareAccount:
    """An account that answers as Cloudflare's documented API does, and checks who asks.

    Attributes:
        fake: The `FakeCloudflare` it routes through; its `requests` hold every request.
        owner_token: The owner's token, good for `/user/tokens*` only.
        tokens: The tokens it holds, by id; a made one holds its value, which only a mint or a
            roll tells.
        issued: Every value ever given, by the token's name, so that a test can search for them.
        owner_status: What `GET /user/tokens/verify` gives as the owner's token's status.
        zones: What `GET /zones` lists.
        scripts: The names of the Workers in the account.
        domains: The account's Workers custom domains.
        records: The DNS records, by zone id.
        sloppy_comment_filter: Whether a listing by comment returns every record whose comment
            contains the words asked for, so that a writer's second look at the comment is tried.
    """

    fake: FakeCloudflare = field(default_factory=FakeCloudflare)
    owner_token: str = OWNER_TOKEN
    tokens: dict[str, TokenRecord] = field(default_factory=dict)
    issued: dict[str, str] = field(default_factory=dict)
    owner_status: str = "active"
    zones: list[dict[str, object]] = field(default_factory=list)
    scripts: list[str] = field(default_factory=list)
    domains: list[dict[str, str]] = field(default_factory=list)
    records: dict[str, list[dict[str, object]]] = field(default_factory=dict)
    sloppy_comment_filter: bool = False
    _live: dict[str, str] = field(default_factory=dict)
    _serial: itertools.count[int] = field(default_factory=lambda: itertools.count(1))

    def __post_init__(self) -> None:
        """Hold one zone, `example.com`, and answer every route that does not name an id."""
        self.zones.append(
            {"id": ZONE_ID, "name": DOMAIN, "account": {"id": ACCOUNT_ID, "name": "Example"}}
        )
        self.records.setdefault(ZONE_ID, [])
        fake = self.fake
        # https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/verify/
        fake.route("GET", "/user/tokens/verify", self._verify)
        # https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/list/
        fake.route("GET", "/user/tokens", self._list_tokens)
        # https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/create/
        fake.route("POST", "/user/tokens", self.create_token)
        # https://developers.cloudflare.com/api/resources/user/subresources/tokens/subresources/permission_groups/methods/list/
        fake.route("GET", "/user/tokens/permission_groups", self._permission_groups)
        # https://developers.cloudflare.com/api/resources/zones/methods/list/
        fake.route("GET", "/zones", self._list_zones)
        # https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/list/
        fake.route("GET", f"/accounts/{ACCOUNT_ID}/workers/scripts", self._list_scripts)
        # https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/list/
        fake.route("GET", f"/accounts/{ACCOUNT_ID}/workers/domains", self._list_domains)
        self.add_zone_routes(ZONE_ID)

    def add_zone_routes(self, zone_id: str) -> None:
        """Answer the DNS records' list and create routes of a zone."""
        self.records.setdefault(zone_id, [])
        path = f"/zones/{zone_id}/dns_records"
        # https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/list/
        self.fake.route("GET", path, lambda request: self._list_records(zone_id, request))
        # https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/create/
        self.fake.route("POST", path, lambda request: self._create_record(zone_id, request))

    # Who asks.

    def role_of(self, authorization: str | None) -> str | None:
        """Return `owner`, or the name of the token whose value was sent, or `None`."""
        bearer = (authorization or "").removeprefix("Bearer ")
        if bearer == self.owner_token:
            return "owner"
        return self.issued.get(bearer)

    def _granted(self, request: httpx.Request, key: str, group: str) -> bool:
        bearer = request.headers.get("Authorization", "").removeprefix("Bearer ")
        token_id = self._live.get(bearer)
        if token_id is None or self.tokens[token_id].body is None:
            return False
        return (key, "*", GROUP_IDS[group]) in grants(self.tokens[token_id].body)

    def _is_owner(self, request: httpx.Request) -> bool:
        return bool(request.headers.get("Authorization") == f"Bearer {self.owner_token}")

    @staticmethod
    def _denied() -> httpx.Response:
        # Cloudflare's own words for a token that lacks the right
        # (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/).
        return cloudflare_refusal([(10000, "Authentication error")], status=403)

    @staticmethod
    def _missing(what: str) -> httpx.Response:
        return cloudflare_refusal([(7003, f"No route for {what}")], status=404)

    # The tokens.

    def add_token(
        self, name: str, *, body: dict[str, object] | None = None, value: str | None = None
    ) -> TokenRecord:
        """Make the account hold a token named `name`, as an earlier run or the owner made it."""
        number = next(self._serial)
        token_id = f"{0x1000 + number:032x}"
        secret = value or f"not-a-real-value-{number:04d}"
        record = TokenRecord(token_id, name, secret, body)
        self.tokens[token_id] = record
        self.issued[secret] = name
        self._live[secret] = token_id
        self.fake.route("DELETE", f"/user/tokens/{token_id}", self._delete_token(token_id))
        self.fake.route("PUT", f"/user/tokens/{token_id}/value", self._roll_token(token_id))
        return record

    def named(self, name: str) -> list[TokenRecord]:
        """Return the tokens named exactly `name`."""
        return [token for token in self.tokens.values() if token.name == name]

    def all_values(self) -> list[str]:
        """Return every token value ever given, and the owner's token."""
        return [*self.issued, self.owner_token]

    def _verify(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        result = {"id": "d" * 28 + "0004", "status": self.owner_status}
        return cloudflare_success(result)

    def _list_tokens(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        params = request.url.params
        page = int(params.get("page", "1"))
        per_page = int(params.get("per_page", "20"))
        listed = [
            {"id": token.id, "name": token.name, "status": "active", "expires_on": None}
            for token in self.tokens.values()
        ]
        chunk = listed[(page - 1) * per_page : page * per_page]
        info = {"page": page, "per_page": per_page, "count": len(chunk), "total_count": len(listed)}
        return cloudflare_success(chunk, result_info=info)

    def create_token(self, request: httpx.Request) -> httpx.Response:
        """Answer `POST /user/tokens`: make the token the body names, and give its value once."""
        if not self._is_owner(request):
            return self._denied()
        body = as_dict(json.loads(request.content))
        record = self.add_token(str(body["name"]), body=body)
        result = {"id": record.id, "name": record.name, "status": "active", "value": record.value}
        return cloudflare_success(result)

    def _delete_token(self, token_id: str) -> Callable[[httpx.Request], httpx.Response]:
        def handle(request: httpx.Request) -> httpx.Response:
            if not self._is_owner(request):
                return self._denied()
            if token_id not in self.tokens:
                return self._missing(f"token {token_id}")
            record = self.tokens.pop(token_id)
            self._live.pop(record.value, None)
            return cloudflare_success({"id": token_id})

        return handle

    def _roll_token(self, token_id: str) -> Callable[[httpx.Request], httpx.Response]:
        def handle(request: httpx.Request) -> httpx.Response:
            if not self._is_owner(request):
                return self._denied()
            if token_id not in self.tokens:
                return self._missing(f"token {token_id}")
            record = self.tokens[token_id]
            self._live.pop(record.value, None)
            record.value = f"not-a-real-value-{next(self._serial):04d}"
            self.issued[record.value] = record.name
            self._live[record.value] = token_id
            return cloudflare_success(record.value)

        return handle

    def _permission_groups(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        result = [
            {"id": group_id, "name": name, "scopes": ["com.cloudflare.api.account.zone"]}
            for name, group_id in GROUP_IDS.items()
        ]
        return cloudflare_success(result)

    # The reads of the lookup token.

    def _list_zones(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, EVERY_ZONE, "Zone Read"):
            return self._denied()
        name = request.url.params.get("name")
        listed = [zone for zone in self.zones if name is None or zone["name"] == name]
        info = {"page": 1, "per_page": 20, "count": len(listed), "total_count": len(listed)}
        return cloudflare_success(listed, result_info=info)

    def _list_scripts(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, EVERY_ACCOUNT, "Workers Scripts Read"):
            return self._denied()
        return cloudflare_success([{"id": name} for name in self.scripts])

    def _list_domains(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, EVERY_ACCOUNT, "Workers Scripts Read"):
            return self._denied()
        params = request.url.params
        listed = [
            entry
            for entry in self.domains
            if all(entry[key] == params[key] for key in ("hostname", "service") if key in params)
        ]
        return cloudflare_success(listed)

    # The DNS records, for the setup token.

    def add_record(  # noqa: PLR0913 - A record has this many parts.
        self,
        name: str,
        record_type: str,
        content: str,
        *,
        comment: str | None = None,
        proxied: bool = False,
        zone_id: str = ZONE_ID,
    ) -> dict[str, object]:
        """Make the zone hold a record, as an earlier run or the owner made it."""
        record: dict[str, object] = {
            "id": f"{0x2000 + next(self._serial):032x}",
            "name": name,
            "type": record_type,
            "content": content,
            "proxied": proxied,
            "ttl": 1,
            "comment": comment,
        }
        self.records[zone_id].append(record)
        path = f"/zones/{zone_id}/dns_records/{record['id']}"
        self.fake.route("PATCH", path, lambda request: self._edit_record(zone_id, record, request))
        self.fake.route(
            "DELETE", path, lambda request: self._delete_record(zone_id, record, request)
        )
        return record

    def _may_write_dns(self, request: httpx.Request, zone_id: str) -> bool:
        return self._granted(request, f"com.cloudflare.api.account.zone.{zone_id}", "DNS Write")

    def _list_records(self, zone_id: str, request: httpx.Request) -> httpx.Response:
        if not self._may_write_dns(request, zone_id):
            return self._denied()
        params = request.url.params
        listed = list(self.records[zone_id])
        if "name" in params:
            listed = [rec for rec in listed if str(rec["name"]).lower() == params["name"].lower()]
        if "type" in params:
            listed = [rec for rec in listed if rec["type"] == params["type"]]
        for key in ("comment.exact", "comment"):
            if key in params:
                asked = params[key]
                listed = [
                    rec
                    for rec in listed
                    if (rec["comment"] == asked)
                    or (self.sloppy_comment_filter and asked in str(rec["comment"]))
                ]
        page = int(params.get("page", "1"))
        per_page = int(params.get("per_page", str(DNS_PAGE)))
        chunk = listed[(page - 1) * per_page : page * per_page]
        info = {"page": page, "per_page": per_page, "count": len(chunk), "total_count": len(listed)}
        return cloudflare_success(chunk, result_info=info)

    def _create_record(self, zone_id: str, request: httpx.Request) -> httpx.Response:
        if not self._may_write_dns(request, zone_id):
            return self._denied()
        body = as_dict(json.loads(request.content))
        record = self.add_record(
            str(body["name"]),
            str(body["type"]),
            str(body["content"]),
            comment=str(body["comment"]) if "comment" in body else None,
            proxied=bool(body.get("proxied")),
            zone_id=zone_id,
        )
        return cloudflare_success(record)

    def _edit_record(
        self, zone_id: str, record: dict[str, object], request: httpx.Request
    ) -> httpx.Response:
        if not self._may_write_dns(request, zone_id):
            return self._denied()
        record.update(as_dict(json.loads(request.content)))
        return cloudflare_success(record)

    def _delete_record(
        self, zone_id: str, record: dict[str, object], request: httpx.Request
    ) -> httpx.Response:
        if not self._may_write_dns(request, zone_id):
            return self._denied()
        self.records[zone_id] = [rec for rec in self.records[zone_id] if rec is not record]
        return cloudflare_success({"id": record["id"]})

    # What a test looks at.

    def requests(self, method: str, prefix: str = "") -> list[CloudflareRequest]:
        """Return the requests of `method` whose path starts with `prefix`."""
        return [
            request
            for request in self.fake.requests
            if request.method == method and request.path.startswith(prefix)
        ]

    def minted(self, name: str | None = None) -> list[dict[str, object]]:
        """Return the bodies of every `POST /user/tokens`, or those named `name`."""
        bodies = [as_dict(request.body) for request in self.requests("POST", "/user/tokens")]
        return [body for body in bodies if name is None or body["name"] == name]

    def writes(self) -> list[CloudflareRequest]:
        """Return every request that is not a `GET`."""
        return [request for request in self.fake.requests if request.method != "GET"]

    def assert_who_asked(self) -> None:
        """Fail unless each request carried the token its path wants (D181).

        The owner's token for `/user/tokens*` only; the lookup token for the zone by name and the
        Workers; the setup token for a zone's DNS records.
        """
        for request in self.fake.requests:
            who = self.role_of(request.authorization)
            if request.path.startswith("/user/tokens"):
                assert who == "owner", request
            elif "/dns_records" in request.path:
                assert who == SETUP_NAME, request
            else:
                assert who == LOOKUP_NAME, request


def answer_github(runner: FakeRunner, *, fork: str = FORK, secrets_succeed: bool = True) -> None:
    """Answer `origin`, the fork's `gh api` and `gh secret set` on `runner`.

    GitHub's answer is its "Get a repository" endpoint's
    (https://docs.github.com/en/rest/repos/repos#get-a-repository): `full_name`, `id`, `owner.id`
    and `fork`. The ids are made up.
    """
    owner, _ = fork.split("/")
    runner.answer(["git", "remote", "get-url", "origin"], stdout=f"https://github.com/{fork}.git\n")
    FakeGh(runner).api(
        f"repos/{fork}",
        {"full_name": fork, "id": 900001, "owner": {"login": owner, "id": 900002}, "fork": True},
    )
    if secrets_succeed:
        FakeGh(runner).succeed(["secret", "set"])
    else:
        FakeGh(runner).refuse(["secret", "set"], "HTTP 500: GitHub could not store the secret")


def make_runner(*, fork: str = FORK, secrets_succeed: bool = True) -> FakeRunner:
    """Return a runner that answers `git` and `gh` as `answer_github` says."""
    runner = FakeRunner()
    answer_github(runner, fork=fork, secrets_succeed=secrets_succeed)
    return runner


def _no_prompt(prompt: str) -> str:
    message = f"A test MUST NOT be asked for a secret: {prompt}"
    raise AssertionError(message)


def make_context(  # noqa: PLR0913 - Each is one thing a test varies.
    tmp_path: Path,
    account: CloudflareAccount,
    *,
    runner: FakeRunner | None = None,
    saved: SavedState | None = None,
    dry_run: bool = False,
    web_worker_name: str = "itinerarywatch-web",
    dns_writer_factory: DnsWriterFactory | None = None,
) -> Context:
    """Build a `Context` directly: the owner's token to `account`, `runner` for `git` and `gh`."""
    values = owner_values(domain=DOMAIN, web_worker_name=web_worker_name)
    shared = runner or make_runner()
    providers = Providers(
        aws=Aws(None, values.aws_region),
        gh=Gh(shared),
        clerk=Clerk(shared),
        cdk=Cdk(shared),
        cloudflare=cloudflare_factory(
            {"ITINERARYWATCH_CLOUDFLARE_TOKEN": account.owner_token},
            _no_prompt,
            account.fake.transport,
        ),
    )
    return Context(
        values=values,
        saved=saved or SavedState(values=values.to_json()),
        saved_path=tmp_path / "home" / ".itinerarywatch" / f"{DOMAIN}.json",
        providers=providers,
        dry_run=dry_run,
        out=Reporter(stream=io.StringIO()),
        dns_writer_factory=dns_writer_factory,
    )


def printed(context: Context) -> str:
    """Return everything the context's reporter printed."""
    stream = context.out.stream
    assert isinstance(stream, io.StringIO)
    return stream.getvalue()


def assert_no_values(account: CloudflareAccount, *texts: str) -> None:
    """Fail when any token value, or the owner's token, is in any of `texts`."""
    for text in texts:
        for value in account.all_values():
            assert value not in text


def assert_run_leaks_nothing(
    account: CloudflareAccount, context: Context, runner: FakeRunner
) -> None:
    """Fail when a token value is in the output, the saved file, a path, or a command line.

    A value MAY be on a `gh secret set`'s standard input, which is how D168 has it given, and
    nowhere else of that call.
    """
    assert_no_values(account, printed(context), json.dumps(context.saved.to_document()))
    if context.saved_path.exists():
        assert_no_values(account, context.saved_path.read_text(encoding="utf-8"))
    for call in runner.calls:
        assert_no_values(account, " ".join(call.args), json.dumps(call.env or {}))
    for request in account.fake.requests:
        assert_no_values(account, request.path, json.dumps(request.params))


def cloudflare_client(account: CloudflareAccount, token: str | None = None) -> Cloudflare:
    """Return a client of `account` with `token`, the owner's when none is given."""
    return Cloudflare(token or account.owner_token, account.fake.transport)


def names_of(requests: Iterable[CloudflareRequest]) -> list[str]:
    """Return the `name` of each request's body."""
    return [str(as_dict(request.body)["name"]) for request in requests]


# The helpers: list, find, permission groups.


def _crowd(account: CloudflareAccount, count: int) -> None:
    for number in range(count):
        account.add_token(f"someone-elses-token {number}")


def test_list_tokens_reads_every_page_of_fifty() -> None:
    """The token list's pages are read until one is shorter than `per_page`.

    https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/list/ gives
    `per_page` 5 to 50 and a `result_info` with no `total_pages`.
    """
    account = CloudflareAccount()
    _crowd(account, 60)
    listed = list_tokens(cloudflare_client(account), step=STEP)
    assert len(listed) == 60  # noqa: PLR2004
    asked = account.requests("GET", "/user/tokens")
    asked = [request for request in asked if request.path == "/user/tokens"]
    assert [request.params["per_page"] for request in asked] == ["50", "50"]
    assert [request.params["page"] for request in asked] == ["1", "2"]
    assert all(request.authorization == f"Bearer {OWNER_TOKEN}" for request in asked)


def test_find_token_finds_by_exact_name_on_a_later_page() -> None:
    """The name is matched whole, on any page."""
    account = CloudflareAccount()
    _crowd(account, 55)
    wanted_token = account.add_token(DNS_NAME)
    account.add_token(f"{DNS_NAME} extra")
    found = find_token(cloudflare_client(account), DNS_NAME, step=STEP)
    assert found is not None
    assert found["id"] == wanted_token.id


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_find_token_is_not_fooled_by_a_name_that_is_nearly_it(held: str) -> None:
    """Terry's bare `itinerarywatch-dns`, another domain's and a longer name are not it."""
    account = CloudflareAccount()
    account.add_token(held)
    assert find_token(cloudflare_client(account), DNS_NAME, step=STEP) is None


def test_two_tokens_of_one_name_are_refused_with_what_to_do() -> None:
    """More than one is `CheckRefused` naming the name and the dashboard's page (spec)."""
    account = CloudflareAccount()
    account.add_token(DNS_NAME)
    account.add_token(DNS_NAME)
    with pytest.raises(CheckRefused) as stop:
        find_token(cloudflare_client(account), DNS_NAME, step=STEP)
    message = str(stop.value)
    assert DNS_NAME in message
    assert "My Profile" in message
    assert "API Tokens" in message
    assert message[:1].isupper()


def test_permission_groups_are_looked_up_by_exact_name() -> None:
    """The ids come from the permission groups list, never from the code.

    https://developers.cloudflare.com/api/resources/user/subresources/tokens/subresources/permission_groups/methods/list/
    """
    account = CloudflareAccount()
    found = permission_group_ids(
        cloudflare_client(account), ["DNS Write", "Workers Scripts Write"], step=STEP
    )
    assert found == {
        "DNS Write": GROUP_IDS["DNS Write"],
        "Workers Scripts Write": GROUP_IDS["Workers Scripts Write"],
    }
    asked = account.requests("GET", "/user/tokens/permission_groups")
    assert len(asked) == 1
    assert asked[0].authorization == f"Bearer {OWNER_TOKEN}"


def test_a_permission_group_that_is_not_listed_is_refused_by_name() -> None:
    """Spec: `ProviderRefused("Cloudflare", step, "It lists no permission group named <name>.")`."""
    account = CloudflareAccount()
    with pytest.raises(ProviderRefused) as stop:
        permission_group_ids(cloudflare_client(account), ["DNS Write", "Mail Write"], step=STEP)
    assert "It lists no permission group named Mail Write." in str(stop.value)
    assert stop.value.provider == "Cloudflare"
    assert stop.value.step == STEP
    assert stop.value.code == 6  # noqa: PLR2004


# Minting.


def test_mint_token_sends_the_name_policies_and_expiry_and_returns_id_and_value() -> None:
    """The body is the create page's: `name`, `policies`, `expires_on`; the answer's id and value.

    https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/create/
    """
    account = CloudflareAccount()
    policies = [
        {
            "effect": "allow",
            "resources": {ZONE_KEY: "*"},
            "permission_groups": [{"id": GROUP_IDS["DNS Write"]}],
        }
    ]
    expires = "2030-01-01T00:00:00Z"
    token_id, value = mint_token(
        cloudflare_client(account), DNS_NAME, policies, expires_on=expires, step=STEP
    )
    (record,) = account.named(DNS_NAME)
    assert (token_id, value) == (record.id, record.value)
    (body,) = account.minted(DNS_NAME)
    assert body["policies"] == policies
    assert body["expires_on"] == expires
    sent = account.requests("POST", "/user/tokens")[0]
    assert sent.authorization == f"Bearer {OWNER_TOKEN}"


def test_mint_token_with_no_expiry_sends_none() -> None:
    """The deploy's tokens have no expiry: the body holds no `expires_on` (or a null one)."""
    account = CloudflareAccount()
    mint_token(cloudflare_client(account), WORKERS_NAME, [], expires_on=None, step=STEP)
    (body,) = account.minted(WORKERS_NAME)
    assert body.get("expires_on") is None


def test_a_refused_mint_says_cloudflares_words_and_not_the_value() -> None:
    """Exit 6 with Cloudflare's own words (D171); no token value is in the message."""
    account = CloudflareAccount()
    account.fake.refuse(
        "POST", "/user/tokens", [(1001, "Token permissions are not valid for this account")]
    )
    with pytest.raises(ProviderRefused) as stop:
        mint_token(cloudflare_client(account), DNS_NAME, [], expires_on=None, step=STEP)
    assert "Token permissions are not valid for this account" in str(stop.value)
    assert_no_values(account, str(stop.value), repr(stop.value))


def test_a_minted_value_is_in_no_exception_and_no_repr() -> None:
    """The value is returned to the caller and nowhere else (spec: never printed or logged)."""
    account = CloudflareAccount()
    _, value = mint_token(cloudflare_client(account), DNS_NAME, [], expires_on=None, step=STEP)
    assert value in account.all_values()

    # A client that cannot be reached: its message holds no value.
    def unreachable(request: httpx.Request) -> httpx.Response:
        message = "no route to the host"
        raise httpx.ConnectError(message, request=request)

    broken = Cloudflare(OWNER_TOKEN, httpx.MockTransport(unreachable))
    with pytest.raises(CommandError) as stop:
        mint_token(broken, DNS_NAME, [], expires_on=None, step=STEP)
    assert_no_values(account, str(stop.value), repr(broken))


# Rolling and deleting: the guard (D179, 2).


def test_roll_token_rolls_a_tokens_own_name_and_returns_the_new_value() -> None:
    """`PUT /user/tokens/{id}/value` with no body; the answer's `result` is the value.

    https://developers.cloudflare.com/api/resources/user/subresources/tokens/subresources/value/methods/update/
    """
    account = CloudflareAccount()
    token = account.add_token(DNS_NAME)
    old = token.value
    new = roll_token(cloudflare_client(account), token.id, DNS_NAME, domain=DOMAIN, step=STEP)
    assert new == account.tokens[token.id].value
    assert new != old
    (sent,) = account.requests("PUT")
    assert sent.path == f"/user/tokens/{token.id}/value"
    assert sent.body is None
    assert sent.authorization == f"Bearer {OWNER_TOKEN}"


@pytest.mark.parametrize("name", [DNS_NAME, WORKERS_NAME, LOOKUP_NAME, SETUP_NAME])
def test_the_four_names_of_the_domain_may_be_deleted(name: str) -> None:
    """The deploy's two, the lookup and the setup token of the domain are the command's own."""
    account = CloudflareAccount()
    token = account.add_token(name)
    delete_token(cloudflare_client(account), token.id, name, domain=DOMAIN, step=STEP)
    assert token.id not in account.tokens
    (sent,) = account.requests("DELETE")
    assert sent.path == f"/user/tokens/{token.id}"


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_a_token_that_is_not_the_domains_own_is_never_rolled(held: str) -> None:
    """D179 (2): Terry's bare name, another domain's and a longer name make no request at all."""
    account = CloudflareAccount()
    token = account.add_token(held)
    with pytest.raises(CommandError):
        roll_token(cloudflare_client(account), token.id, held, domain=DOMAIN, step=STEP)
    assert account.fake.requests == []
    assert token.id in account.tokens


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_a_token_that_is_not_the_domains_own_is_never_deleted(held: str) -> None:
    """D179 (2): the same guard stands before a delete."""
    account = CloudflareAccount()
    token = account.add_token(held)
    with pytest.raises(CommandError):
        delete_token(cloudflare_client(account), token.id, held, domain=DOMAIN, step=STEP)
    assert account.fake.requests == []
    assert token.id in account.tokens


def test_the_guard_reads_the_domain_it_is_given() -> None:
    """Another domain's name passes when that is the domain: the guard compares whole names."""
    account = CloudflareAccount()
    name = f"itinerarywatch-dns {OTHER_DOMAIN}"
    token = account.add_token(name)
    delete_token(cloudflare_client(account), token.id, name, domain=OTHER_DOMAIN, step=STEP)
    assert token.id not in account.tokens
    with pytest.raises(CommandError):
        delete_token(cloudflare_client(account), token.id, name, domain=DOMAIN, step=STEP)


def test_a_cloudflare_refusal_of_a_roll_is_exit_6_with_its_words() -> None:
    """The refusal is Cloudflare's, said as it said it."""
    account = CloudflareAccount()
    token = account.add_token(DNS_NAME)
    account.fake.refuse("PUT", f"/user/tokens/{token.id}/value", [(9109, "Token is not rollable")])
    with pytest.raises(ProviderRefused) as stop:
        roll_token(cloudflare_client(account), token.id, DNS_NAME, domain=DOMAIN, step=STEP)
    assert "Token is not rollable" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004


def test_the_fake_account_refuses_a_token_that_is_not_the_owners_for_tokens() -> None:
    """The fake's own check works: a lookup-style token cannot list tokens, so a test sees it."""
    account = CloudflareAccount()
    holder = account.add_token("some other token")
    with pytest.raises(ProviderRefused):
        list_tokens(cloudflare_client(account, holder.value), step=STEP)


def test_the_answers_are_cloudflares_envelope() -> None:
    """The fake answers in Cloudflare's envelope, so the stage's tests rest on the real shape.

    https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/
    """
    account = CloudflareAccount()
    response = httpx.Client(transport=account.fake.transport).get(
        "https://api.cloudflare.com/client/v4/user/tokens/verify",
        headers={"Authorization": f"Bearer {OWNER_TOKEN}"},
    )
    document = response.json()
    assert set(document) == {"success", "errors", "messages", "result"}
    assert document["result"]["status"] == "active"


def test_the_grant_helpers_read_the_create_pages_policies() -> None:
    """The helpers that the other files use agree with the create page's body."""
    body = {
        "policies": [
            {
                "effect": "allow",
                "resources": {ZONE_KEY: "*"},
                "permission_groups": [{"id": GROUP_IDS["DNS Write"]}],
            }
        ]
    }
    assert grants(body) == wanted((ZONE_KEY, "DNS Write"))
