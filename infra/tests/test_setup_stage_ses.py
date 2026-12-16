"""Tests of the `ses` stage, with a stubbed STS and SES (E0.10-T03-S01).

RFC 2119 keywords; the capitals are load-bearing. No test reaches AWS: STS and SES are botocore's
`Stubber`, whose answers are written from AWS's API reference, cited beside each. Every value is
`example.com`'s or plainly false: `111122223333` is AWS's documentation example account.
"""

import io
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnOwner
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import Aws, Cdk, Clerk, Gh, Providers
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_ses import (
    ADDRESS_IDENTITIES,
    ADDRESS_IDENTITY,
    ADDRESS_IDENTITY_CREATED,
    STAGE,
    STEP_LINK,
    recorded_identities,
)
from itinerarywatch_setup.stages import Context, StageState, load_stage
from tests.setup_fakes import FakeAws, with_tools
from tests.setup_rig import (
    REQUIRED_FLAGS,
    assert_lines_capitalized,
    hide_other_stages,
    invoke,
    make_rig,
    owner_values,
)

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.providers import Cloudflare

ACCOUNT_ID = "111122223333"
OTHER_ACCOUNT_ID = "444455556666"
ADDRESS = "admin@example.com"
EARLIER = "earlier@example.com"
TAGS = [{"Key": "project", "Value": "itinerarywatch"}]


def _no_cloudflare() -> Cloudflare:
    message = "The ses stage MUST NOT call Cloudflare."
    raise AssertionError(message)


def build(
    tmp_path: Path, *, account_id: str | None = ACCOUNT_ID
) -> tuple[Context, FakeAws, io.StringIO]:
    """Return a context over a stubbed AWS, with `account_id` recorded by the `aws` stage."""
    fake_aws = FakeAws()
    stream = io.StringIO()
    runner = with_tools()
    context = Context(
        values=owner_values(),
        saved=SavedState(values={}, account_id=account_id),
        saved_path=tmp_path / ".itinerarywatch" / "example.com.json",
        providers=Providers(
            aws=Aws(None, "eu-west-1", fake_aws.session_factory),
            gh=Gh(runner),
            clerk=Clerk(runner),
            cdk=Cdk(runner),
            cloudflare=_no_cloudflare,
        ),
        dry_run=False,
        out=Reporter(stream),
    )
    return context, fake_aws, stream


def signed_in(fake_aws: FakeAws, account: str = ACCOUNT_ID) -> None:
    """Queue STS's `GetCallerIdentity`: `UserId`, `Account` and `Arn`.

    https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html
    """
    fake_aws.stubber("sts").add_response(
        "get_caller_identity",
        {
            "UserId": "AIDAEXAMPLEEXAMPLE",
            "Account": account,
            "Arn": f"arn:aws:iam::{account}:user/example",
        },
        {},
    )


def identity_missing(fake_aws: FakeAws, identity: str = ADDRESS) -> None:
    """Queue SES's `NotFoundException`, its answer for an identity that is not there (404).

    https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html
    """
    fake_aws.stubber("sesv2").add_client_error(
        "get_email_identity",
        service_error_code="NotFoundException",
        service_message=f"Email identity <{identity}> does not exist.",
        http_status_code=404,
        expected_params={"EmailIdentity": identity},
    )


def identity_is(fake_aws: FakeAws, *, verified: bool, identity: str = ADDRESS) -> None:
    """Queue SES's `GetEmailIdentity` for an address: its type, its verification and status.

    https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html
    """
    fake_aws.stubber("sesv2").add_response(
        "get_email_identity",
        {
            "IdentityType": "EMAIL_ADDRESS",
            "VerifiedForSendingStatus": verified,
            "VerificationStatus": "SUCCESS" if verified else "PENDING",
        },
        {"EmailIdentity": identity},
    )


def created(fake_aws: FakeAws, identity: str = ADDRESS) -> None:
    """Queue SES's `CreateEmailIdentity` for an address: its type, not yet verified.

    https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_CreateEmailIdentity.html
    """
    fake_aws.stubber("sesv2").add_response(
        "create_email_identity",
        {"IdentityType": "EMAIL_ADDRESS", "VerifiedForSendingStatus": False},
        {"EmailIdentity": identity, "Tags": TAGS},
    )


