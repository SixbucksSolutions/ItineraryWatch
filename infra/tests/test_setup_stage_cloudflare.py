"""Tests of the setup command's `cloudflare` stage (E0.10-T02-S02, D168, D169, D177, D179, D181).

RFC 2119 keywords; the capitals are load-bearing. Every request goes to `CloudflareAccount`
(`test_setup_cloudflare_tokens.py`), which answers in Cloudflare's documented shapes and refuses a
call made with the wrong token, and every `gh` call to a `FakeRunner`. The rules checked:

- **The owner's token is an account-owned one, for `/accounts` and `/accounts/{id}/tokens*` only**
  (D181, D220): the lookup token reads the zone and the Workers, and the setup token writes the
  zone's DNS. **No request is for a `/user` path.**
- **The deploy's two tokens are named for the domain, found by name, and never made twice**
  (D179, 2): one found and not recorded as set is rolled, and its new value is set.
- **The command MUST NOT change or delete a token that is not its own** (D179, 2).
- **No token value MAY reach an output, an exception or the saved file** (D168).
- **`check` reads, bar the one lookup token it mints; `plan` and `--dry-run` call nothing.**
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_cloudflare import STAGE
from itinerarywatch_setup.stages import StageState
from tests.setup_fakes import cloudflare_refusal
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
    FOREIGN_NAMES,
    FORK,
    LOOKUP_MINUTES,
    LOOKUP_NAME,
    OTHER_ZONE_ID,
    SETUP_NAME,
    TOKENS_PATH,
    VERIFY_PATH,
    WORKERS_NAME,
    ZONE_ID,
    ZONE_KEY,
    CloudflareAccount,
    answer_github,
    as_dict,
    assert_expires_in,
    assert_no_values,
    assert_run_leaks_nothing,
    grants,
    make_context,
    make_runner,
    printed,
    wanted,
)

if TYPE_CHECKING:
    from pathlib import Path

    import httpx

    from itinerarywatch_setup.stages import Context
    from tests.setup_fakes import FakeRunner

WORKER = "itinerarywatch-web"
DEPLOY_KEY = "web_worker_deployed"
API_SECRET = "CLOUDFLARE_API_TOKEN"  # noqa: S105 - A secret's name, no secret.
WORKERS_SECRET = "CLOUDFLARE_WORKERS_TOKEN"  # noqa: S105 - Likewise.
ACCOUNT_SECRET = "CLOUDFLARE_ACCOUNT_ID"  # noqa: S105 - Likewise.
LOOKUP_ALL = wanted(
    (ACCOUNT_ZONES, "Zone Read"),
    (ACCOUNT_KEY, "Account Settings Read"),
    (ACCOUNT_KEY, "Workers Content Read-Only"),
)


def _secrets(runner: FakeRunner) -> list[tuple[str, str | None]]:
    # Each `gh secret set <name> --repo <fork>`: its name and what was given on standard input.
    found: list[tuple[str, str | None]] = []
    for call in runner.calls_to("gh", "secret", "set"):
        assert call.args[4:] == ("--repo", FORK)
        found.append((call.args[3], call.stdin))
    return found


def _serving(account: CloudflareAccount, hostname: str, service: str = WORKER) -> None:
    # https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/list/
    account.domains.append(
        {
            "id": f"{0x3000 + len(account.domains):032x}",
            "hostname": hostname,
            "service": service,
            "zone_id": ZONE_ID,
            "zone_name": DOMAIN,
            "environment": "production",
        }
    )


def _again(
    context: Context, runner: FakeRunner, account: CloudflareAccount, tmp_path: Path
) -> Context:
    # A new process: the saved file read again, a new client, and so a new lookup token.
    context.save()
    saved = SavedState.load(context.saved_path)
    assert saved is not None
    return make_context(tmp_path, account, runner=runner, saved=saved)


def _first_run(tmp_path: Path) -> tuple[CloudflareAccount, FakeRunner, Context]:
    account = CloudflareAccount()
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    STAGE.run(context)
    return account, runner, context


# The stage's face.


def test_the_stage_is_named_and_described() -> None:
    """The frame finds it as `cloudflare`; its summary and description start with a capital."""
    assert STAGE.name == "cloudflare"
    assert STAGE.summary[:1].isupper()
    assert STAGE.description[:1].isupper()


# `check`.


def test_check_passes_on_a_fresh_account_and_mints_only_the_lookup_token(tmp_path: Path) -> None:
    """D181: `check` reads, and the one change it makes is the lookup token, of reads only."""
    account = CloudflareAccount()
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    STAGE.check(context)
    assert [(request.method, request.path) for request in account.writes()] == [
        ("POST", TOKENS_PATH)
    ]
    (body,) = account.minted()
    assert body["name"] == LOOKUP_NAME
    assert grants(body) == LOOKUP_ALL
    assert_expires_in(body, LOOKUP_MINUTES)
    assert runner.calls_to("gh", "secret") == []
    account.assert_who_asked()
    assert_run_leaks_nothing(account, context, runner)


def test_check_verifies_the_owners_token_and_asks_for_the_zone_by_name(tmp_path: Path) -> None:
    """The verify goes with the owner's token, and `GET /zones?name=<domain>` with the lookup's.

    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/verify/
    and https://developers.cloudflare.com/api/resources/zones/methods/list/
    """
    account = CloudflareAccount()
    STAGE.check(make_context(tmp_path, account))
    (verify,) = account.requests("GET", VERIFY_PATH)
    assert account.role_of(verify.authorization) == "owner"
    zones = [request for request in account.requests("GET") if request.path == "/zones"]
    assert [request.params["name"] for request in zones] == [DOMAIN]
    assert all(account.role_of(request.authorization) == LOOKUP_NAME for request in zones)


@pytest.mark.parametrize("status", ["disabled", "expired"])
def test_check_refuses_an_owner_token_that_is_not_active(tmp_path: Path, status: str) -> None:
    """Exit 3, saying to make a new account-owned one, whose words name its one permission."""
    account = CloudflareAccount()
    account.owner_status = status
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(make_context(tmp_path, account))
    assert "Account API Tokens" in str(stop.value)
    assert "Create additional tokens" not in str(stop.value)
    assert f"Cloudflare says {status}" in str(stop.value)
    assert str(stop.value).count("not active") == 1
    assert stop.value.code == 3  # noqa: PLR2004
    assert str(stop.value)[:1].isupper()


def test_check_writes_no_record(tmp_path: Path) -> None:
    """`check` MUST NOT write the saved record: the zone's ids are recorded by `run` only."""
    context = make_context(tmp_path, CloudflareAccount())
    STAGE.check(context)
    assert "cloudflare" not in context.saved.stages
    STAGE.state(context)
    assert "cloudflare" not in context.saved.stages


