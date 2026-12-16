"""Tests of the setup command's Cloudflare token helpers (E0.10-T02-S02, E0.11-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. D168, D179, D181 and D205 are the design of the
tokens, and D220, D221 and D223 replace the user-owned ones by account-owned ones. No test reaches
Cloudflare: `CloudflareAccount` below is a small account that answers through
`tests/setup_fakes.FakeCloudflare`, in Cloudflare's documented shapes, each cited beside its route,
and in what `docs/research/cloudflare-tokens.md` (the probe of 2026-12-16) showed where the
documentation is silent. It also checks who asks, as Cloudflare does: **the owner's token is an
account-owned one, good for `/accounts` and `/accounts/{id}/tokens*` only**, the lookup token for
the zone and Workers reads, and the setup token for its zone's DNS records, each only for what its
policies grant, so that a call made with the wrong token stops the test. **There are no
`/user/tokens` routes**: a call to one fails the test, since the fake has no answer for it. The
other test files of the story build on it.

**The permission groups' list ignores `page`, `per_page` and `name`** and answers every group at
once, hundreds of them, as the probe showed; so a reader that pages, or that trusts the
filter, fails its test.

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
    CloudflareSession,
    delete_token,
    find_token,
    list_pages,
    list_permission_groups,
    list_tokens,
    mint_token,
    permission_group_ids,
    roll_token,
    session_for,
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
    FakeDnsWriter,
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
# The owner's token: an account-owned one holding only Account API Tokens, Edit (D220). Made up,
# and good for `/accounts` and `/accounts/{id}/tokens*` only.
OWNER_TOKEN = "made-up-owner-token-0001"  # noqa: S105 - A placeholder, never a real token.
ZONE_ID = "a" * 28 + "0001"
OTHER_ZONE_ID = "c" * 28 + "0003"
ACCOUNT_ID = "b" * 28 + "0002"
OTHER_ACCOUNT_ID = "e" * 28 + "0005"
MARK = f"itinerarywatch {DOMAIN}"
FORK = "example-owner/example-fork"
STEP = "cloudflare"
# The account's token routes, as the tokens pages give them
# (https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/):
# `GET`, `POST` and `/{token_id}` for the list, the create and the delete, `/verify`, `/{id}/value`
# for a roll, and `/permission_groups`.
TOKENS_PATH = f"/accounts/{ACCOUNT_ID}/tokens"
VERIFY_PATH = f"{TOKENS_PATH}/verify"
GROUPS_PATH = f"{TOKENS_PATH}/permission_groups"
# The resource keys of Cloudflare's "Create API tokens via API" page
# (https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/).
ZONE_KEY = f"com.cloudflare.api.account.zone.{ZONE_ID}"
ACCOUNT_KEY = f"com.cloudflare.api.account.{ACCOUNT_ID}"
EVERY_ZONE = "com.cloudflare.api.account.zone.*"
# Every zone of the account, by the nested resource form the probe showed (the research page,
# "What was shown"): `{"com.cloudflare.api.account.<id>": {"com.cloudflare.api.account.zone.*":
# "*"}}`. `grants` writes such a pair as the outer key, a slash and the inner key.
ACCOUNT_ZONES = f"{ACCOUNT_KEY}/{EVERY_ZONE}"
# The scopes a permission group's `scopes` names (the permission groups page, and the research
# page's table of names).
ZONE_SCOPE = "com.cloudflare.api.account.zone"
ACCOUNT_SCOPE = "com.cloudflare.api.account"
SCRIPT_SCOPE = "com.cloudflare.edge.worker.script"
USER_SCOPE = "com.cloudflare.api.user"
# The permission groups, `(name, scope, is_selectable)`, by the names the probe showed (the research
# page's table). The Legacy Workers groups are there too, so that a test sees none is used; the
# `Workers CI` and `Workers Observability` groups' exact names are made up, since the probe gave
# only the families. The ids are made up.
REAL_GROUPS: tuple[tuple[str, str, bool], ...] = (
    ("DNS Read", ZONE_SCOPE, True),
    ("DNS Write", ZONE_SCOPE, True),
    ("Zone Read", ZONE_SCOPE, True),
    ("Zone Settings Write", ZONE_SCOPE, True),
    ("Workers Routes Write", ZONE_SCOPE, True),
    ("Account Settings Read", ACCOUNT_SCOPE, True),
    ("Account Settings Write", ACCOUNT_SCOPE, True),
    ("Workers Metadata Read-Only", ACCOUNT_SCOPE, True),
    ("Workers Content Read-Only", ACCOUNT_SCOPE, True),
    ("Workers Editor", ACCOUNT_SCOPE, True),
    ("Workers Admin", ACCOUNT_SCOPE, True),
    ("Workers Scripts Read", ACCOUNT_SCOPE, True),
    ("Workers Scripts Write", ACCOUNT_SCOPE, True),
    ("Workers Tail Read", ACCOUNT_SCOPE, True),
    ("Workers CI Read", ACCOUNT_SCOPE, True),
    ("Workers CI Write", ACCOUNT_SCOPE, True),
    ("Workers Observability Read", ACCOUNT_SCOPE, True),
    ("Workers Observability Write", ACCOUNT_SCOPE, True),
    ("Account API Tokens Read", ACCOUNT_SCOPE, True),
    ("Account API Tokens Write", ACCOUNT_SCOPE, False),
    ("User Details Read", USER_SCOPE, True),
)
GROUP_NAMES = tuple(name for name, _, _ in REAL_GROUPS)
GROUP_IDS = {name: f"{index:032x}" for index, name in enumerate(GROUP_NAMES, start=1)}
GROUP_SCOPE = {name: scope for name, scope, _ in REAL_GROUPS}
# The Legacy Workers groups (the research page's table), which no token the command makes holds.
LEGACY_NAMES = (
    "Workers Scripts Read",
    "Workers Scripts Write",
    "Workers Tail Read",
    "Workers CI Read",
    "Workers CI Write",
    "Workers Observability Read",
    "Workers Observability Write",
)
# The groups of the real list that are not the ones a policy needs: a role's name on one Worker
# (scope `com.cloudflare.edge.worker.script`, with `Individual Workers` itself), and a needed
# name at a scope it is not needed at. Each is listed with its own id.
DECOY_GROUPS: tuple[tuple[str, str], ...] = (
    ("Workers Admin", SCRIPT_SCOPE),
    ("Workers Editor", SCRIPT_SCOPE),
    ("Individual Workers", SCRIPT_SCOPE),
    ("Zone Read", ACCOUNT_SCOPE),
    ("Workers Content Read-Only", SCRIPT_SCOPE),
    ("Workers Metadata Read-Only", SCRIPT_SCOPE),
    ("DNS Write", ACCOUNT_SCOPE),
)
DECOY_IDS = {entry: f"{0x4000 + index:032x}" for index, entry in enumerate(DECOY_GROUPS)}
# The real list held 441 groups (the research page): these fill it out to hundreds.
FILLER_GROUPS = 400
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

    Each policy MUST allow, as the create-via-API page's example does. **A resource written in the
    nested form**, `{outer: {inner: "*"}}`, is flattened to the key `outer/inner`, as
    `ACCOUNT_ZONES` is, with the inner value.
    """
    found: set[tuple[str, str, str]] = set()
    for policy in as_list(as_dict(body).get("policies")):
        policy_dict = as_dict(policy)
        assert policy_dict["effect"] == "allow"
        for key, value in as_dict(policy_dict["resources"]).items():
            pairs = (
                [(f"{key}/{inner}", str(item)) for inner, item in as_dict(value).items()]
                if isinstance(value, dict)
                else [(key, str(value))]
            )
            for flat_key, flat_value in pairs:
                for group in as_list(policy_dict["permission_groups"]):
                    found.add((flat_key, flat_value, str(as_dict(group)["id"])))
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


