"""Tests of D223 (1): a token for another account than the recorded one is refused.

RFC 2119 keywords; the capitals are load-bearing. **Everything D223 (1) asks is in this one file**,
so that it is easy to find. An account-owned token sees
one account only (`GET /accounts`, https://developers.cloudflare.com/api/resources/accounts/methods/list/),
so a teardown given another account's token would find no zone and no token, forget its records and
leave everything behind. The rules checked:

- **A saved `cloudflare` record whose `account_id` is not the token's one account is refused with
  `CheckRefused`, exit 3**, in `setup`, in `status` and in the teardown's Cloudflare steps, before
  anything is minted or deleted, and **the message prints no id**.
- **Where no `account_id` is recorded**, as after a teardown has forgotten the stage, there is
  nothing to compare, and the run goes on.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_cloudflare import STAGE
from itinerarywatch_setup.teardown_dns_and_worker import STEP as DNS_AND_WORKER
from itinerarywatch_setup.teardown_tokens import STEP as TOKENS
from tests.setup_rig import (
    REQUIRED_FLAGS,
    TOKEN,
    hide_other_stages,
    invoke,
    make_rig,
    owner_values,
)
from tests.teardown_world import WORKER, whole_instance
from tests.test_setup_cloudflare_tokens import (
    ACCOUNT_ID,
    DNS_NAME,
    OTHER_ACCOUNT_ID,
    TOKENS_PATH,
    WORKERS_NAME,
    ZONE_ID,
    CloudflareAccount,
    answer_github,
    make_context,
    make_runner,
)

if TYPE_CHECKING:
    from pathlib import Path

    import httpx

    from itinerarywatch_setup.stages import TeardownStep
    from tests.setup_fakes import FakeRunner

DONE: dict[str, str | int | bool | None] = {"finished": True, "zone_id": ZONE_ID}


def _recorded(account_id: str | None) -> SavedState:
    # The saved file a setup of the stage leaves, with the account it recorded.
    record: dict[str, str | int | bool | None] = dict(DONE)
    if account_id is not None:
        record["account_id"] = account_id
    return SavedState(values=owner_values().to_json(), stages={"cloudflare": record})


def _assert_message_is_safe(error: CheckRefused) -> None:
    message = str(error)
    assert error.code == 3  # noqa: PLR2004
    assert message[:1].isupper()
    for identifier in (ACCOUNT_ID, OTHER_ACCOUNT_ID, ZONE_ID):
        assert identifier not in message


def _nothing_changed(account: CloudflareAccount, runner: FakeRunner | None = None) -> None:
    assert account.writes() == []
    assert account.minted() == []
    if runner is not None:
        assert runner.calls_to("gh", "secret") == []


# `setup`.


@pytest.mark.parametrize("action", ["check", "run"])
def test_setup_refuses_a_token_for_another_account_than_the_recorded_one(
    tmp_path: Path, action: str
) -> None:
    """Exit 3 before any token is made, deleted or set; no id is in the words."""
    account = CloudflareAccount()
    runner = make_runner()
    context = make_context(tmp_path, account, runner=runner, saved=_recorded(OTHER_ACCOUNT_ID))
    with pytest.raises(CheckRefused) as stop:
        getattr(STAGE, action)(context)
    _assert_message_is_safe(stop.value)
    _nothing_changed(account, runner)
    assert context.saved.stages["cloudflare"]["account_id"] == OTHER_ACCOUNT_ID


def test_the_dns_writer_refuses_it_too_before_it_mints_a_token(tmp_path: Path) -> None:
    """A stage that writes DNS with this token never gets as far as a lookup or setup token."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, saved=_recorded(OTHER_ACCOUNT_ID))
    with pytest.raises(CheckRefused) as stop:
        context.dns().ensure_record("api.example.com", "CNAME", "target.example.net", step="clerk")
    _assert_message_is_safe(stop.value)
    _nothing_changed(account)
    assert not [request for request in account.fake.requests if "/dns_records" in request.path]