def test_run_records_the_zones_and_the_accounts_ids(tmp_path: Path) -> None:
    """The ids `check` read are recorded once `run` reaches them; ids, never a value."""
    _, _, context = _first_run(tmp_path)
    record = context.saved.stages["cloudflare"]
    assert record["zone_id"] == ZONE_ID
    assert record["account_id"] == ACCOUNT_ID


def test_check_says_cloudflares_words_when_it_refuses_the_owners_token(tmp_path: Path) -> None:
    """A refusal of the verify that is not about whose token it is, a 500, is Cloudflare's: exit 6.

    A 401 there is a token that is not the account's (`test_setup_cloudflare_account.py`).
    """
    account = CloudflareAccount()
    account.fake.refuse("GET", VERIFY_PATH, [(1000, "Invalid API Token")], status=500)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.check(make_context(tmp_path, account))
    assert "Invalid API Token" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    assert_no_values(account, str(stop.value))


def test_check_deletes_this_domains_earlier_lookup_tokens_by_exact_name_first(
    tmp_path: Path,
) -> None:
    """D181: the earlier lookup tokens of the domain go before the new one, and no other does."""
    account = CloudflareAccount()
    earlier = [account.add_token(LOOKUP_NAME), account.add_token(LOOKUP_NAME)]
    bystanders = [account.add_token(name) for name in FOREIGN_NAMES]
    STAGE.check(make_context(tmp_path, account))
    deleted = [request.path for request in account.requests("DELETE")]
    assert sorted(deleted) == sorted(f"{TOKENS_PATH}/{token.id}" for token in earlier)
    assert all(token.id in account.tokens for token in bystanders)
    assert len(account.named(LOOKUP_NAME)) == 1
    order = [(request.method, request.path) for request in account.fake.requests]
    mint = order.index(("POST", TOKENS_PATH))
    assert all(order.index(("DELETE", path)) < mint for path in deleted)
    account.assert_who_asked()