def permission_group_list() -> list[dict[str, object]]:
    """Return the account's whole list of permission groups, as the probe's list was.

    Every group the command needs, the Legacy ones, the decoys (a role's name on one Worker, a
    needed name at another scope) before, between and after them, and hundreds of others.
    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/permission_groups/methods/list/
    gives `id`, `name` and `scopes`; `is_selectable` is what the probe showed.
    """
    decoys: list[dict[str, object]] = [
        {"id": DECOY_IDS[entry], "name": entry[0], "scopes": [entry[1]], "is_selectable": True}
        for entry in DECOY_GROUPS
    ]
    real: list[dict[str, object]] = [
        {"id": GROUP_IDS[name], "name": name, "scopes": [scope], "is_selectable": selectable}
        for name, scope, selectable in REAL_GROUPS
    ]
    filler: list[dict[str, object]] = [
        {
            "id": f"{0x5000 + number:032x}",
            "name": f"Made Up Group {number}",
            "scopes": [ACCOUNT_SCOPE],
            "is_selectable": True,
        }
        for number in range(FILLER_GROUPS)
    ]
    return [*decoys[:3], *real[:8], *decoys[3:5], *real[8:], *decoys[5:], *filler]


@dataclass
class TokenRecord:
    """One token the account holds, with the secret value it was given."""

    id: str
    name: str
    value: str
    body: dict[str, object] | None = None
    status: str = "active"


