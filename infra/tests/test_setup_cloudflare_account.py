"""Tests of the account the owner's Cloudflare token belongs to, and of the tokens made in it.

RFC 2119 keywords; the capitals are load-bearing. E0.11-T01-S01, D220 and D221 are the design: the
owner's token is an account-owned one, holding only Account API Tokens, Edit, and every token the
command makes is account-owned too, through `/accounts/{account_id}/tokens`. Every request goes to
`CloudflareAccount` (`test_setup_cloudflare_tokens.py`), whose routes are cited beside them:

- https://developers.cloudflare.com/api/resources/accounts/methods/list/ (`GET /accounts`; the page
  names no permission the call takes, so what it takes is seen in the probe, not documented)
- https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/ (list,
  create, verify and delete), its `value/update` and `permission_groups/list` pages
- https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/ (the resource keys)
- `docs/research/cloudflare-tokens.md`, the probe of 2026-12-16, where only it showed a thing: that
  `GET /accounts` gives the one account, that the groups' list ignores paging, and the nested
  resource form for every zone of an account.

The rules checked:

- **The command learns its account once a session**: `GET /accounts` with the owner's token, which
  MUST give exactly one account, then `GET /accounts/{id}/tokens/verify`, which MUST say `active`.
- **A user-owned token given by mistake is refused with words that say which token to make**, in
  both shapes it takes: no account listed, and the verify refused with 401.
- **The permission groups are read once a session, in one request**, with no parameter.
- **The four tokens hold exactly what D221 says**, and no Legacy Workers group; **no request is for
  a `/user` path**; and no string of the package holds what D220 took away.
"""

import ast
import json
from pathlib import Path
from typing import TYPE_CHECKING

import httpx
import pytest