def test_the_lookup_token_is_minted_once_for_a_check_and_a_run(tmp_path: Path) -> None:
    """One process, one lookup token: `check`, then `run`, then `state` mint it once (D181)."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account)
    STAGE.check(context)
    STAGE.run(context)
    STAGE.state(context)
    assert len(account.minted(LOOKUP_NAME)) == 1
    assert account.requests("DELETE") == []
    account.assert_who_asked()


def test_a_second_process_mints_a_new_lookup_token_and_deletes_the_first(tmp_path: Path) -> None:
    """D181: held in memory only, so a new process makes its own and deletes the earlier one."""
    account = CloudflareAccount()
    STAGE.check(make_context(tmp_path, account))
    (first,) = account.named(LOOKUP_NAME)
    STAGE.check(make_context(tmp_path, account))
    (second,) = account.named(LOOKUP_NAME)
    assert second.id != first.id
    assert [request.path for request in account.requests("DELETE")] == [f"{TOKENS_PATH}/{first.id}"]


def test_check_refuses_a_zone_that_is_not_seen_and_says_what_to_do(tmp_path: Path) -> None:
    """Zero zones named for the domain: exit 3, add the domain to the Cloudflare account."""
    account = CloudflareAccount()
    account.zones.clear()
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(make_context(tmp_path, account))
    assert DOMAIN in str(stop.value)
    assert "add" in str(stop.value).lower()
    assert "Cloudflare" in str(stop.value)
    assert stop.value.code == 3  # noqa: PLR2004


def test_check_refuses_a_zone_that_is_seen_twice_saying_how_many(tmp_path: Path) -> None:
    """More than one zone of the name: exit 3, naming the domain and the count."""
    account = CloudflareAccount()
    account.zones.append(
        {"id": OTHER_ZONE_ID, "name": DOMAIN, "account": {"id": ACCOUNT_ID, "name": "Example"}}
    )
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(make_context(tmp_path, account))
    assert DOMAIN in str(stop.value)
    assert "2" in str(stop.value)
    assert stop.value.code == 3  # noqa: PLR2004


# The Worker check (D169, D177, D179, 5).


def test_a_worker_that_does_not_exist_yet_passes(tmp_path: Path) -> None:
    """No script of the name: it is the instance's to make."""
    account = CloudflareAccount()
    account.scripts.append("someone-elses-worker")
    STAGE.check(make_context(tmp_path, account))
    scripts = [request for request in account.requests("GET") if request.path.endswith("/scripts")]
    assert scripts
    assert all(account.role_of(request.authorization) == LOOKUP_NAME for request in scripts)


def test_a_worker_that_serves_the_instances_domain_is_its_own(tmp_path: Path) -> None:
    """The custom domains hold `hostname == domain` with the Worker as `service`.

    https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/list/
    """
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    _serving(account, DOMAIN)
    _serving(account, f"www.{DOMAIN}")
    STAGE.check(make_context(tmp_path, account))
    account.assert_who_asked()


def test_a_worker_the_saved_record_says_this_instance_deployed_is_its_own(tmp_path: Path) -> None:
    """E0.10-T03-S01 records `web_worker_deployed`: a run stopped half-way can run again."""
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    context = make_context(tmp_path, account)
    context.saved.stages["deploy"] = {DEPLOY_KEY: True}
    STAGE.check(context)


@pytest.mark.parametrize(
    "served",
    [
        ["www.example.org"],
        [f"www.{DOMAIN}"],
        ["www.example.org", "shop.example.org"],
        [],
    ],
    ids=["another-domain", "a-subdomain-of-ours", "two-other-domains", "no-domain"],
)
def test_a_worker_that_is_another_instances_is_refused_naming_it_and_its_domains(
    tmp_path: Path, served: list[str]
) -> None:
    """Exit 3, naming the Worker and the domains it serves, and saying to choose another name."""
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    for hostname in served:
        _serving(account, hostname)
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(make_context(tmp_path, account))
    message = str(stop.value)
    assert WORKER in message
    assert all(hostname in message for hostname in served)
    assert "another" in message.lower()
    assert stop.value.code == 3  # noqa: PLR2004


def test_a_worker_with_the_domain_served_by_another_worker_is_not_ours(tmp_path: Path) -> None:
    """The domain is held by a different service: the Worker of the name is not this instance's."""
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    _serving(account, DOMAIN, "some-other-worker")
    with pytest.raises(CheckRefused):
        STAGE.check(make_context(tmp_path, account))


def test_a_record_that_does_not_say_deployed_does_not_make_the_worker_ours(tmp_path: Path) -> None:
    """The record's key MUST be true (`is True`), not merely there."""
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    context = make_context(tmp_path, account)
    context.saved.stages["deploy"] = {DEPLOY_KEY: False}
    with pytest.raises(CheckRefused):
        STAGE.check(context)


def test_the_worker_checked_is_the_owners_own_name(tmp_path: Path) -> None:
    """The name is `web_worker_name`, never a fixed one."""
    account = CloudflareAccount()
    account.scripts.append(WORKER)
    STAGE.check(make_context(tmp_path, account, web_worker_name="my-own-worker"))
    account.scripts.append("my-own-worker")
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(make_context(tmp_path, account, web_worker_name="my-own-worker"))
    assert "my-own-worker" in str(stop.value)