@dataclass
class CloudflareAccount:
    """An account that answers as Cloudflare's documented API does, and checks who asks.

    Attributes:
        fake: The `FakeCloudflare` it routes through; its `requests` hold every request.
        owner_token: The owner's token, good for `/accounts` and the account's `tokens*` only.
        tokens: The tokens it holds, by id; a made one holds its value, which only a mint or a
            roll tells.
        issued: Every value ever given, by the token's name, so that a test can search for them.
        owner_status: What `GET /accounts/{id}/tokens/verify` gives as the owner's token's status.
        accounts: What `GET /accounts` lists: the one account the token holds.
        groups: What the permission groups' list gives, every group at once.
        zones: What `GET /zones` lists; a token sees the zones of its account.
        scripts: The names of the Workers in the account.
        domains: The account's Workers custom domains.
        records: The DNS records, by zone id.
        undeletable: The ids of tokens whose `DELETE` Cloudflare refuses, as a test makes it.
        sloppy_comment_filter: Whether a listing by comment returns every record whose comment
            contains the words asked for, so that a writer's second look at the comment is tried.
    """

    fake: FakeCloudflare = field(default_factory=FakeCloudflare)
    owner_token: str = OWNER_TOKEN
    tokens: dict[str, TokenRecord] = field(default_factory=dict)
    issued: dict[str, str] = field(default_factory=dict)
    owner_status: str = "active"
    accounts: list[dict[str, object]] = field(
        default_factory=lambda: [{"id": ACCOUNT_ID, "name": "Example Account"}]
    )
    groups: list[dict[str, object]] = field(default_factory=permission_group_list)
    zones: list[dict[str, object]] = field(default_factory=list)
    scripts: list[str] = field(default_factory=list)
    domains: list[dict[str, str]] = field(default_factory=list)
    records: dict[str, list[dict[str, object]]] = field(default_factory=dict)
    undeletable: set[str] = field(default_factory=set)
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
        # https://developers.cloudflare.com/api/resources/accounts/methods/list/
        fake.route("GET", "/accounts", self._list_accounts)
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/verify/
        fake.route("GET", VERIFY_PATH, self._verify)
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/list/
        fake.route("GET", TOKENS_PATH, self._list_tokens)
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/create/
        fake.route("POST", TOKENS_PATH, self.create_token)
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/permission_groups/methods/list/
        fake.route("GET", GROUPS_PATH, self._permission_groups)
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

    # The owner's reads: the account, and the token's own status.

    def _list_accounts(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        count = len(self.accounts)
        info = {"page": 1, "per_page": 20, "count": count, "total_count": count}
        return cloudflare_success(list(self.accounts), result_info=info)

    def _verify(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        result = {"id": "d" * 28 + "0004", "status": self.owner_status}
        return cloudflare_success(result)

    # The tokens.

    def add_token(
        self,
        name: str,
        *,
        body: dict[str, object] | None = None,
        value: str | None = None,
        status: str = "active",
    ) -> TokenRecord:
        """Make the account hold a token named `name`, as an earlier run or the owner made it."""
        number = next(self._serial)
        token_id = f"{0x1000 + number:032x}"
        secret = value or f"not-a-real-value-{number:04d}"
        record = TokenRecord(token_id, name, secret, body, status)
        self.tokens[token_id] = record
        self.issued[secret] = name
        self._live[secret] = token_id
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/delete/
        self.fake.route("DELETE", f"{TOKENS_PATH}/{token_id}", self._delete_token(token_id))
        # https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/value/methods/update/
        self.fake.route("PUT", f"{TOKENS_PATH}/{token_id}/value", self._roll_token(token_id))
        return record

    def named(self, name: str) -> list[TokenRecord]:
        """Return the tokens named exactly `name`."""
        return [token for token in self.tokens.values() if token.name == name]

    def all_values(self) -> list[str]:
        """Return every token value ever given, and the owner's token."""
        return [*self.issued, self.owner_token]

    def _list_tokens(self, request: httpx.Request) -> httpx.Response:
        if not self._is_owner(request):
            return self._denied()
        params = request.url.params
        page = int(params.get("page", "1"))
        per_page = int(params.get("per_page", "20"))
        # A recently expired token is listed only when asked for, as Cloudflare does: "When true,
        # includes recently-expired tokens in the response. default: false". The probe saw no
        # difference for this account, which held no expired token; the fake keeps the rule.
        with_expired = params.get("include_expired") == "true"
        listed = [
            {"id": token.id, "name": token.name, "status": token.status, "expires_on": None}
            for token in self.tokens.values()
            if with_expired or token.status != "expired"
        ]
        chunk = listed[(page - 1) * per_page : page * per_page]
        info = {"page": page, "per_page": per_page, "count": len(chunk), "total_count": len(listed)}
        return cloudflare_success(chunk, result_info=info)

    def create_token(self, request: httpx.Request) -> httpx.Response:
        """Answer `POST .../tokens`: make the token the body names, and give its value once.

        A permission group that is not in the list, or that the list shows as not selectable
        (`Account API Tokens Write`, in the probe), is refused with a 400; the owner's token MAY
        grant what it does not hold (the probe's "Making a token with permissions it does not
        hold": HTTP 200), so nothing else is checked. The refusal's words are made up.
        """
        if not self._is_owner(request):
            return self._denied()
        body = as_dict(json.loads(request.content))
        selectable = {str(group["id"]): group["is_selectable"] for group in self.groups}
        for _, _, group_id in grants(body):
            if selectable.get(group_id) is not True:
                return cloudflare_refusal([(1001, "Invalid permission group")])
        record = self.add_token(str(body["name"]), body=body)
        result = {"id": record.id, "name": record.name, "status": "active", "value": record.value}
        return cloudflare_success(result)

    def _delete_token(self, token_id: str) -> Callable[[httpx.Request], httpx.Response]:
        def handle(request: httpx.Request) -> httpx.Response:
            if not self._is_owner(request):
                return self._denied()
            if token_id not in self.tokens:
                return self._missing(f"token {token_id}")
            if token_id in self.undeletable:
                return cloudflare_refusal([(1000, "This token cannot be deleted")])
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
        # The probe (the research page): "answered all 441 groups at once, and asking for page 2
        # answered HTTP 200 with none that page 1 lacked". So `page`, `per_page` and `name` are
        # ignored, whatever they say: the same whole list comes back every time.
        count = len(self.groups)
        return cloudflare_success(list(self.groups), result_info={"count": count})

    # The reads of the lookup token.

    def _list_zones(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, ACCOUNT_ZONES, "Zone Read"):
            return self._denied()
        # An account-owned token sees its own account's zones only.
        name = request.url.params.get("name")
        listed = [
            zone
            for zone in self.zones
            if (name is None or zone["name"] == name)
            and as_dict(zone["account"])["id"] == ACCOUNT_ID
        ]
        info = {"page": 1, "per_page": 20, "count": len(listed), "total_count": len(listed)}
        return cloudflare_success(listed, result_info=info)

    def _list_scripts(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, ACCOUNT_KEY, "Workers Content Read-Only"):
            return self._denied()
        return cloudflare_success([{"id": name} for name in self.scripts])

    def _list_domains(self, request: httpx.Request) -> httpx.Response:
        if not self._granted(request, ACCOUNT_KEY, "Workers Content Read-Only"):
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
        """Return the bodies of every `POST` to the account's tokens, or those named `name`."""
        bodies = [as_dict(request.body) for request in self.requests("POST", TOKENS_PATH)]
        return [body for body in bodies if name is None or body["name"] == name]

    def group_requests(self) -> list[CloudflareRequest]:
        """Return every request for the permission groups' list."""
        return [request for request in self.fake.requests if request.path == GROUPS_PATH]

    def writes(self) -> list[CloudflareRequest]:
        """Return every request that is not a `GET`."""
        return [request for request in self.fake.requests if request.method != "GET"]

    def assert_who_asked(self) -> None:
        """Fail unless each request carried the token its path wants (D181, D220).

        The owner's token for `/accounts` and the account's `tokens*` only; the lookup token for
        the zone by name and the Workers; the setup token for a zone's DNS records. **No request
        is for a `/user` path**, which the account-owned tokens never take.
        """
        for request in self.fake.requests:
            who = self.role_of(request.authorization)
            assert not request.path.startswith("/user"), request
            if request.path == "/accounts" or request.path.startswith(TOKENS_PATH):
                assert who == "owner", request
            elif "/dns_records" in request.path:
                assert who == SETUP_NAME, request
            else:
                assert who == LOOKUP_NAME, request

    def assert_no_legacy_group_and_no_user_path(self) -> None:
        """Fail when a token was made with a Legacy Workers group, or a request is for `/user`."""
        legacy = {GROUP_IDS[name] for name in LEGACY_NAMES}
        for body in self.minted():
            assert legacy.isdisjoint(group for _, _, group in grants(body)), body["name"]
        assert not [r for r in self.fake.requests if r.path.startswith("/user")]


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


def listed_group_ids(
    client: Cloudflare,
    names: list[str],
    *,
    scopes: dict[str, str] | None = None,
) -> dict[str, str]:
    """Read the account's groups once and match `names` in them, as a session does."""
    groups = list_permission_groups(client, ACCOUNT_ID, step=STEP)
    return permission_group_ids(groups, names, step=STEP, scopes=scopes)


def names_of(requests: Iterable[CloudflareRequest]) -> list[str]:
    """Return the `name` of each request's body."""
    return [str(as_dict(request.body)["name"]) for request in requests]


# The helpers: list, find, permission groups.


def _crowd(account: CloudflareAccount, count: int) -> None:
    for number in range(count):
        account.add_token(f"someone-elses-token {number}")


def test_list_tokens_reads_every_page_of_fifty() -> None:
    """The token list's pages are read until one is shorter than `per_page`.

    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/list/ gives
    `per_page` 5 to 50 and a `result_info` with no `total_pages`.
    """
    account = CloudflareAccount()
    _crowd(account, 60)
    listed = list_tokens(cloudflare_client(account), ACCOUNT_ID, step=STEP, include_expired=False)
    assert len(listed) == 60  # noqa: PLR2004
    asked = account.requests("GET", TOKENS_PATH)
    asked = [request for request in asked if request.path == TOKENS_PATH]
    assert [request.params["per_page"] for request in asked] == ["50", "50"]
    assert [request.params["page"] for request in asked] == ["1", "2"]
    assert all(request.authorization == f"Bearer {OWNER_TOKEN}" for request in asked)


def test_find_token_finds_by_exact_name_on_a_later_page() -> None:
    """The name is matched whole, on any page."""
    account = CloudflareAccount()
    _crowd(account, 55)
    wanted_token = account.add_token(DNS_NAME)
    account.add_token(f"{DNS_NAME} extra")
    found = find_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, step=STEP)
    assert found is not None
    assert found["id"] == wanted_token.id


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_find_token_is_not_fooled_by_a_name_that_is_nearly_it(held: str) -> None:
    """Terry's bare `itinerarywatch-dns`, another domain's and a longer name are not it."""
    account = CloudflareAccount()
    account.add_token(held)
    assert find_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, step=STEP) is None