def test_setup_of_the_stage_through_the_command_is_exit_3_and_changes_nothing(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`setup cloudflare`: exit 3, the words printed, no id printed, nothing made."""
    hide_other_stages(monkeypatch, "cloudflare")
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    answer_github(rig.runner)
    _recorded(OTHER_ACCOUNT_ID).save(rig.saved_file())
    assert invoke(rig, ["setup", "cloudflare", *REQUIRED_FLAGS]) == 3  # noqa: PLR2004
    for identifier in (ACCOUNT_ID, OTHER_ACCOUNT_ID, ZONE_ID):
        assert identifier not in rig.output()
    _nothing_changed(account, rig.runner)


# `status`.


def test_the_stages_state_refuses_it_and_reads_nothing_but_the_account(tmp_path: Path) -> None:
    """`state` raises `CheckRefused`, so that `status` reports it, and mints and records nothing."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, saved=_recorded(OTHER_ACCOUNT_ID))
    with pytest.raises(CheckRefused) as stop:
        STAGE.state(context)
    _assert_message_is_safe(stop.value)
    _nothing_changed(account)
    assert {request.path for request in account.fake.requests} <= {
        "/accounts",
        f"/accounts/{ACCOUNT_ID}/tokens/verify",
    }


def test_status_through_the_command_reports_the_stage_unknown_with_the_words(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`status` says the stage's state is unknown, why, and prints no id; nothing is changed."""
    hide_other_stages(monkeypatch, "cloudflare")
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    _recorded(OTHER_ACCOUNT_ID).save(rig.saved_file())
    invoke(rig, ["--output", "json", "status", *REQUIRED_FLAGS])
    stages = rig.result()["stages"]
    assert isinstance(stages, list)
    (reported,) = [each for each in stages if each["name"] == "cloudflare"]
    assert reported["state"] == "unknown"
    assert "another Cloudflare account" in reported["detail"]
    for identifier in (ACCOUNT_ID, OTHER_ACCOUNT_ID):
        assert identifier not in json.dumps(rig.result())
    _nothing_changed(account)


# The teardown's Cloudflare steps.


@pytest.mark.parametrize("step", [DNS_AND_WORKER, TOKENS], ids=["dns-and-worker", "tokens"])
def test_the_teardown_refuses_it_before_it_deletes_anything(
    tmp_path: Path, step: TeardownStep
) -> None:
    """Another account's token finds no zone and no token: it deletes none, and forgets none."""
    instance = whole_instance()
    instance.saved.stages["cloudflare"]["account_id"] = OTHER_ACCOUNT_ID
    context = instance.context(tmp_path)
    with pytest.raises(CheckRefused) as stop:
        step.run(context)
    _assert_message_is_safe(stop.value)
    cloudflare = instance.cloudflare
    _nothing_changed(cloudflare)
    assert cloudflare.requests("DELETE") == []
    assert WORKER in cloudflare.scripts
    assert {token.name for token in cloudflare.tokens.values()} >= {DNS_NAME, WORKERS_NAME}
    assert cloudflare.records[ZONE_ID]
    assert set(context.saved.stages) == {"cloudflare", "aws", "github", "clerk", "ses", "deploy"}


# No account recorded: nothing to compare, and the run goes on.


def test_with_no_account_recorded_setup_goes_on_and_records_the_tokens_account(
    tmp_path: Path,
) -> None:
    """A record with no `account_id`: the run goes on, and records the one the token gives."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner(), saved=_recorded(None))
    STAGE.run(context)
    assert context.saved.stages["cloudflare"]["account_id"] == ACCOUNT_ID
    assert account.named(DNS_NAME)


def test_the_account_is_saved_before_the_first_deploy_token_is_made(tmp_path: Path) -> None:
    """A run killed right after a mint still leaves the account that holds the token (D223, 1)."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner())
    saved_at_mint: list[object] = []

    def create(request: httpx.Request) -> httpx.Response:
        if json.loads(request.content)["name"] == DNS_NAME:
            document = json.loads(context.saved_path.read_text(encoding="utf-8"))
            saved_at_mint.append(document["stages"]["cloudflare"]["account_id"])
        return account.create_token(request)

    account.fake.route("POST", TOKENS_PATH, create)
    STAGE.run(context)
    assert saved_at_mint == [ACCOUNT_ID]


def test_with_no_cloudflare_record_at_all_setup_goes_on(tmp_path: Path) -> None:
    """A fresh instance, or one a teardown has forgotten: no record, nothing to compare."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner())
    assert "cloudflare" not in context.saved.stages
    STAGE.check(context)
    assert account.minted()


def test_with_the_recorded_account_the_token_gives_setup_goes_on(tmp_path: Path) -> None:
    """The same account: nothing is refused."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account, runner=make_runner(), saved=_recorded(ACCOUNT_ID))
    STAGE.run(context)
    assert account.named(WORKERS_NAME)


@pytest.mark.parametrize("step", [DNS_AND_WORKER, TOKENS], ids=["dns-and-worker", "tokens"])
def test_the_teardown_with_no_account_recorded_goes_on(tmp_path: Path, step: TeardownStep) -> None:
    """After a teardown has forgotten the stage, or one recorded none, the step runs."""
    instance = whole_instance()
    instance.saved.stages["cloudflare"].pop("account_id")
    step.run(instance.context(tmp_path))
    if step is TOKENS:
        assert instance.cloudflare.tokens == {}
    else:
        assert WORKER not in instance.cloudflare.scripts