import itinerarywatch_setup
from itinerarywatch_setup.cloudflare_tokens import CloudflareSession
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.stage_cloudflare import STAGE
from tests.setup_fakes import cloudflare_refusal, cloudflare_success
from tests.setup_rig import (
    REQUIRED_FLAGS,
    TOKEN,
    assert_lines_capitalized,
    hide_other_stages,
    invoke,
    make_rig,
)
from tests.test_setup_cloudflare_tokens import (
    ACCOUNT_ID,
    ACCOUNT_KEY,
    ACCOUNT_ZONES,
    DNS_NAME,
    DOMAIN,
    EVERY_ZONE,
    GROUP_IDS,
    GROUPS_PATH,
    LOOKUP_NAME,
    OTHER_ACCOUNT_ID,
    OTHER_ZONE_ID,
    SETUP_NAME,
    TOKENS_PATH,
    VERIFY_PATH,
    WORKERS_NAME,
    ZONE_ID,
    ZONE_KEY,
    CloudflareAccount,
    as_dict,
    as_list,
    assert_no_values,
    grants,
    make_context,
    make_runner,
    printed,
    wanted,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable

API = f"api.{DOMAIN}"
TARGET = "d1111example.cloudfront.example.net"
ACCOUNT_SECRET = "CLOUDFLARE_ACCOUNT_ID"  # noqa: S105 - A secret's name, no secret.
WORKERS_SECRET = "CLOUDFLARE_WORKERS_TOKEN"  # noqa: S105 - Likewise.
API_SECRET = "CLOUDFLARE_API_TOKEN"  # noqa: S105 - Likewise.
# What D220 took away: no string of the package MAY hold one of these.
GONE_PHRASES = ("/user/tokens", "Create additional tokens", "Workers Scripts Write")


def _session(tmp_path: Path, account: CloudflareAccount) -> CloudflareSession:
    return CloudflareSession(make_context(tmp_path, account))


def _assert_a_refusal_that_is_safe(account: CloudflareAccount, error: Exception) -> None:
    # A message starts with a capital and holds no id, no token value and no `/user` path.
    message = str(error)
    assert message[:1].isupper()
    for secret in (ACCOUNT_ID, OTHER_ACCOUNT_ID, ZONE_ID):
        assert secret not in message
    assert_no_values(account, message)
    assert "/user" not in message


# The account: `GET /accounts`, then the verify, once a session.


def test_the_account_is_read_from_accounts_then_verified_at_its_own_address(
    tmp_path: Path,
) -> None:
    """D221: `GET /accounts`, then `GET /accounts/{id}/tokens/verify`, each with the owner's token.

    https://developers.cloudflare.com/api/resources/accounts/methods/list/ and
    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/verify/;
    the probe: HTTP 200, exactly one account, and the token `active`.
    """
    account = CloudflareAccount()
    assert _session(tmp_path, account).account_id() == ACCOUNT_ID
    asked = [(request.method, request.path) for request in account.fake.requests]
    assert asked == [("GET", "/accounts"), ("GET", VERIFY_PATH)]
    assert all(
        account.role_of(request.authorization) == "owner" for request in account.fake.requests
    )
    assert account.writes() == []


def test_the_account_is_learned_once_and_then_kept(tmp_path: Path) -> None:
    """A second call of `account_id`, or a lookup token and a setup token, ask nothing again."""
    account = CloudflareAccount()
    session = _session(tmp_path, account)
    assert session.account_id() == session.account_id()
    session.lookup()
    session.dns()
    assert [r.path for r in account.fake.requests].count("/accounts") == 1
    assert [r.path for r in account.fake.requests].count(VERIFY_PATH) == 1
    account.assert_who_asked()


def test_a_check_a_run_and_a_state_in_one_process_ask_for_the_account_once(tmp_path: Path) -> None:
    """The stages of a process share one session, so they share one account read (D221)."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account)
    STAGE.check(context)
    STAGE.run(context)
    STAGE.state(context)
    paths = [request.path for request in account.fake.requests]
    assert paths.count("/accounts") == 1
    assert paths.count(VERIFY_PATH) == 1


# A user-owned token given by mistake, in both shapes it takes (D221; the research page).


def test_a_token_that_sees_no_account_is_refused_saying_which_token_to_make(
    tmp_path: Path,
) -> None:
    """Shape one, a user-owned token: `GET /accounts` lists none. Exit 3; nothing else is asked."""
    account = CloudflareAccount()
    account.accounts.clear()
    with pytest.raises(CheckRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert "Account API Tokens" in message
    assert "0" in message
    assert stop.value.code == 3  # noqa: PLR2004
    _assert_a_refusal_that_is_safe(account, stop.value)
    assert [request.path for request in account.fake.requests] == ["/accounts"]


def test_a_token_that_sees_two_accounts_is_refused_saying_how_many(tmp_path: Path) -> None:
    """More than one account: exit 3, the count, and which token to make; no verify is asked."""
    account = CloudflareAccount()
    account.accounts.append({"id": OTHER_ACCOUNT_ID, "name": "Another"})
    with pytest.raises(CheckRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert "2" in message
    assert "Account API Tokens" in message
    assert stop.value.code == 3  # noqa: PLR2004
    _assert_a_refusal_that_is_safe(account, stop.value)
    assert VERIFY_PATH not in [request.path for request in account.fake.requests]


@pytest.mark.parametrize("status", [400, 401, 403, 404])
def test_a_verify_refused_as_for_a_user_token_is_refused_saying_which_token_to_make(
    tmp_path: Path, status: int
) -> None:
    """Shape two, a user-owned token: the account lists one, and the verify there is refused.

    The probe's own 401 words, `1000 Invalid API Token`, for a token the address does not know
    (docs/research/cloudflare-tokens.md). Exit 3, with Cloudflare's words and which token to make.
    """
    account = CloudflareAccount()
    account.fake.refuse("GET", VERIFY_PATH, [(1000, "Invalid API Token")], status=status)
    with pytest.raises(CheckRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert "Invalid API Token" in message
    assert "Account API Tokens" in message
    assert stop.value.code == 3  # noqa: PLR2004
    _assert_a_refusal_that_is_safe(account, stop.value)


@pytest.mark.parametrize("status", [429, 500, 502, 503])
def test_a_verify_refused_for_another_reason_is_cloudflares_refusal_and_exit_6(
    tmp_path: Path, status: int
) -> None:
    """A 429 or a 5xx says nothing of the token: `ProviderRefused`, with Cloudflare's words."""
    account = CloudflareAccount()
    account.fake.refuse("GET", VERIFY_PATH, [(1015, "Made up: try again later")], status=status)
    with pytest.raises(ProviderRefused) as stop:
        _session(tmp_path, account).account_id()
    assert "Made up: try again later" in str(stop.value)
    assert stop.value.provider == "Cloudflare"
    assert stop.value.code == 6  # noqa: PLR2004
    assert_no_values(account, str(stop.value))


@pytest.mark.parametrize("path", [VERIFY_PATH, GROUPS_PATH, TOKENS_PATH])
def test_an_answer_that_is_no_envelope_names_the_path_without_the_accounts_id(
    tmp_path: Path, path: str
) -> None:
    """A gateway's HTML 502, made up: exit 6, the path and the status, and no account id (D92)."""
    account = CloudflareAccount()
    account.fake.route("GET", path, lambda _: httpx.Response(502, text="<html>Bad</html>"))
    with pytest.raises(ProviderRefused) as stop:
        _session(tmp_path, account).lookup()
    message = str(stop.value)
    assert "HTTP 502" in message
    assert "/accounts/<account id>/tokens" in message
    _assert_a_refusal_that_is_safe(account, stop.value)


def test_a_token_list_of_another_shape_is_refused_without_the_accounts_id(tmp_path: Path) -> None:
    """An answer that is no list of objects names the path, its account's id left out."""
    account = CloudflareAccount()
    account.fake.route("GET", TOKENS_PATH, lambda _: cloudflare_success({"not": "a list"}))
    with pytest.raises(ProviderRefused, match="is not a list of objects") as stop:
        _session(tmp_path, account).lookup()
    _assert_a_refusal_that_is_safe(account, stop.value)


@pytest.mark.parametrize("status", ["disabled", "expired"])
def test_a_token_that_is_not_active_is_refused_saying_which_token_to_make(
    tmp_path: Path, status: str
) -> None:
    """The verify answers, and its `status` is not `active`: exit 3, the status, which token."""
    account = CloudflareAccount()
    account.owner_status = status
    with pytest.raises(CheckRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert status in message
    assert "Account API Tokens" in message
    assert stop.value.code == 3  # noqa: PLR2004
    _assert_a_refusal_that_is_safe(account, stop.value)


def test_accounts_refused_is_exit_6_with_cloudflares_words_and_no_blame_on_the_token(
    tmp_path: Path,
) -> None:
    """Cloudflare documents no permission for `GET /accounts`, and the refusal says so (D221).

    Exit 6 with Cloudflare's words, and a sentence that the permission the call takes is not
    documented, so that the owner is not told the token is wrong when it MAY not be.
    """
    account = CloudflareAccount()
    account.fake.refuse(
        "GET", "/accounts", [(9109, "Unauthorized to access requested resource")], status=403
    )
    with pytest.raises(ProviderRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert "Unauthorized to access requested resource" in message
    assert "does not document" in message
    assert stop.value.code == 6  # noqa: PLR2004
    assert [request.path for request in account.fake.requests] == ["/accounts"]
    assert_no_values(account, message)


def test_a_401_at_accounts_is_a_refused_token_saying_which_token_to_make(tmp_path: Path) -> None:
    """Cloudflare does not accept the token at all: exit 3, with its words and what to make (D224).

    The words are the probe's, for a rolled value (docs/research/cloudflare-tokens.md).
    """
    account = CloudflareAccount()
    account.fake.refuse("GET", "/accounts", [(1000, "Invalid API Token")], status=401)
    with pytest.raises(CheckRefused) as stop:
        _session(tmp_path, account).account_id()
    message = str(stop.value)
    assert "Invalid API Token" in message
    assert "Account API Tokens" in message
    assert "does not document" not in message
    assert stop.value.code == 3  # noqa: PLR2004
    _assert_a_refusal_that_is_safe(account, stop.value)


def test_a_token_refused_for_the_account_mints_and_deletes_nothing(tmp_path: Path) -> None:
    """With no account the session goes no further: no token is listed, minted or deleted."""
    account = CloudflareAccount()
    account.accounts.clear()
    context = make_context(tmp_path, account)
    with pytest.raises(CheckRefused):
        STAGE.run(context)
    assert account.writes() == []
    assert TOKENS_PATH not in [request.path for request in account.fake.requests]
    assert make_runner().calls == []


@pytest.mark.parametrize(
    ("setup", "code", "words"),
    [
        ("none", 3, "Account API Tokens"),
        ("verify-401", 3, "Account API Tokens"),
        ("accounts-401", 3, "does not accept the token"),
        ("accounts-403", 6, "does not document"),
    ],
)
def test_the_command_ends_in_the_right_exit_for_each_refusal_of_the_account(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, setup: str, code: int, words: str
) -> None:
    """`setup cloudflare` through the command: exit 3 or 6, the words printed, nothing minted."""
    hide_other_stages(monkeypatch, "cloudflare")
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    if setup == "none":
        account.accounts.clear()
    elif setup == "verify-401":
        account.fake.refuse("GET", VERIFY_PATH, [(1000, "Invalid API Token")], status=401)
    elif setup == "accounts-401":
        account.fake.refuse("GET", "/accounts", [(1000, "Invalid API Token")], status=401)
    else:
        account.fake.refuse("GET", "/accounts", [(10000, "Authentication error")], status=403)
    assert invoke(rig, ["setup", "cloudflare", *REQUIRED_FLAGS]) == code
    assert words in rig.output()
    assert account.writes() == []
    assert_no_values(account, rig.output())
    assert_lines_capitalized(rig.output())


# The permission groups: one request a session, with no parameter (D221).


def test_a_whole_setup_of_the_cloudflare_stage_reads_the_groups_in_one_request(
    tmp_path: Path,
) -> None:
    """Lookup, deploy and setup tokens all take their ids from the one list, read once.

    The request holds no `page`, no `per_page` and no `name`: the list ignores them (the research
    page), and a reader that sent them and read the answer by page would never end.
    """
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner())
    STAGE.check(context)
    STAGE.run(context)
    context.dns().ensure_record(API, "CNAME", TARGET, step="clerk")
    STAGE.state(context)
    assert {body["name"] for body in account.minted()} == {
        LOOKUP_NAME,
        DNS_NAME,
        WORKERS_NAME,
        SETUP_NAME,
    }
    (asked,) = account.group_requests()
    assert asked.params == {}
    assert asked.path == GROUPS_PATH
    account.assert_who_asked()


def test_a_second_session_reads_the_groups_again_and_only_once_more(tmp_path: Path) -> None:
    """A session is one process: a new one reads the list afresh, once, for its two tokens."""
    account = CloudflareAccount()
    first = _session(tmp_path, account)
    first.lookup()
    first.dns()
    second = _session(tmp_path, account)
    second.lookup()
    second.dns()
    assert len(account.group_requests()) == 2  # noqa: PLR2004


# The tokens' exact grants (D220, D221; the research page's names and the nested form).


def _all_four(tmp_path: Path) -> tuple[CloudflareAccount, dict[str, dict[str, object]]]:
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner())
    STAGE.run(context)
    context.dns().ensure_record(API, "CNAME", TARGET, step="clerk")
    bodies = {str(body["name"]): body for body in account.minted()}
    assert set(bodies) == {LOOKUP_NAME, DNS_NAME, WORKERS_NAME, SETUP_NAME}
    return account, bodies


def test_the_four_tokens_hold_exactly_what_the_design_says(tmp_path: Path) -> None:
    """D220, D221: each token's grants, to the resource and the group, and no more."""
    _, bodies = _all_four(tmp_path)
    assert grants(bodies[DNS_NAME]) == wanted((ZONE_KEY, "DNS Write"))
    assert grants(bodies[SETUP_NAME]) == wanted((ZONE_KEY, "DNS Write"))
    assert grants(bodies[WORKERS_NAME]) == wanted(
        (ACCOUNT_KEY, "Workers Admin"), (ZONE_KEY, "Workers Routes Write")
    )
    assert grants(bodies[LOOKUP_NAME]) == wanted(
        (ACCOUNT_ZONES, "Zone Read"),
        (ACCOUNT_KEY, "Account Settings Read"),
        (ACCOUNT_KEY, "Workers Content Read-Only"),
    )


def test_the_lookup_tokens_zones_are_named_by_the_nested_resource_form(tmp_path: Path) -> None:
    """The probe's form: `{"com.cloudflare.api.account.<id>": {"...account.zone.*": "*"}}`.

    https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/ and the research
    page ("every zone of it, by the nested resource form"). The account's own key holds `*`.
    """
    _, bodies = _all_four(tmp_path)
    resources = [
        as_dict(as_dict(policy)["resources"]) for policy in as_list(bodies[LOOKUP_NAME]["policies"])
    ]
    assert {ACCOUNT_KEY: {EVERY_ZONE: "*"}} in resources
    assert {ACCOUNT_KEY: "*"} in resources
    assert len(resources) == 2  # noqa: PLR2004


def test_the_workers_token_holds_the_role_of_the_whole_product_and_no_legacy_group(
    tmp_path: Path,
) -> None:
    """Workers Admin, at the account's scope, and the one zone's Workers Routes Write (D220).

    Neither the Legacy Workers groups nor `Individual Workers`' one-Worker roles are in it.
    """
    account, bodies = _all_four(tmp_path)
    held = {group for _, _, group in grants(bodies[WORKERS_NAME])}
    assert held == {GROUP_IDS["Workers Admin"], GROUP_IDS["Workers Routes Write"]}
    account.assert_no_legacy_group_and_no_user_path()


def test_no_token_holds_a_legacy_group_and_no_request_is_for_a_user_path(tmp_path: Path) -> None:
    """Across a `check`, a `run`, a DNS write and a `state`: no Legacy group, no `/user` path."""
    account, bodies = _all_four(tmp_path)
    account.assert_no_legacy_group_and_no_user_path()
    account.assert_who_asked()
    legacy = {GROUP_IDS[name] for name in ("Workers Scripts Read", "Workers Scripts Write")}
    for body in bodies.values():
        assert legacy.isdisjoint(group for _, _, group in grants(body))
    assert not [r for r in account.fake.requests if "/user" in r.path]


def test_the_fake_fails_a_test_that_calls_a_user_path(tmp_path: Path) -> None:
    """**Proof the fake bites**: there is no `/user/tokens` route, so a call to one is a failure."""
    account = CloudflareAccount()
    client = _session(tmp_path, account).owner()
    with pytest.raises(AssertionError, match="no answer"):
        client.get("/user/tokens/verify", step="cloudflare")
    with pytest.raises(AssertionError, match="no answer"):
        client.post("/user/tokens", step="cloudflare", body={"name": "x", "policies": []})


# A refused grant: Cloudflare refusing `POST .../tokens` for a permission (D221's "refused grant").


def _refuse_workers_admin(
    account: CloudflareAccount,
) -> Callable[[httpx.Request], httpx.Response]:
    # The probe showed grants Cloudflare accepted; its words for one it refuses are made up.
    def handle(request: httpx.Request) -> httpx.Response:
        body = json.loads(request.content)
        if GROUP_IDS["Workers Admin"] in {group for _, _, group in grants(body)}:
            return cloudflare_refusal(
                [(1003, "Made up: this token may not grant Workers Admin")], status=403
            )
        return account.create_token(request)

    return handle


def test_a_refused_grant_is_exit_6_with_cloudflares_words_and_sets_nothing(tmp_path: Path) -> None:
    """Cloudflare refusing the first token's grant: exit 6, its words, and nothing in the fork."""
    account = CloudflareAccount()
    account.fake.refuse(
        "POST", TOKENS_PATH, [(1003, "Made up: this token may not grant Zone Read")], status=403
    )
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.run(context)
    assert "Made up: this token may not grant Zone Read" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    assert runner.calls_to("gh", "secret") == []
    assert account.tokens == {}
    assert_no_values(account, str(stop.value), printed(context))


def test_a_refused_grant_of_the_workers_token_leaves_nothing_of_it_in_the_fork(
    tmp_path: Path,
) -> None:
    """Workers Admin refused: the DNS secret is set; the Workers one and the account's are not."""
    account = CloudflareAccount()
    account.fake.route("POST", TOKENS_PATH, _refuse_workers_admin(account))
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.run(context)
    assert "Made up: this token may not grant Workers Admin" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    set_names = [call.args[3] for call in runner.calls_to("gh", "secret", "set")]
    assert set_names == [API_SECRET]
    assert WORKERS_SECRET not in set_names
    assert ACCOUNT_SECRET not in set_names
    assert account.named(WORKERS_NAME) == []
    record = context.record("cloudflare")
    assert record.get(f"{WORKERS_SECRET}_set") is not True
    assert_no_values(account, str(stop.value), printed(context))


def test_a_grant_of_a_group_that_cannot_be_selected_is_refused_by_the_fake(
    tmp_path: Path,
) -> None:
    """`Account API Tokens Write` shows `is_selectable` false: a body holding it is refused."""
    account = CloudflareAccount()
    client = _session(tmp_path, account).owner()
    body = {
        "name": DNS_NAME,
        "policies": [
            {
                "effect": "allow",
                "resources": {ACCOUNT_KEY: "*"},
                "permission_groups": [{"id": GROUP_IDS["Account API Tokens Write"]}],
            }
        ],
    }
    with pytest.raises(ProviderRefused) as stop:
        client.post(TOKENS_PATH, step="cloudflare", body=body)
    assert "Invalid permission group" in str(stop.value)
    assert account.tokens == {}


# Zones: an account-owned token sees its own account's zones only.


def test_a_zone_of_the_same_name_in_another_account_is_not_seen(tmp_path: Path) -> None:
    """The lookup token reads one account's zones (D220), so another account's is no second zone."""
    account = CloudflareAccount()
    account.zones.append(
        {
            "id": OTHER_ZONE_ID,
            "name": DOMAIN,
            "account": {"id": OTHER_ACCOUNT_ID, "name": "Another"},
        }
    )
    session = _session(tmp_path, account)
    zone = session.zone()
    assert (zone.zone_id, zone.account_id) == (ZONE_ID, ACCOUNT_ID)


# A dry run calls nothing, not even the account.


@pytest.mark.parametrize(
    "argv",
    [
        ["--dry-run", "setup", "cloudflare"],
        ["--dry-run", "setup"],
        ["--dry-run", "status"],
        ["--dry-run", "teardown"],
    ],
    ids=["setup-cloudflare", "setup", "status", "teardown"],
)
def test_a_dry_run_asks_cloudflare_nothing_not_even_for_the_account(
    tmp_path: Path, argv: list[str]
) -> None:
    """D176: `GET /accounts` is a call too; a dry run makes none, and prints capitalized lines."""
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    assert invoke(rig, [*argv, *REQUIRED_FLAGS]) == 0
    assert account.fake.requests == []
    assert rig.runner.calls == []
    assert_lines_capitalized(rig.output())


def test_a_dry_run_session_asks_for_no_account_and_mints_nothing(tmp_path: Path) -> None:
    """A session of a dry run refuses to mint before it asks anything."""
    account = CloudflareAccount()
    session = CloudflareSession(make_context(tmp_path, account, dry_run=True))
    with pytest.raises(Exception, match="dry run"):
        session.lookup()
    with pytest.raises(Exception, match="dry run"):
        session.dns()
    assert account.fake.requests == []
    assert STAGE.plan(make_context(tmp_path, account, dry_run=True))
    assert account.fake.requests == []


# The source: no string of the package holds what D220 took away (D220, D221).


def strings_holding(source: str, phrases: Iterable[str]) -> list[tuple[int, str]]:
    """Return each `(line, phrase)` where a string of `source` holds a phrase.

    Every string constant is read, a module's, a class's and a function's docstring and the parts
    of an f-string included, with its white space made single, so that a phrase a line wraps in
    two is still found. A comment is no string and is not read.
    """
    found: list[tuple[int, str]] = []
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            text = " ".join(node.value.split())
            found.extend((node.lineno, phrase) for phrase in phrases if phrase in text)
    return found


def _package_sources() -> dict[str, str]:
    root = Path(itinerarywatch_setup.__file__).parent
    sources = {path.name: path.read_text(encoding="utf-8") for path in sorted(root.glob("*.py"))}
    assert "cloudflare_tokens.py" in sources
    return sources


@pytest.mark.parametrize("phrase", GONE_PHRASES)
def test_the_source_check_finds_a_phrase_when_it_is_there(phrase: str) -> None:
    """**Proof the check bites**: each phrase is found in a plain string, a docstring and a wrap."""
    plain = f'MESSAGE = "See {phrase} here."\n'
    assert strings_holding(plain, GONE_PHRASES) == [(1, phrase)]
    docstring = f'def f():\n    """Say {phrase}."""\n'
    assert strings_holding(docstring, GONE_PHRASES) == [(2, phrase)]
    first, space, rest = phrase.partition(" ")
    if space:
        wrapped = f'TEXT = (\n    "Say {first}"\n    "\\n  {rest}"\n)\n'
        assert strings_holding(wrapped, [phrase]) == [(2, phrase)]
    fstring = f'NAME = f"Use {{1}} {phrase} now"\n'
    assert strings_holding(fstring, GONE_PHRASES) == [(1, phrase)]


def test_the_source_check_leaves_a_comment_and_clean_strings_alone() -> None:
    """A comment is no string, and a string without a phrase is clean."""
    clean = '# Create additional tokens is old.\nTEXT = "Account API tokens."\n'
    assert strings_holding(clean, GONE_PHRASES) == []


def test_no_string_of_the_package_holds_what_d220_took_away() -> None:
    """No string, docstrings included, names `/user/tokens`, a template or the Legacy permission.

    The scan reads every module of `itinerarywatch_setup`; the check above shows it finds each
    phrase, so that a clean result here is not a scan that looked at nothing.
    """
    found = {
        name: strings_holding(source, GONE_PHRASES) for name, source in _package_sources().items()
    }
    assert {name: hits for name, hits in found.items() if hits} == {}


def test_the_scan_reads_the_modules_that_make_tokens() -> None:
    """The scan covers the modules that matter: it reads their strings, which are not few."""
    sources = _package_sources()
    for name in ("cloudflare_tokens.py", "stage_cloudflare.py", "teardown_tokens.py"):
        assert name in sources
        assert strings_holding(sources[name], ("Cloudflare",))