def test_two_tokens_of_one_name_are_refused_with_what_to_do() -> None:
    """More than one is `CheckRefused` naming the name and the dashboard's page (spec)."""
    account = CloudflareAccount()
    account.add_token(DNS_NAME)
    account.add_token(DNS_NAME)
    with pytest.raises(CheckRefused) as stop:
        find_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, step=STEP)
    message = str(stop.value)
    assert DNS_NAME in message
    assert "Account API tokens" in message
    assert "My Profile" not in message
    assert message[:1].isupper()


def test_permission_groups_are_looked_up_by_exact_name_and_scope_in_one_request() -> None:
    """The ids come from the account's list, never from the code, read once with no parameter.

    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/permission_groups/methods/list/
    and the probe (docs/research/cloudflare-tokens.md): the list answers every group at once and
    ignores `page`, `per_page` and `name`, so none of them is sent. The list holds the Legacy
    groups, a role's name at the scope of one Worker, and a needed name at another scope; only the
    group of the exact name and scope counts.
    """
    account = CloudflareAccount()
    names = ["DNS Write", "Workers Admin", "Zone Read", "Workers Content Read-Only"]
    found = listed_group_ids(cloudflare_client(account), names)
    assert found == {name: GROUP_IDS[name] for name in names}
    (asked,) = account.group_requests()
    assert asked.method == "GET"
    assert asked.params == {}
    assert account.role_of(asked.authorization) == "owner"


def test_the_decoys_of_the_real_list_are_in_the_fake_and_not_taken() -> None:
    """The fake's list holds what the probe's did, so that a reader that is careless is caught."""
    account = CloudflareAccount()
    listed = [(str(group["name"]), str(as_list(group["scopes"])[0])) for group in account.groups]
    assert len(listed) > 400  # noqa: PLR2004
    for name, scope in (
        ("Workers Admin", SCRIPT_SCOPE),
        ("Workers Editor", SCRIPT_SCOPE),
        ("Individual Workers", SCRIPT_SCOPE),
        ("Workers Content Read-Only", SCRIPT_SCOPE),
        ("Workers Metadata Read-Only", SCRIPT_SCOPE),
        ("Zone Read", ACCOUNT_SCOPE),
        ("DNS Write", ACCOUNT_SCOPE),
    ):
        assert (name, scope) in listed
    assert {name for name, _ in listed} >= set(LEGACY_NAMES)
    selectable = {str(group["name"]): group["is_selectable"] for group in account.groups}
    assert selectable["Account API Tokens Write"] is False
    taken = listed_group_ids(
        cloudflare_client(account),
        ["Workers Admin", "Workers Editor", "Zone Read", "DNS Write"],
        scopes={
            "Workers Admin": ACCOUNT_SCOPE,
            "Workers Editor": ACCOUNT_SCOPE,
            "Zone Read": ZONE_SCOPE,
            "DNS Write": ZONE_SCOPE,
        },
    )
    assert taken == {
        name: GROUP_IDS[name]
        for name in ("Workers Admin", "Workers Editor", "Zone Read", "DNS Write")
    }