def test_the_stage_is_found_by_the_runner_under_its_name() -> None:
    """`lookup.py`'s convention: `stage_ses.STAGE`, named `ses`, takes the placeholder's place."""
    assert load_stage("ses", "Summary.", "E0.10-T03-S01") is STAGE


def test_a_first_run_makes_the_identity_records_it_and_waits_on_the_owner(
    tmp_path: Path,
) -> None:
    """The identity is made and tagged, the record holds both keys (D190, 3), and exit 5 follows."""
    context, fake_aws, stream = build(tmp_path)
    signed_in(fake_aws)
    identity_missing(fake_aws)
    created(fake_aws)
    with pytest.raises(WaitingOnOwner) as raised:
        STAGE.run(context)
    assert raised.value.code is ExitCode.WAITING_ON_OWNER
    assert raised.value.step == STEP_LINK
    message = str(raised.value)
    assert "click the link" in message
    assert "run the command again" in message
    assert ADDRESS not in message + stream.getvalue(), "No message names the address (D92)"
    record = context.record("ses")
    assert record[ADDRESS_IDENTITY_CREATED] is True
    assert record[ADDRESS_IDENTITIES] == ADDRESS
    assert ADDRESS_IDENTITY not in record
    saved = SavedState.load(context.saved_path)
    assert saved is not None
    assert saved.stages["ses"] == {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: ADDRESS}
    fake_aws.assert_no_pending()
    assert_lines_capitalized(stream.getvalue() + message)


def test_a_run_again_before_the_click_makes_nothing_and_keeps_the_record(tmp_path: Path) -> None:
    """Idempotent (D167): the identity is not made again, and the flag the first run set stays."""
    context, fake_aws, _ = build(tmp_path)
    context.record("ses").update({ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: ADDRESS})
    signed_in(fake_aws)
    identity_is(fake_aws, verified=False)
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    assert context.record("ses") == {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: ADDRESS}
    fake_aws.assert_no_pending()


def test_a_run_after_the_click_finishes(tmp_path: Path) -> None:
    """A verified address ends the stage, with nothing made."""
    context, fake_aws, stream = build(tmp_path)
    signed_in(fake_aws)
    identity_is(fake_aws, verified=True)
    STAGE.run(context)
    assert "verified" in stream.getvalue()
    fake_aws.assert_no_pending()


def test_an_identity_the_command_did_not_make_is_not_recorded_as_its_own(tmp_path: Path) -> None:
    """D190, 3: neither key is written for an identity that was there, so teardown leaves it."""
    context, fake_aws, _ = build(tmp_path)
    signed_in(fake_aws)
    identity_is(fake_aws, verified=True)
    STAGE.run(context)
    assert ADDRESS_IDENTITY_CREATED not in context.record("ses")
    assert ADDRESS_IDENTITIES not in context.record("ses")


def test_an_identity_made_between_the_read_and_the_create_is_not_counted_as_its_own(
    tmp_path: Path,
) -> None:
    """`AlreadyExistsException` (the create's page) is read again, and neither key is written."""
    context, fake_aws, _ = build(tmp_path)
    signed_in(fake_aws)
    identity_missing(fake_aws)
    fake_aws.stubber("sesv2").add_client_error(
        "create_email_identity",
        service_error_code="AlreadyExistsException",
        service_message="Email identity already exists.",
        http_status_code=400,
    )
    identity_is(fake_aws, verified=False)
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    assert context.record("ses") == {}
    fake_aws.assert_no_pending()


def test_no_account_recorded_stops_before_any_aws_call(tmp_path: Path) -> None:
    """D168: with no account recorded by `aws`, nothing is read or written; a stub would fail."""
    context, fake_aws, _ = build(tmp_path, account_id=None)
    with pytest.raises(CheckRefused, match="setup aws"):
        STAGE.run(context)
    assert fake_aws.stubbers == {}


def test_another_account_is_refused_before_any_ses_call(tmp_path: Path) -> None:
    """D168: the `aws` stage's guard refuses the profile's other account, and SES is not called."""
    context, fake_aws, _ = build(tmp_path)
    signed_in(fake_aws, OTHER_ACCOUNT_ID)
    with pytest.raises(CheckRefused, match=ACCOUNT_ID):
        STAGE.run(context)
    assert ("sesv2", "eu-west-1") not in fake_aws.stubbers
    fake_aws.assert_no_pending()