# `run`: the first run, end to end.


def test_the_first_run_makes_both_deploy_tokens_and_sets_the_three_secrets(tmp_path: Path) -> None:
    """D168, D179 (2), docs/setup-by-hand.md 4.3 and 4.4: in order, each value on standard input."""
    account, runner, context = _first_run(tmp_path)
    (dns,) = account.named(DNS_NAME)
    (workers,) = account.named(WORKERS_NAME)
    assert _secrets(runner) == [
        (API_SECRET, dns.value),
        (WORKERS_SECRET, workers.value),
        (ACCOUNT_SECRET, ACCOUNT_ID),
    ]
    minted = [body["name"] for body in account.minted()]
    assert minted.index(LOOKUP_NAME) < minted.index(DNS_NAME) < minted.index(WORKERS_NAME)
    record = context.record("cloudflare")
    assert record["zone_id"] == ZONE_ID
    assert record["account_id"] == ACCOUNT_ID
    assert record[f"{API_SECRET}_token_id"] == dns.id
    assert record[f"{API_SECRET}_set"] is True
    assert record[f"{WORKERS_SECRET}_token_id"] == workers.id
    assert record[f"{WORKERS_SECRET}_set"] is True
    assert record[f"{ACCOUNT_SECRET}_set"] == ACCOUNT_ID
    assert not account.requests("PUT")
    assert not account.requests("DELETE")
    account.assert_who_asked()


def test_the_deploy_tokens_bodies(tmp_path: Path) -> None:
    """The permission ids come from the list by name; the resources are the create page's keys.

    The DNS token: DNS Write on the zone. The Workers token: Workers Admin on the account and
    Workers Routes Write on the zone (D220), and no Legacy Workers group, no User Details Read and
    no DNS permission. Neither has an expiry.
    """
    account, _, _ = _first_run(tmp_path)
    (dns_body,) = account.minted(DNS_NAME)
    (workers_body,) = account.minted(WORKERS_NAME)
    assert grants(dns_body) == wanted((ZONE_KEY, "DNS Write"))
    assert grants(workers_body) == wanted(
        (ACCOUNT_KEY, "Workers Admin"), (ZONE_KEY, "Workers Routes Write")
    )
    assert dns_body.get("expires_on") is None
    assert workers_body.get("expires_on") is None


def test_the_lookup_token_of_a_first_run_only_reads(tmp_path: Path) -> None:
    """D221: Zone Read on the account's zones, Account Settings Read and Workers Content Read-Only.

    The zones are named by the nested resource form the probe made a token with
    (docs/research/cloudflare-tokens.md); the other two are on the account's key.
    """
    account, _, _ = _first_run(tmp_path)
    (body,) = account.minted(LOOKUP_NAME)
    assert grants(body) == LOOKUP_ALL
    assert_expires_in(body, LOOKUP_MINUTES)


def test_the_stage_mints_no_setup_token_for_it_writes_no_dns(tmp_path: Path) -> None:
    """D181: the setup token is the DNS writer's, minted at its first write, and not the stage's."""
    account, _, _ = _first_run(tmp_path)
    assert account.minted(SETUP_NAME) == []


def test_the_run_ends_by_saying_to_delete_the_create_tokens_token(tmp_path: Path) -> None:
    """D168: one last line, that the owner MUST delete the token they made for the command."""
    _, _, context = _first_run(tmp_path)
    lines = [line for line in printed(context).splitlines() if line.strip()]
    assert "Account API tokens" in lines[-1]
    assert "Create additional tokens" not in lines[-1]
    assert "delete" in lines[-1].lower()
    assert_lines_capitalized(printed(context))


def test_no_token_value_is_in_any_output_exception_or_saved_file(tmp_path: Path) -> None:
    """D168: a value is given to `gh` on standard input and goes nowhere else."""
    account, runner, context = _first_run(tmp_path)
    context.save()
    assert context.saved_path.exists()
    assert_run_leaks_nothing(account, context, runner)
    for name, stdin in _secrets(runner):
        assert stdin is not None
        for call in runner.calls_to("gh", "secret", "set", name):
            assert stdin not in " ".join(call.args)
            assert stdin not in json.dumps(call.env or {})


def test_the_fork_is_read_for_the_secrets_repository(tmp_path: Path) -> None:
    """The secrets go to the fork's `full_name`, as `fork.py` reads it from `origin` and GitHub."""
    account = CloudflareAccount()
    runner = make_runner(fork="example-owner/another-fork")
    STAGE.run(make_context(tmp_path, account, runner=runner))
    assert {call.args[5] for call in runner.calls_to("gh", "secret", "set")} == {
        "example-owner/another-fork"
    }