def test_the_group_list_ignores_page_per_page_and_name_as_the_probe_showed() -> None:
    """The fake gives the same whole list for any page, size or name: the fake itself is right."""
    account = CloudflareAccount()
    client = cloudflare_client(account)
    whole = as_list(client.get(GROUPS_PATH, step=STEP))
    assert len(whole) == len(account.groups)
    assert client.get(GROUPS_PATH, step=STEP, params={"page": 2, "per_page": 50}) == whole
    assert client.get(GROUPS_PATH, step=STEP, params={"name": "DNS Write"}) == whole


def test_a_reader_that_pages_the_group_list_is_refused_after_a_thousand_pages() -> None:
    """**Proof the fake bites**: `list_pages` on the groups' route does not end normally.

    It asks for page after page until one is short, and the list answers the same 400 and more
    groups every time, so it reads 1,000 pages and is refused (D221): the reason the command reads
    the groups in one request. A test that went on to use `list_pages` here would fail.
    """
    account = CloudflareAccount()
    with pytest.raises(ProviderRefused) as stop:
        list_pages(cloudflare_client(account), GROUPS_PATH, step=STEP, per_page=50)
    assert "did not end within 1000 pages" in str(stop.value)
    assert len(account.group_requests()) == 1000  # noqa: PLR2004
    assert stop.value.code == 6  # noqa: PLR2004


def test_a_name_that_only_the_filter_would_pick_is_not_trusted() -> None:
    """A reader that trusted `name` would take the first group of the list: the fake shows it.

    The list ignores the filter, so the first entry of its answer for `DNS Write` is not that
    group; `permission_group_ids` matches whole names and scopes in what it is given.
    """
    account = CloudflareAccount()
    client = cloudflare_client(account)
    first = as_list(client.get(GROUPS_PATH, step=STEP, params={"name": "DNS Write"}))[0]
    assert as_dict(first)["name"] != "DNS Write"
    found = listed_group_ids(client, ["DNS Write"])
    assert found == {"DNS Write": GROUP_IDS["DNS Write"]}


def test_two_groups_of_one_name_are_told_apart_by_the_scope_the_policy_needs() -> None:
    """A zone group's policy takes the zone-scoped one, an account group's the account one."""
    account = CloudflareAccount()
    account.groups = [
        {"id": "1" * 32, "name": "Workers Admin", "scopes": [SCRIPT_SCOPE]},
        {"id": "2" * 32, "name": "Workers Admin", "scopes": [ACCOUNT_SCOPE]},
        {"id": "3" * 32, "name": "DNS Write", "scopes": [ACCOUNT_SCOPE]},
        {"id": "4" * 32, "name": "DNS Write", "scopes": [ZONE_SCOPE]},
    ]
    found = listed_group_ids(
        cloudflare_client(account),
        ["Workers Admin", "DNS Write"],
        scopes={"Workers Admin": ACCOUNT_SCOPE, "DNS Write": ZONE_SCOPE},
    )
    assert found == {"Workers Admin": "2" * 32, "DNS Write": "4" * 32}


def test_a_group_of_the_name_at_the_wrong_scope_alone_is_refused() -> None:
    """A group counts only when its scopes hold the scope needed, also when it is the only one."""
    account = CloudflareAccount()
    account.groups = [{"id": "1" * 32, "name": "Workers Admin", "scopes": [SCRIPT_SCOPE]}]
    with pytest.raises(ProviderRefused) as stop:
        listed_group_ids(
            cloudflare_client(account),
            ["Workers Admin"],
            scopes={"Workers Admin": ACCOUNT_SCOPE},
        )
    assert "Workers Admin" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004


def test_two_groups_of_one_name_and_neither_of_the_scope_are_refused() -> None:
    """No guess: exit 6, naming the group."""
    account = CloudflareAccount()
    account.groups = [
        {"id": "1" * 32, "name": "DNS Write", "scopes": [ACCOUNT_SCOPE]},
        {"id": "2" * 32, "name": "DNS Write", "scopes": [USER_SCOPE]},
    ]
    with pytest.raises(ProviderRefused) as stop:
        listed_group_ids(
            cloudflare_client(account),
            ["DNS Write"],
            scopes={"DNS Write": ZONE_SCOPE},
        )
    assert "DNS Write" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004


def test_a_list_that_never_ends_is_refused_rather_than_cut_short() -> None:
    """Past 1000 pages, `list_pages` stops with exit 6 instead of returning what it read."""
    account = CloudflareAccount()

    def endless(request: httpx.Request) -> httpx.Response:
        size = int(request.url.params["per_page"])
        page = int(request.url.params["page"])
        tokens = [{"id": f"{page:016x}{n:016x}", "name": "x"} for n in range(size)]
        return cloudflare_success(tokens, result_info={"page": page, "per_page": size})

    account.fake.route("GET", TOKENS_PATH, endless)
    with pytest.raises(ProviderRefused) as stop:
        list_tokens(cloudflare_client(account), ACCOUNT_ID, step=STEP, include_expired=False)
    assert "did not end within 1000 pages" in str(stop.value)


def test_a_name_longer_than_120_characters_is_refused_before_any_request() -> None:
    """The create page takes a name of 120 characters at most: exit 3, with nothing sent."""
    account = CloudflareAccount()
    name = f"itinerarywatch-workers {'a' * 95}.example.com"
    assert len(name) > 120  # noqa: PLR2004
    with pytest.raises(CheckRefused) as stop:
        mint_token(cloudflare_client(account), ACCOUNT_ID, name, [], expires_on=None, step=STEP)
    assert "120 characters" in str(stop.value)
    assert account.fake.requests == []