def test_a_refusal_by_ses_stops_with_its_words_and_the_step(tmp_path: Path) -> None:
    """D171: SES's own words, with exit 6; nothing is recorded."""
    context, fake_aws, _ = build(tmp_path)
    signed_in(fake_aws)
    identity_missing(fake_aws)
    fake_aws.stubber("sesv2").add_client_error(
        "create_email_identity",
        service_error_code="LimitExceededException",
        service_message="Maximum identities exceeded.",
        http_status_code=400,
    )
    with pytest.raises(ProviderRefused) as raised:
        STAGE.run(context)
    assert raised.value.code is ExitCode.PROVIDER_REFUSED
    assert "Maximum identities exceeded." in str(raised.value)
    assert context.record("ses") == {}


def test_the_state_reads_the_identity(tmp_path: Path) -> None:
    """Not run, not verified and verified, read without a write."""
    context, fake_aws, _ = build(tmp_path, account_id=None)
    assert STAGE.state(context).state is StageState.NOT_DONE
    context, fake_aws, _ = build(tmp_path)
    signed_in(fake_aws)
    identity_missing(fake_aws)
    assert "not an SES identity" in STAGE.state(context).detail
    signed_in(fake_aws)
    identity_is(fake_aws, verified=False)
    assert STAGE.state(context).state is StageState.NOT_DONE
    signed_in(fake_aws)
    identity_is(fake_aws, verified=True)
    assert STAGE.state(context).state is StageState.DONE
    signed_in(fake_aws, OTHER_ACCOUNT_ID)
    assert STAGE.state(context).state is StageState.NOT_DONE
    fake_aws.assert_no_pending()


def test_the_plan_calls_nothing_and_every_line_starts_with_a_capital(tmp_path: Path) -> None:
    """D176: the plan is words alone."""
    context, fake_aws, _ = build(tmp_path)
    lines = STAGE.plan(context)
    assert fake_aws.stubbers == {}
    assert_lines_capitalized("\n".join([*lines, STAGE.summary, STAGE.description]))