def test_a_clone_of_the_upstream_is_refused_before_a_deploy_token_is_made(tmp_path: Path) -> None:
    """D179 (1): the upstream is never the fork; exit 3, and no deploy token exists after it."""
    account = CloudflareAccount()
    runner = make_runner(fork="SixbucksSolutions/ItineraryWatch")
    with pytest.raises(CheckRefused):
        STAGE.run(make_context(tmp_path, account, runner=runner))
    assert account.named(DNS_NAME) == []
    assert account.named(WORKERS_NAME) == []
    assert runner.calls_to("gh", "secret") == []


# `run` again.


def test_a_run_again_with_everything_right_makes_nothing_and_sets_nothing(tmp_path: Path) -> None:
    """D167: no deploy token minted, none rolled, no secret set; only a new lookup token."""
    account, runner, context = _first_run(tmp_path)
    context.save()
    before = len(account.fake.requests)
    secrets_before = len(_secrets(runner))
    again = _again(context, runner, account, tmp_path)
    STAGE.run(again)
    new = account.fake.requests[before:]
    assert len(_secrets(runner)) == secrets_before
    assert [(request.method) for request in new if request.method == "PUT"] == []
    minted = [as_dict(request.body)["name"] for request in new if request.method == "POST"]
    assert minted == [LOOKUP_NAME]
    assert len(account.named(DNS_NAME)) == 1
    assert len(account.named(WORKERS_NAME)) == 1
    deleted = [request.path for request in new if request.method == "DELETE"]
    assert len(deleted) == 1
    account.assert_who_asked()
    assert_run_leaks_nothing(account, again, runner)


def test_a_run_again_in_one_process_sets_nothing_either(tmp_path: Path) -> None:
    """The same context run twice: the second finds the record and the tokens, and does nothing."""
    account = CloudflareAccount()
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    STAGE.run(context)
    before = len(account.fake.requests)
    STAGE.run(context)
    assert len(_secrets(runner)) == 3  # noqa: PLR2004
    assert all(request.method == "GET" for request in account.fake.requests[before:])


def test_a_run_again_sets_the_account_id_when_the_record_holds_another(tmp_path: Path) -> None:
    """The account's id is set again when the record's does not hold this account's id."""
    _, runner, context = _first_run(tmp_path)
    context.record("cloudflare")[f"{ACCOUNT_SECRET}_set"] = "f" * 28 + "0006"
    STAGE.run(context)
    assert _secrets(runner)[3:] == [(ACCOUNT_SECRET, ACCOUNT_ID)]


# A stopped run.


@pytest.mark.parametrize(
    "record",
    [
        {},
        {"token_id": "same"},
        {"token_id": "other", "set": True},
        {"token_id": "same", "set": False},
    ],
    ids=["no-record", "id-only", "set-for-another-token", "set-false"],
)
def test_a_token_found_that_the_record_does_not_mark_set_is_rolled_then_set(
    tmp_path: Path, record: dict[str, object]
) -> None:
    """D179 (2): a run stopped between mint and set finds the token and never remakes it."""
    account = CloudflareAccount()
    stopped = account.add_token(DNS_NAME)
    old_value = stopped.value
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    saved = context.record("cloudflare")
    if "token_id" in record:
        saved[f"{API_SECRET}_token_id"] = (
            stopped.id if record["token_id"] == "same" else "9" * 32  # noqa: S105 - An id.
        )
    if "set" in record:
        saved[f"{API_SECRET}_set"] = bool(record["set"])
    STAGE.run(context)
    assert len(account.named(DNS_NAME)) == 1
    assert DNS_NAME not in [body["name"] for body in account.minted()]
    (rolled,) = account.requests("PUT")
    assert rolled.path == f"{TOKENS_PATH}/{stopped.id}/value"
    assert account.tokens[stopped.id].value != old_value
    assert _secrets(runner)[0] == (API_SECRET, account.tokens[stopped.id].value)
    assert old_value not in {stdin for _, stdin in _secrets(runner)}
    assert saved[f"{API_SECRET}_token_id"] == stopped.id
    assert saved[f"{API_SECRET}_set"] is True
    account.assert_who_asked()