def test_a_permission_group_that_is_not_listed_is_refused_by_name() -> None:
    """Spec: `ProviderRefused("Cloudflare", step, "It lists no permission group named <name>.")`."""
    account = CloudflareAccount()
    with pytest.raises(ProviderRefused) as stop:
        listed_group_ids(cloudflare_client(account), ["DNS Write", "Mail Write"])
    assert "It lists no permission group named Mail Write." in str(stop.value)
    assert stop.value.provider == "Cloudflare"
    assert stop.value.step == STEP
    assert stop.value.code == 6  # noqa: PLR2004


# Minting.


def test_mint_token_sends_the_name_policies_and_expiry_and_returns_id_and_value() -> None:
    """The body is the create page's: `name`, `policies`, `expires_on`; the answer's id and value.

    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/create/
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
        cloudflare_client(account), ACCOUNT_ID, DNS_NAME, policies, expires_on=expires, step=STEP
    )
    (record,) = account.named(DNS_NAME)
    assert (token_id, value) == (record.id, record.value)
    (body,) = account.minted(DNS_NAME)
    assert body["policies"] == policies
    assert body["expires_on"] == expires
    sent = account.requests("POST", TOKENS_PATH)[0]
    assert sent.authorization == f"Bearer {OWNER_TOKEN}"


def test_mint_token_with_no_expiry_sends_none() -> None:
    """The deploy's tokens have no expiry: the body holds no `expires_on` (or a null one)."""
    account = CloudflareAccount()
    mint_token(cloudflare_client(account), ACCOUNT_ID, WORKERS_NAME, [], expires_on=None, step=STEP)
    (body,) = account.minted(WORKERS_NAME)
    assert body.get("expires_on") is None


def test_a_refused_mint_says_cloudflares_words_and_not_the_value() -> None:
    """Exit 6 with Cloudflare's own words (D171); no token value is in the message."""
    account = CloudflareAccount()
    account.fake.refuse(
        "POST", TOKENS_PATH, [(1001, "Token permissions are not valid for this account")]
    )
    with pytest.raises(ProviderRefused) as stop:
        mint_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, [], expires_on=None, step=STEP)
    assert "Token permissions are not valid for this account" in str(stop.value)
    assert_no_values(account, str(stop.value), repr(stop.value))


def test_a_minted_value_is_in_no_exception_and_no_repr() -> None:
    """The value is returned to the caller and nowhere else (spec: never printed or logged)."""
    account = CloudflareAccount()
    _, value = mint_token(
        cloudflare_client(account), ACCOUNT_ID, DNS_NAME, [], expires_on=None, step=STEP
    )
    assert value in account.all_values()

    # A client that cannot be reached: its message holds no value.
    def unreachable(request: httpx.Request) -> httpx.Response:
        message = "no route to the host"
        raise httpx.ConnectError(message, request=request)

    broken = Cloudflare(OWNER_TOKEN, httpx.MockTransport(unreachable))
    with pytest.raises(CommandError) as stop:
        mint_token(broken, ACCOUNT_ID, DNS_NAME, [], expires_on=None, step=STEP)
    assert_no_values(account, str(stop.value), repr(broken))


# Rolling and deleting: the guard (D179, 2).


def test_roll_token_rolls_a_tokens_own_name_and_returns_the_new_value() -> None:
    """`PUT .../tokens/{id}/value` with no body; the answer's `result` is the new value.

    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/value/methods/update/
    """
    account = CloudflareAccount()
    token = account.add_token(DNS_NAME)
    old = token.value
    new = roll_token(
        cloudflare_client(account), ACCOUNT_ID, token.id, DNS_NAME, domain=DOMAIN, step=STEP
    )
    assert new == account.tokens[token.id].value
    assert new != old
    (sent,) = account.requests("PUT")
    assert sent.path == f"{TOKENS_PATH}/{token.id}/value"
    assert sent.body is None
    assert sent.authorization == f"Bearer {OWNER_TOKEN}"


@pytest.mark.parametrize("name", [DNS_NAME, WORKERS_NAME, LOOKUP_NAME, SETUP_NAME])
def test_the_four_names_of_the_domain_may_be_deleted(name: str) -> None:
    """The deploy's two, the lookup and the setup token of the domain are the command's own."""
    account = CloudflareAccount()
    token = account.add_token(name)
    delete_token(cloudflare_client(account), ACCOUNT_ID, token.id, name, domain=DOMAIN, step=STEP)
    assert token.id not in account.tokens
    (sent,) = account.requests("DELETE")
    assert sent.path == f"{TOKENS_PATH}/{token.id}"


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_a_token_that_is_not_the_domains_own_is_never_rolled(held: str) -> None:
    """D179 (2): Terry's bare name, another domain's and a longer name make no request at all."""
    account = CloudflareAccount()
    token = account.add_token(held)
    with pytest.raises(CommandError):
        roll_token(cloudflare_client(account), ACCOUNT_ID, token.id, held, domain=DOMAIN, step=STEP)
    assert account.fake.requests == []
    assert token.id in account.tokens


@pytest.mark.parametrize("held", FOREIGN_NAMES)
def test_a_token_that_is_not_the_domains_own_is_never_deleted(held: str) -> None:
    """D179 (2): the same guard stands before a delete."""
    account = CloudflareAccount()
    token = account.add_token(held)
    with pytest.raises(CommandError):
        delete_token(
            cloudflare_client(account), ACCOUNT_ID, token.id, held, domain=DOMAIN, step=STEP
        )
    assert account.fake.requests == []
    assert token.id in account.tokens