def test_the_command_lower_cases_the_address_and_ends_in_exit_5(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`setup ses` through the command: the mixed-case flag is made an identity in lower case."""
    hide_other_stages(monkeypatch, "ses")
    rig = make_rig(tmp_path, fake_stages=False)
    fake_aws = FakeAws()
    rig.world.aws_session_factory = fake_aws.session_factory
    SavedState(values={}, account_id=ACCOUNT_ID).save(rig.saved_file())
    signed_in(fake_aws)
    identity_missing(fake_aws)
    created(fake_aws)
    code = invoke(rig, ["--output", "json", "setup", "ses", *REQUIRED_FLAGS])
    assert code == ExitCode.WAITING_ON_OWNER
    result = rig.result()
    assert result["exit_code"] == ExitCode.WAITING_ON_OWNER
    assert result["step"] == STEP_LINK
    output = rig.output()
    assert ADDRESS not in output.lower(), "No output names the address (D92)"
    saved = rig.saved()
    assert saved is not None
    assert saved.stages["ses"][ADDRESS_IDENTITIES] == ADDRESS
    assert "finished" not in saved.stages["ses"]
    fake_aws.assert_no_pending()
    lines = result["lines"]
    assert isinstance(lines, list)
    assert_lines_capitalized("\n".join([*map(str, lines), str(result["message"])]))


# ---- A changed admin_email (E0.11-T01-S02) ----------------------------------------------------


def _changed(tmp_path: Path, record: dict[str, str | int | bool | None]) -> tuple[Context, FakeAws]:
    # A run for `ADDRESS` after a record that holds `EARLIER`, with nothing of `ADDRESS` in SES.
    context, fake_aws, _ = build(tmp_path)
    context.record("ses").update(record)
    signed_in(fake_aws)
    identity_missing(fake_aws)
    created(fake_aws)
    return context, fake_aws


def test_a_changed_address_is_made_an_identity_and_the_earlier_one_stays_recorded(
    tmp_path: Path,
) -> None:
    """The earlier identity is still the command's: the teardown deletes both, in order made."""
    context, fake_aws = _changed(
        tmp_path, {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: EARLIER}
    )
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    assert context.record("ses")[ADDRESS_IDENTITIES] == f"{EARLIER} {ADDRESS}"
    saved = SavedState.load(context.saved_path)
    assert saved is not None
    assert saved.stages["ses"][ADDRESS_IDENTITIES] == f"{EARLIER} {ADDRESS}"
    fake_aws.assert_no_pending()


def test_an_old_record_keeps_its_address_when_the_address_changes(tmp_path: Path) -> None:
    """A record from before E0.11-T01-S02, with `address_identity`, is carried into the list."""
    context, fake_aws = _changed(
        tmp_path, {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITY: EARLIER}
    )
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    record = context.record("ses")
    assert record[ADDRESS_IDENTITIES] == f"{EARLIER} {ADDRESS}"
    assert ADDRESS_IDENTITY not in record
    fake_aws.assert_no_pending()


def test_an_old_record_run_again_for_the_same_address_is_left_as_it_is(tmp_path: Path) -> None:
    """Nothing is made, so nothing is rewritten: the old record still stands and still works."""
    context, fake_aws, _ = build(tmp_path)
    old: dict[str, str | int | bool | None] = {
        ADDRESS_IDENTITY_CREATED: True,
        ADDRESS_IDENTITY: ADDRESS,
    }
    context.record("ses").update(old)
    signed_in(fake_aws)
    identity_is(fake_aws, verified=True)
    STAGE.run(context)
    assert context.record("ses") == old
    fake_aws.assert_no_pending()


def test_an_identity_that_was_there_is_not_added_to_the_list(tmp_path: Path) -> None:
    """The command did not make the new address: only the earlier one stays recorded."""
    context, fake_aws, _ = build(tmp_path)
    context.record("ses").update({ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: EARLIER})
    signed_in(fake_aws)
    identity_is(fake_aws, verified=True)
    STAGE.run(context)
    assert context.record("ses")[ADDRESS_IDENTITIES] == EARLIER


def test_an_address_changed_twice_keeps_every_one_in_the_order_made(tmp_path: Path) -> None:
    """Two earlier addresses, both the command's, are both still recorded beside the third."""
    first = "first@example.com"
    context, _fake_aws = _changed(
        tmp_path, {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: f"{first} {EARLIER}"}
    )
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    assert context.record("ses")[ADDRESS_IDENTITIES] == f"{first} {EARLIER} {ADDRESS}"


def test_the_same_address_made_again_is_listed_once(tmp_path: Path) -> None:
    """No duplicate: an address deleted by hand and made again by the command stays one entry."""
    context, _fake_aws = _changed(
        tmp_path, {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITIES: f"{ADDRESS} {EARLIER}"}
    )
    with pytest.raises(WaitingOnOwner):
        STAGE.run(context)
    assert context.record("ses")[ADDRESS_IDENTITIES] == f"{ADDRESS} {EARLIER}"


def test_recorded_identities_reads_every_shape_a_record_has_had() -> None:
    """The list, the old single address, the old flag alone, and a record that made none."""
    assert recorded_identities({ADDRESS_IDENTITIES: f"{EARLIER} {ADDRESS}"}, "x@example.com") == [
        EARLIER,
        ADDRESS,
    ]
    old = {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITY: "First@Example.com"}
    assert recorded_identities(old, ADDRESS) == ["first@example.com"]
    assert recorded_identities({ADDRESS_IDENTITY_CREATED: True}, "Admin@Example.com") == [ADDRESS]
    assert recorded_identities({ADDRESS_IDENTITY_CREATED: True}, None) == []
    # An old address with no flag is not the command's (D190, 3); neither is an empty record.
    assert recorded_identities({ADDRESS_IDENTITY: ADDRESS}, ADDRESS) == []
    assert recorded_identities({}, ADDRESS) == []
    both = {ADDRESS_IDENTITY_CREATED: True, ADDRESS_IDENTITY: EARLIER, ADDRESS_IDENTITIES: EARLIER}
    assert recorded_identities(both, ADDRESS) == [EARLIER]