# `expired` is not tried: Cloudflare's list leaves an expired token out unless asked with
# `include_expired`, which `find_token` does not (D205), so it is not found, and not "not active".
@pytest.mark.parametrize("status", ["disabled"])
@pytest.mark.parametrize(
    ("name", "secret"), [(DNS_NAME, API_SECRET), (WORKERS_NAME, WORKERS_SECRET)]
)
def test_a_deploy_token_that_is_not_active_is_deleted_minted_anew_and_set(
    tmp_path: Path, status: str, name: str, secret: str
) -> None:
    """A token that is not active is deleted and minted anew, never rolled.

    The old id is deleted, a token of the same name and policies is minted, the secret is set,
    and `state` is DONE afterwards.
    """
    account, runner, context = _first_run(tmp_path)
    (old,) = account.named(name)
    (first_body,) = account.minted(name)
    old.status = status
    report = STAGE.state(_again(context, runner, account, tmp_path))
    assert report.state == StageState.NOT_DONE
    assert name in report.detail
    assert "not active" in report.detail
    before = len(_secrets(runner))
    again = _again(context, runner, account, tmp_path)
    STAGE.run(again)
    assert account.requests("PUT") == []
    # The deletes beside it are the earlier lookup tokens', which each new process deletes.
    deleted = [request.path for request in account.requests("DELETE", f"{TOKENS_PATH}/")]
    assert f"{TOKENS_PATH}/{old.id}" in deleted
    assert old.id not in account.tokens
    assert {account.role_of(request.authorization) for request in account.requests("DELETE")} == {
        "owner"
    }
    (new,) = account.named(name)
    assert new.id != old.id
    first, second = account.minted(name)
    assert first == first_body
    assert grants(second) == grants(first)
    assert second.get("expires_on") is None
    assert _secrets(runner)[before:] == [(secret, new.value)]
    assert again.saved.stages["cloudflare"][f"{secret}_token_id"] == new.id
    assert again.saved.stages["cloudflare"][f"{secret}_set"] is True
    assert STAGE.state(_again(again, runner, account, tmp_path)).state == StageState.DONE
    account.assert_who_asked()
    assert_run_leaks_nothing(account, again, runner)


def test_an_active_token_with_its_secret_set_is_left(tmp_path: Path) -> None:
    """Today's behaviour stands for an active token: no delete, no mint, no roll, no secret."""
    account, runner, context = _first_run(tmp_path)
    before = len(account.fake.requests)
    secrets = len(_secrets(runner))
    STAGE.run(_again(context, runner, account, tmp_path))
    methods = {request.method for request in account.fake.requests[before:]}
    assert "PUT" not in methods
    deleted = [request.path for request in account.requests("DELETE")]
    assert all(DNS_NAME not in path for path in deleted)
    assert [body["name"] for body in account.minted()][-1] == LOOKUP_NAME
    assert len(_secrets(runner)) == secrets


def test_a_workers_token_found_but_not_recorded_is_rolled_too(tmp_path: Path) -> None:
    """The Workers token follows the same rule as the DNS token."""
    account = CloudflareAccount()
    stopped = account.add_token(WORKERS_NAME)
    runner = make_runner()
    STAGE.run(make_context(tmp_path, account, runner=runner))
    assert [request.path for request in account.requests("PUT")] == [
        f"{TOKENS_PATH}/{stopped.id}/value"
    ]
    assert dict(_secrets(runner))[WORKERS_SECRET] == account.tokens[stopped.id].value
    assert len(account.named(WORKERS_NAME)) == 1


def test_a_run_stopped_by_gh_leaves_the_token_for_the_next_run_to_roll(tmp_path: Path) -> None:
    """`gh secret set` failing stops the run with its words; the next run rolls, sets and ends."""
    account = CloudflareAccount()
    failing = make_runner(secrets_succeed=False)
    context = make_context(tmp_path, account, runner=failing)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.run(context)
    assert "GitHub could not store the secret" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    assert context.record("cloudflare").get(f"{API_SECRET}_set") is not True
    assert_no_values(account, str(stop.value))
    (made,) = account.named(DNS_NAME)
    working = make_runner()
    again = make_context(
        tmp_path,
        account,
        runner=working,
        saved=SavedState(values=context.saved.values, stages=context.saved.stages),
    )
    STAGE.run(again)
    assert len(account.named(DNS_NAME)) == 1
    assert [request.path for request in account.requests("PUT")] == [
        f"{TOKENS_PATH}/{made.id}/value"
    ]
    assert dict(_secrets(working))[API_SECRET] == account.tokens[made.id].value
    assert again.record("cloudflare")[f"{API_SECRET}_set"] is True
    assert_run_leaks_nothing(account, again, working)


# The token guard (D179, 2).