def test_the_guard_reads_the_domain_it_is_given() -> None:
    """Another domain's name passes when that is the domain: the guard compares whole names."""
    account = CloudflareAccount()
    name = f"itinerarywatch-dns {OTHER_DOMAIN}"
    token = account.add_token(name)
    delete_token(
        cloudflare_client(account), ACCOUNT_ID, token.id, name, domain=OTHER_DOMAIN, step=STEP
    )
    assert token.id not in account.tokens
    with pytest.raises(CommandError):
        delete_token(
            cloudflare_client(account), ACCOUNT_ID, token.id, name, domain=DOMAIN, step=STEP
        )


def test_a_cloudflare_refusal_of_a_roll_is_exit_6_with_its_words() -> None:
    """The refusal is Cloudflare's, said as it said it."""
    account = CloudflareAccount()
    token = account.add_token(DNS_NAME)
    account.fake.refuse("PUT", f"{TOKENS_PATH}/{token.id}/value", [(9109, "Token is not rollable")])
    with pytest.raises(ProviderRefused) as stop:
        roll_token(
            cloudflare_client(account), ACCOUNT_ID, token.id, DNS_NAME, domain=DOMAIN, step=STEP
        )
    assert "Token is not rollable" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004


def test_the_fake_account_refuses_a_token_that_is_not_the_owners_for_tokens() -> None:
    """The fake's own check works: a lookup-style token cannot list tokens, so a test sees it."""
    account = CloudflareAccount()
    holder = account.add_token("some other token")
    with pytest.raises(ProviderRefused):
        list_tokens(
            cloudflare_client(account, holder.value), ACCOUNT_ID, step=STEP, include_expired=False
        )


def test_the_answers_are_cloudflares_envelope() -> None:
    """The fake answers in Cloudflare's envelope, so the stage's tests rest on the real shape.

    https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/
    """
    account = CloudflareAccount()
    response = httpx.Client(transport=account.fake.transport).get(
        f"https://api.cloudflare.com/client/v4{VERIFY_PATH}",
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


# The session: the dry run, the writer's session, and tokens that expire.


class _Clock:
    """A wall clock a test moves by hand, for `CloudflareSession`'s `now`."""

    def __init__(self) -> None:
        self.now = datetime(2030, 1, 1, 12, 0, tzinfo=UTC)

    def __call__(self) -> datetime:
        return self.now


def test_a_dry_run_session_mints_nothing_and_sends_nothing(tmp_path: Path) -> None:
    """D181: `--dry-run` MUST NOT mint; the session refuses before any request."""
    account = CloudflareAccount()
    session = CloudflareSession(make_context(tmp_path, account, dry_run=True))
    with pytest.raises(CommandError) as stop:
        session.lookup()
    assert "dry run" in str(stop.value)
    with pytest.raises(CommandError):
        session.dns()
    assert account.fake.requests == []


def test_session_for_gives_the_writers_session_each_time(tmp_path: Path) -> None:
    """With the command's own writer, every stage of a process shares its one session."""
    context = make_context(tmp_path, CloudflareAccount())
    first = session_for(context)
    assert first is session_for(context)
    assert first is getattr(context.dns(), "session", None)


def test_session_for_falls_back_to_a_new_session_for_a_writer_with_none(tmp_path: Path) -> None:
    """A test's fake writer holds no session: each call gives a new one, as the spec says."""
    fake = FakeDnsWriter()
    context = make_context(tmp_path, CloudflareAccount(), dns_writer_factory=fake.factory)
    first = session_for(context)
    second = session_for(context)
    assert isinstance(first, CloudflareSession)
    assert isinstance(second, CloudflareSession)
    assert first is not second


def test_the_lookup_token_is_minted_again_when_its_15_minutes_run_out(tmp_path: Path) -> None:
    """Reused while more than a minute is left; then the old one is deleted and a new one made."""
    account = CloudflareAccount()
    clock = _Clock()
    session = CloudflareSession(make_context(tmp_path, account), now=clock)
    first = session.lookup()
    (body,) = account.minted(LOOKUP_NAME)
    assert body["expires_on"] == "2030-01-01T12:15:00Z"
    clock.now += timedelta(minutes=13)
    assert session.lookup() is first
    clock.now += timedelta(minutes=1, seconds=30)
    second = session.lookup()
    assert second is not first
    assert len(account.minted(LOOKUP_NAME)) == 2  # noqa: PLR2004
    assert len(account.named(LOOKUP_NAME)) == 1
    clock.now += timedelta(minutes=20)
    assert session.lookup() is not second
    assert len(account.named(LOOKUP_NAME)) == 1


def test_the_setup_token_is_minted_again_when_its_two_hours_run_out(tmp_path: Path) -> None:
    """The same for the setup token: its two hours end, and the next write gets a new one."""
    account = CloudflareAccount()
    clock = _Clock()
    session = CloudflareSession(make_context(tmp_path, account), now=clock)
    first = session.dns()
    (body,) = account.minted(SETUP_NAME)
    assert body["expires_on"] == "2030-01-01T14:00:00Z"
    clock.now += timedelta(hours=1)
    assert session.dns() is first
    clock.now += timedelta(hours=1, seconds=1)
    second = session.dns()
    assert second is not first
    assert len(account.minted(SETUP_NAME)) == 2  # noqa: PLR2004
    assert len(account.named(SETUP_NAME)) == 1
    (latest,) = account.named(SETUP_NAME)
    assert grants(latest.body) == wanted((ZONE_KEY, "DNS Write"))


# The expired tokens (D181, D205).


def _session_tokens(tmp_path: Path, account: CloudflareAccount) -> CloudflareSession:
    return CloudflareSession(make_context(tmp_path, account), now=_Clock())


def test_list_tokens_sends_include_expired_true_on_every_page_or_none() -> None:
    """The parameter is the literal `true` on each page when asked for, and absent when not."""
    account = CloudflareAccount()
    _crowd(account, 60)
    account.add_token("one that expired", status="expired")
    listed = list_tokens(cloudflare_client(account), ACCOUNT_ID, step=STEP, include_expired=True)
    assert len(listed) == 61  # noqa: PLR2004
    asked = [r for r in account.requests("GET", TOKENS_PATH) if r.path == TOKENS_PATH]
    assert [request.params["page"] for request in asked] == ["1", "2"]
    assert all(request.params["include_expired"] == "true" for request in asked)
    account.fake.requests.clear()
    unexpired = list_tokens(
        cloudflare_client(account), ACCOUNT_ID, step=STEP, include_expired=False
    )
    assert len(unexpired) == 60  # noqa: PLR2004
    asked = account.requests("GET", TOKENS_PATH)
    assert asked
    assert all("include_expired" not in request.params for request in asked)


def test_find_token_does_not_ask_for_expired_tokens() -> None:
    """The deploy's two tokens are read as before: an expired one is not listed, nor refused."""
    account = CloudflareAccount()
    account.add_token(DNS_NAME, status="expired")
    assert find_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, step=STEP) is None
    asked = [r for r in account.requests("GET", TOKENS_PATH) if r.path == TOKENS_PATH]
    assert asked
    assert all("include_expired" not in request.params for request in asked)
    live = account.add_token(DNS_NAME)
    found = find_token(cloudflare_client(account), ACCOUNT_ID, DNS_NAME, step=STEP)
    assert found is not None
    assert found["id"] == live.id


@pytest.mark.parametrize("name", [LOOKUP_NAME, SETUP_NAME])
def test_minting_deletes_an_expired_token_of_the_name_and_no_other(
    tmp_path: Path, name: str
) -> None:
    """The earlier run's expired lookup or setup token goes; another domain's expired one stays."""
    account = CloudflareAccount()
    expired = account.add_token(name, status="expired")
    prefix = name.removesuffix(f" {DOMAIN}")
    other = account.add_token(f"{prefix} {OTHER_DOMAIN}", status="expired")
    bare = account.add_token(prefix, status="expired")
    session = _session_tokens(tmp_path, account)
    if name == LOOKUP_NAME:
        session.lookup()
    else:
        session.dns()
    assert expired.id not in account.tokens
    assert {other.id, bare.id} <= set(account.tokens)
    assert len(account.named(name)) == 1
    deleted = [r.path for r in account.requests("DELETE")]
    assert deleted == [f"{TOKENS_PATH}/{expired.id}"]


@pytest.mark.parametrize("name", [LOOKUP_NAME, SETUP_NAME])
def test_minting_goes_on_when_cloudflare_will_not_delete_an_expired_token(
    tmp_path: Path, name: str
) -> None:
    """D205: a line names the token, nothing raises, and the new token is still minted."""
    account = CloudflareAccount()
    expired = account.add_token(name, status="expired")
    account.undeletable.add(expired.id)
    context = make_context(tmp_path, account)
    session = CloudflareSession(context, now=_Clock())
    if name == LOOKUP_NAME:
        session.lookup()
    else:
        session.dns()
    assert len(account.minted(name)) == 1
    assert expired.id in account.tokens
    text = printed(context)
    assert f"An expired token named {name} was not deleted." in text
    assert "Cloudflare answered HTTP 400: This token cannot be deleted." in text
    assert "Run the command again, or delete it by hand" in text
    assert_no_values(account, text)
    assert expired.id not in text


def test_minting_stops_when_cloudflare_will_not_delete_a_live_token(tmp_path: Path) -> None:
    """A refusal for a token that has not expired stops the command, as before."""
    account = CloudflareAccount()
    live = account.add_token(LOOKUP_NAME)
    account.undeletable.add(live.id)
    session = _session_tokens(tmp_path, account)
    with pytest.raises(ProviderRefused):
        session.lookup()
    assert account.minted(LOOKUP_NAME) == []


def test_a_failed_list_still_stops_the_minting(tmp_path: Path) -> None:
    """Only the refusal of the one delete is tolerated, not the list's."""
    account = CloudflareAccount()
    account.fake.route(
        "GET", TOKENS_PATH, lambda _request: cloudflare_refusal([(1000, "No")], status=500)
    )
    session = _session_tokens(tmp_path, account)
    with pytest.raises(ProviderRefused):
        session.lookup()


def test_a_refused_delete_of_an_expired_token_says_the_status_alone_when_not_json(
    tmp_path: Path,
) -> None:
    """An answer that is not Cloudflare's envelope holds the request's path, and so the id."""
    account = CloudflareAccount()
    expired = account.add_token(LOOKUP_NAME, status="expired")
    account.fake.route(
        "DELETE",
        f"{TOKENS_PATH}/{expired.id}",
        lambda _request: httpx.Response(502, text="Bad gateway"),
    )
    context = make_context(tmp_path, account)
    CloudflareSession(context, now=_Clock()).lookup()
    text = printed(context)
    assert (
        f"An expired token named {LOOKUP_NAME} was not deleted. Cloudflare answered HTTP 502."
        in text
    )
    assert expired.id not in text
    assert TOKENS_PATH not in text
    assert len(account.minted(LOOKUP_NAME)) == 1


def test_no_answer_to_the_delete_of_an_expired_token_still_stops(tmp_path: Path) -> None:
    """Only Cloudflare's refusal is tolerated: a timeout is a `CommandError` and stops it."""
    account = CloudflareAccount()
    expired = account.add_token(LOOKUP_NAME, status="expired")

    def _timeout(request: httpx.Request) -> httpx.Response:
        message = "timed out"
        raise httpx.ReadTimeout(message, request=request)

    account.fake.route("DELETE", f"{TOKENS_PATH}/{expired.id}", _timeout)
    session = _session_tokens(tmp_path, account)
    with pytest.raises(CommandError) as stop:
        session.lookup()
    assert not isinstance(stop.value, ProviderRefused)
    assert account.minted(LOOKUP_NAME) == []