def test_a_token_that_is_not_the_domains_own_is_never_changed_or_deleted(tmp_path: Path) -> None:
    """Terry's bare names and another domain's stay; the command makes its own beside them."""
    account = CloudflareAccount()
    bystanders = {token.id: token.value for token in map(account.add_token, FOREIGN_NAMES)}
    runner = make_runner()
    STAGE.run(make_context(tmp_path, account, runner=runner))
    touched = [
        request.path for request in account.fake.requests if request.method in {"PUT", "DELETE"}
    ]
    assert not any(token_id in path for path in touched for token_id in bystanders)
    assert all(
        token_id in account.tokens and account.tokens[token_id].value == value
        for token_id, value in bystanders.items()
    )
    assert len(account.named(DNS_NAME)) == 1
    assert len(account.named(WORKERS_NAME)) == 1
    assert "itinerarywatch-dns" in {token.name for token in account.tokens.values()}


def test_two_tokens_of_a_deploy_tokens_name_stop_the_run_before_anything_is_set(
    tmp_path: Path,
) -> None:
    """More than one of a name: exit 3, saying to delete the extras in the dashboard."""
    account = CloudflareAccount()
    account.add_token(DNS_NAME)
    account.add_token(DNS_NAME)
    runner = make_runner()
    with pytest.raises(CheckRefused) as stop:
        STAGE.run(make_context(tmp_path, account, runner=runner))
    assert DNS_NAME in str(stop.value)
    assert "Account API tokens" in str(stop.value)
    assert runner.calls_to("gh", "secret") == []
    assert account.requests("PUT") == []


# Cloudflare's refusals.


def test_a_refused_mint_is_exit_6_with_cloudflares_words_and_sets_nothing(tmp_path: Path) -> None:
    """D171: the words are Cloudflare's, and no secret is set from a token that was not made."""
    account = CloudflareAccount()
    account.fake.route("POST", TOKENS_PATH, lambda request: _refuse_unless_lookup(account, request))
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.run(context)
    assert "Token creation is not allowed for this token" in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    assert _secrets(runner) == []
    assert_no_values(account, str(stop.value), printed(context))


def _refuse_unless_lookup(account: CloudflareAccount, request: httpx.Request) -> httpx.Response:
    # The lookup token is made as it always is; any other token is refused, in Cloudflare's shape.
    if json.loads(request.content)["name"] == LOOKUP_NAME:
        return account.create_token(request)
    return cloudflare_refusal([(1001, "Token creation is not allowed for this token")], status=403)


# `plan` and `state`.


def test_plan_makes_no_request_and_calls_nothing(tmp_path: Path) -> None:
    """`plan` gives lines of what `run` would do, and calls no provider."""
    account = CloudflareAccount()
    runner = make_runner()
    lines = STAGE.plan(make_context(tmp_path, account, runner=runner))
    assert lines
    assert account.fake.requests == []
    assert runner.calls == []
    assert_lines_capitalized("\n".join(lines))


def test_state_after_a_run_is_done(tmp_path: Path) -> None:
    """The zone reads once, both deploy tokens exist, and the record marks the three secrets set."""
    account, runner, context = _first_run(tmp_path)
    report = STAGE.state(_again(context, runner, account, tmp_path))
    assert report.state == StageState.DONE
    assert report.name == "cloudflare"


def test_state_of_a_fresh_account_is_not_done_and_names_the_first_thing_missing(
    tmp_path: Path,
) -> None:
    """The zone is there, so the first that is not is the DNS token, which is named."""
    account = CloudflareAccount()
    report = STAGE.state(make_context(tmp_path, account))
    assert report.state == StageState.NOT_DONE
    assert DNS_NAME in report.detail
    assert report.detail[:1].isupper()


@pytest.mark.parametrize(
    ("gone", "named"),
    [(DNS_NAME, DNS_NAME), (WORKERS_NAME, WORKERS_NAME)],
    ids=["dns-token", "workers-token"],
)
def test_state_is_not_done_when_a_deploy_token_is_gone(
    tmp_path: Path, gone: str, named: str
) -> None:
    """A token deleted in the dashboard is not done, and the state says which."""
    account, _, context = _first_run(tmp_path)
    for token in account.named(gone):
        del account.tokens[token.id]
    report = STAGE.state(context)
    assert report.state == StageState.NOT_DONE
    assert named in report.detail


@pytest.mark.parametrize("secret", [API_SECRET, WORKERS_SECRET, ACCOUNT_SECRET])
def test_state_is_not_done_when_a_secret_is_not_recorded_set(tmp_path: Path, secret: str) -> None:
    """Each of the three secrets MUST be marked set, and the one missing is named."""
    _, _, context = _first_run(tmp_path)
    del context.record("cloudflare")[f"{secret}_set"]
    report = STAGE.state(context)
    assert report.state == StageState.NOT_DONE
    assert secret in report.detail


def test_state_is_not_done_when_the_zone_is_not_seen(tmp_path: Path) -> None:
    """The zone is the first thing: when it is not read once, it is the one named."""
    account, runner, context = _first_run(tmp_path)
    account.zones.clear()
    report = STAGE.state(_again(context, runner, account, tmp_path))
    assert report.state == StageState.NOT_DONE
    assert DOMAIN in report.detail


def test_state_changes_nothing_but_the_lookup_token(tmp_path: Path) -> None:
    """`state` reads: its one write is the lookup token, and it sets no secret."""
    account, runner, context = _first_run(tmp_path)
    before = len(account.fake.requests)
    secrets = len(_secrets(runner))
    STAGE.state(_again(context, runner, account, tmp_path))
    new = account.fake.requests[before:]
    assert [request.method for request in new if request.method == "PUT"] == []
    assert {as_dict(request.body)["name"] for request in new if request.method == "POST"} <= {
        LOOKUP_NAME
    }
    assert len(_secrets(runner)) == secrets


# Through the command, where the frame finds the stage by its module's name.


def test_the_command_runs_the_stage_and_saves_ids_not_values(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`setup cloudflare` ends in exit 0, with the stage finished and nothing secret saved."""
    hide_other_stages(monkeypatch, "cloudflare")
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    answer_github(rig.runner)
    assert invoke(rig, ["setup", "cloudflare", *REQUIRED_FLAGS]) == 0
    saved = rig.saved()
    assert saved is not None
    record = saved.stages["cloudflare"]
    assert record["zone_id"] == ZONE_ID
    assert record["finished"] is True
    assert_no_values(account, rig.output(), rig.saved_file().read_text(encoding="utf-8"))
    account.assert_who_asked()
    assert_lines_capitalized(rig.output())


def test_the_command_ends_in_exit_6_with_cloudflares_words(tmp_path: Path) -> None:
    """A Cloudflare refusal ends the run in exit 6 and prints what Cloudflare said."""
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    account.fake.refuse("GET", VERIFY_PATH, [(1000, "Invalid API Token")], status=500)
    assert invoke(rig, ["setup", "cloudflare", *REQUIRED_FLAGS]) == 6  # noqa: PLR2004
    assert "Invalid API Token" in rig.output()


def test_the_command_ends_in_exit_3_for_a_zone_it_does_not_see(tmp_path: Path) -> None:
    """A refused check ends the run in exit 3, and names what the owner does next."""
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    account.zones.clear()
    assert invoke(rig, ["setup", "cloudflare", *REQUIRED_FLAGS]) == 3  # noqa: PLR2004
    assert DOMAIN in rig.output()


def test_a_dry_run_calls_no_provider_and_mints_nothing(tmp_path: Path) -> None:
    """D176, D181: `--dry-run` runs no check and no run, so no lookup token is minted."""
    rig = make_rig(tmp_path, fake_stages=False)
    CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    assert invoke(rig, ["--dry-run", "setup", "cloudflare", *REQUIRED_FLAGS]) == 0
    assert rig.cloudflare.requests == []
    assert rig.runner.calls == []
    assert not (rig.home / ".itinerarywatch").exists()
    assert_lines_capitalized(rig.output())


def test_the_stage_and_the_dns_writer_share_one_session(tmp_path: Path) -> None:
    """D181: the stage's lookup token serves the writer; the setup token is made at its write."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account)
    STAGE.check(context)
    context.dns().ensure_record(f"api.{DOMAIN}", "CNAME", "target.example.net", step="clerk")
    assert len(account.minted(LOOKUP_NAME)) == 1
    assert len(account.minted(SETUP_NAME)) == 1
    account.assert_who_asked()


@pytest.mark.parametrize(
    ("name", "secret"), [(DNS_NAME, API_SECRET), (WORKERS_NAME, WORKERS_SECRET)]
)
def test_an_expired_deploy_token_is_not_found_and_a_new_one_is_minted_and_set(
    tmp_path: Path, name: str, secret: str
) -> None:
    """D205: `find_token` does not see an expired token; the stage mints a new one, ends done."""
    account, runner, context = _first_run(tmp_path)
    (old,) = account.named(name)
    old.status = "expired"
    assert STAGE.state(_again(context, runner, account, tmp_path)).state == StageState.NOT_DONE
    before = len(_secrets(runner))
    again = _again(context, runner, account, tmp_path)
    STAGE.run(again)
    assert len(account.minted(name)) == 2  # noqa: PLR2004
    (new,) = [token for token in account.named(name) if token.status == "active"]
    assert new.id != old.id
    assert _secrets(runner)[before:] == [(secret, new.value)]
    assert again.saved.stages["cloudflare"][f"{secret}_set"] is True
    assert STAGE.state(_again(again, runner, account, tmp_path)).state == StageState.DONE
