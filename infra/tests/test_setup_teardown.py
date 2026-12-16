"""The teardown's steps, one at a time (E0.10-T03-S02; D168, D176, D179, D186, D190).

RFC 2119 keywords; the capitals are load-bearing. Every provider is `tests/teardown_world.py`'s,
in memory, its answers written from the documentation cited there: AWS's account holds state and
checks each call's parameters against botocore's model; Cloudflare's checks which token asks;
GitHub and Clerk answer through a `FakeRunner`. The rules checked:

- **Every step runs the account guard first** and deletes nothing in another account, or when
  the saved file records none (D168).
- **Every delete is idempotent**: a thing already gone is success.
- **The steps delete only what the command made**: DNS records with its mark, this instance's
  Worker, this domain's tokens, the recorded certificate, address and Clerk application.
- **The data table goes only when empty or with `--delete-data`**; otherwise it is left exactly
  as it is, and the refusal is deferred (D190).
- **Each step removes the record of the stage it undoes** (D176), and the account id is kept.
"""

import json
from typing import TYPE_CHECKING

import httpx
import pytest

from itinerarywatch_setup import stages
from itinerarywatch_setup.cloudflare_tokens import own_token_names
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnWorld
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_cloudflare import STAGE as CLOUDFLARE_STAGE
from itinerarywatch_setup.stages import (
    NotBuiltTeardownStep,
    StageState,
    default_teardown_steps,
)
from itinerarywatch_setup.teardown_actions import STEP as ACTIONS
from itinerarywatch_setup.teardown_app_stack import APP_STACK_LIMIT
from itinerarywatch_setup.teardown_app_stack import STEP as APP_STACK_STEP
from itinerarywatch_setup.teardown_bootstrap import STEP as BOOTSTRAP
from itinerarywatch_setup.teardown_certificate_and_address import STEP as CERTIFICATE
from itinerarywatch_setup.teardown_check import STEP as CHECK
from itinerarywatch_setup.teardown_clerk_application import STEP as CLERK_APPLICATION
from itinerarywatch_setup.teardown_data_table import STEP as DATA_TABLE
from itinerarywatch_setup.teardown_deploy_role_stack import STEP as DEPLOY_ROLE
from itinerarywatch_setup.teardown_dns_and_worker import STEP as DNS_AND_WORKER
from itinerarywatch_setup.teardown_policies import STEP as POLICIES
from itinerarywatch_setup.teardown_tokens import STEP as TOKENS
from itinerarywatch_setup.teardown_tokens import names_in_order
from tests.setup_rig import assert_lines_capitalized
from tests.teardown_world import (
    ACCOUNT,
    ADDRESS,
    APP_ID,
    APP_NAME,
    APP_STACK,
    BUCKET,
    CERTIFICATE_ARN,
    CLERK,
    DEPLOY_ROLE_STACK,
    FORK,
    OTHER_ACCOUNT,
    OTHER_APP_ID,
    OTHER_LOG_GROUPS,
    OWN_LOG_GROUPS,
    TOOLKIT_STACK,
    WORKER,
    AwsRefusal,
    FakeAwsAccount,
    FakeStack,
    FakeTable,
    Instance,
    serve,
    whole_instance,
)
from tests.teardown_world import (
    POLICIES as POLICY_NAMES,
)
from tests.test_setup_cloudflare_tokens import (
    ACCOUNT_ID,
    DOMAIN,
    FOREIGN_NAMES,
    LOOKUP_NAME,
    SETUP_NAME,
    TOKENS_PATH,
    WORKERS_NAME,
    ZONE_ID,
    answer_github,
    assert_no_values,
    printed,
)

if TYPE_CHECKING:
    from collections.abc import Mapping
    from pathlib import Path

    from itinerarywatch_setup.stages import Context, TeardownStep

ORDER = (
    "check",
    "actions",
    "app-stack",
    "data-table",
    "certificate-and-address",
    "deploy-role-stack",
    "bootstrap",
    "policies",
    "dns-and-worker",
    "tokens",
    "clerk-application",
)
ALL_STEPS: tuple[TeardownStep, ...] = (
    CHECK,
    ACTIONS,
    APP_STACK_STEP,
    DATA_TABLE,
    CERTIFICATE,
    DEPLOY_ROLE,
    BOOTSTRAP,
    POLICIES,
    DNS_AND_WORKER,
    TOKENS,
    CLERK_APPLICATION,
)


def gone_instance() -> Instance:
    """Return a world where the whole instance is already gone, its saved file still whole."""
    instance = whole_instance()
    instance.aws = FakeAwsAccount()
    instance.cloudflare.scripts.clear()
    instance.cloudflare.domains.clear()
    instance.cloudflare.records[ZONE_ID].clear()
    for token in list(instance.cloudflare.tokens.values()):
        del instance.cloudflare.tokens[token.id]
    instance.fork.enabled = False
    instance.clerk.applications.clear()
    return instance


def clerk_deletes(instance: Instance) -> list[tuple[str, ...]]:
    """Return each `clerk api` call's arguments."""
    return [call.args for call in instance.runner.calls_to(*CLERK, "api")]


def gh_writes(instance: Instance) -> list[tuple[str, ...]]:
    """Return each `gh api` call that is not a `GET`."""
    return [call.args for call in instance.runner.calls_to("gh", "api") if call.args[3] != "GET"]


def nothing_changed(instance: Instance) -> None:
    """Fail when any provider was asked to change anything but the read-only lookup token.

    Minting the lookup token, after deleting this domain's earlier ones, is the one change a read
    of Cloudflare makes (D181).
    """
    assert instance.aws.writes() == []
    assert gh_writes(instance) == []
    assert clerk_deletes(instance) == []
    changes = [r for r in instance.cloudflare.fake.requests if r.method != "GET"]
    assert all(r.path.startswith(TOKENS_PATH) for r in changes)
    assert all(body["name"] == LOOKUP_NAME for body in instance.cloudflare.minted())


# The steps' face.


def test_every_step_is_built_named_and_in_section_9s_order() -> None:
    """The eleven steps, each a module: `check`, then v0.9's section 9 order (D223, 4)."""
    steps = default_teardown_steps()
    assert [step.name for step in steps] == list(ORDER)
    assert not any(isinstance(step, NotBuiltTeardownStep) for step in steps)
    assert [step.name for step in ALL_STEPS] == list(ORDER)


def test_the_shared_module_is_not_taken_for_a_step() -> None:
    """`undo.py` is no `teardown_<name>` module, and no placeholder names it."""
    assert all("undo" not in name for name, _ in stages._TEARDOWN_PLACEHOLDERS)  # noqa: SLF001


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_plan_calls_nothing_and_starts_each_line_with_a_capital(
    tmp_path: Path, step: TeardownStep
) -> None:
    """A plan calls no provider (D176), and every line a person reads starts with a capital."""
    instance = whole_instance()
    lines = step.plan(instance.context(tmp_path))
    assert lines
    assert_lines_capitalized("\n".join(lines))
    assert instance.aws.calls == []
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []


# The account guard (D168).


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_step_refuses_another_account_before_it_changes_anything(
    tmp_path: Path, step: TeardownStep
) -> None:
    """Signed in to another account than the recorded one, a step deletes nothing anywhere."""
    instance = whole_instance()
    instance.aws.account = OTHER_ACCOUNT
    context = instance.context(tmp_path)
    with pytest.raises(CheckRefused, match=f"the account {OTHER_ACCOUNT}, but .* {ACCOUNT}"):
        step.run(context)
    assert instance.aws.operations() == ["GetCallerIdentity"]
    nothing_changed(instance)
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []
    assert set(context.saved.stages) == {"cloudflare", "aws", "github", "clerk", "ses", "deploy"}


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_step_refuses_a_saved_file_that_records_no_account(
    tmp_path: Path, step: TeardownStep
) -> None:
    """With no recorded account the teardown cannot tell whose resources it deletes (D168)."""
    instance = whole_instance(account_id=None)
    with pytest.raises(CheckRefused, match="records no AWS account") as stop:
        step.run(instance.context(tmp_path))
    assert f"recorded by `uv run itinerarywatch setup aws --domain {DOMAIN}`" in str(stop.value)
    assert instance.aws.calls == []
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_state_reads_nothing_of_another_account(tmp_path: Path, step: TeardownStep) -> None:
    """`state` is unknown, and reads nothing else, when the guard refuses."""
    instance = whole_instance()
    instance.aws.account = OTHER_ACCOUNT
    found = step.state(instance.context(tmp_path))
    assert found.state == StageState.UNKNOWN
    assert instance.aws.operations() == ["GetCallerIdentity"]
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []


# Idempotent: what is gone is success.


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_step_succeeds_when_what_it_deletes_is_already_gone(
    tmp_path: Path, step: TeardownStep
) -> None:
    """Run against an instance already gone, each step changes nothing and succeeds."""
    instance = gone_instance()
    context = instance.context(tmp_path)
    step.run(context)
    # A delete MAY be tried and answered "not found"; nothing is there to change.
    gone = instance.aws
    assert (gone.stacks, gone.table, gone.certificates, gone.identities) == ({}, None, set(), set())
    assert (gone.buckets, gone.policies) == ({}, {})
    assert gh_writes(instance) == []
    assert clerk_deletes(instance) == []
    deletes = [r for r in instance.cloudflare.fake.requests if r.method == "DELETE"]
    # The only deletes are of the command's own short-lived tokens, before it mints them anew.
    assert all(r.path.startswith(f"{TOKENS_PATH}/") for r in deletes)
    assert context.deferred == []
    assert_lines_capitalized(printed(context))


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_step_is_done_when_run_twice(tmp_path: Path, step: TeardownStep) -> None:
    """A step run twice ends as it did once, and its state then says done."""
    instance = whole_instance()
    context = instance.context(tmp_path, delete_data=True)
    step.run(context)
    step.run(context)
    assert step.state(context).state == StageState.DONE


@pytest.mark.parametrize("step", ALL_STEPS, ids=ORDER)
def test_every_state_says_not_done_on_a_whole_instance(tmp_path: Path, step: TeardownStep) -> None:
    """Before the teardown each step's state names what is still there, and changes nothing."""
    instance = whole_instance()
    found = step.state(instance.context(tmp_path))
    if step.name == "check":
        # It deletes nothing, so nothing is left for it to name: it is done while the guard passes.
        assert found.state == StageState.DONE, found
        nothing_changed(instance)
        return
    assert found.state == StageState.NOT_DONE, found
    if step.name == "dns-and-worker":
        assert WORKER in found.detail
    assert found.detail[:1].isupper()
    nothing_changed(instance)


# Actions.


def test_actions_are_switched_off_on_the_fork_and_the_github_record_removed(
    tmp_path: Path,
) -> None:
    """`PUT repos/<fork>/actions/permissions` with `enabled` false, naming the fork.

    Never `gh`'s default repository.
    """
    instance = whole_instance()
    context = instance.context(tmp_path)
    ACTIONS.run(context)
    assert instance.fork.enabled is False
    writes = instance.runner.calls_to("gh", "api", "--method", "PUT")
    assert [call.args[4] for call in writes] == [f"repos/{FORK}/actions/permissions"]
    assert writes[0].stdin == '{"enabled": false}'
    assert "github" not in context.saved.stages
    assert context.saved.account_id == ACCOUNT


# The application stack.


def test_the_app_stack_is_deleted_and_waited_on_with_no_fallback(tmp_path: Path) -> None:
    """Card #101 is applied: a delete and a wait, no retained resource (D162)."""
    instance = whole_instance()
    instance.aws.stacks[APP_STACK].reads_to_delete = 3
    APP_STACK_STEP.run(instance.context(tmp_path))
    assert APP_STACK not in instance.aws.stacks
    deletes = [p for s, op, p in instance.aws.calls if op == "DeleteStack"]
    assert deletes == [{"StackName": APP_STACK}]
    assert instance.clock.sleeps == [15.0, 15.0]


def test_an_app_stack_whose_delete_fails_stops_with_cloudformations_words(tmp_path: Path) -> None:
    """`DELETE_FAILED` is exit 6, with the stack's reason (D171); nothing is retained."""
    instance = whole_instance()
    reason = "The following resource(s) failed to delete: [CheckerQueueTrigger]."
    instance.aws.stacks[APP_STACK].fails_with = reason
    with pytest.raises(ProviderRefused, match=r"DELETE_FAILED: The following resource\(s\)"):
        APP_STACK_STEP.run(instance.context(tmp_path))


def test_an_app_stack_still_deploying_is_not_touched(tmp_path: Path) -> None:
    """A stack in another change, such as a deploy, is waited on with exit 4, not deleted."""
    instance = whole_instance()
    instance.aws.stacks[APP_STACK] = FakeStack(status="UPDATE_IN_PROGRESS")
    with pytest.raises(WaitingOnWorld, match="UPDATE_IN_PROGRESS") as raised:
        APP_STACK_STEP.run(instance.context(tmp_path))
    assert raised.value.step == "teardown-app-stack"
    assert "DeleteStack" not in instance.aws.operations()


def test_an_app_stack_delete_past_its_limit_is_exit_4_and_a_run_again_waits_on(
    tmp_path: Path,
) -> None:
    """Past the limit the step stops, exit 4; run again, it waits on without a second delete."""
    instance = whole_instance()
    instance.aws.stacks[APP_STACK].reads_to_delete = 1000
    with pytest.raises(WaitingOnWorld, match="still being deleted") as raised:
        APP_STACK_STEP.run(instance.context(tmp_path))
    assert raised.value.step == "teardown-app-stack"
    assert sum(instance.clock.sleeps) >= APP_STACK_LIMIT
    instance.aws.stacks[APP_STACK].reads_to_delete = 2
    APP_STACK_STEP.run(instance.context(tmp_path))
    assert APP_STACK not in instance.aws.stacks
    assert instance.aws.operations().count("DeleteStack") == 1


# The data table (D190).


def test_an_empty_table_is_deleted_without_the_flag(tmp_path: Path) -> None:
    """Empty: its deletion protection off, then the delete, then the wait until it is gone."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    DATA_TABLE.run(context)
    assert instance.aws.table is None
    writes = [w for w in instance.aws.writes() if w.startswith("dynamodb.")]
    assert writes == ["dynamodb.UpdateTable", "dynamodb.DeleteTable"]
    assert context.deferred == []


def test_a_table_holding_items_is_left_exactly_as_it_is_without_the_flag(tmp_path: Path) -> None:
    """No UpdateTable, no DeleteTable: protection on, items kept; the refusal is deferred."""
    instance = whole_instance()
    assert instance.aws.table is not None
    instance.aws.table.items = 3
    context = instance.context(tmp_path)
    DATA_TABLE.run(context)
    assert instance.aws.table == FakeTable(items=3)
    assert [w for w in instance.aws.writes() if w.startswith("dynamodb.")] == []
    assert len(context.deferred) == 1
    refusal = context.deferred[0]
    assert isinstance(refusal, CheckRefused)
    assert "itinerarywatch-data" in str(refusal)
    assert "--delete-data" in str(refusal)


def test_a_table_holding_items_is_deleted_with_the_flag(tmp_path: Path) -> None:
    """`--delete-data` is the one way the history goes; its items are not even read."""
    instance = whole_instance()
    assert instance.aws.table is not None
    instance.aws.table.items = 3
    context = instance.context(tmp_path, delete_data=True)
    DATA_TABLE.run(context)
    assert instance.aws.table is None
    assert "Scan" not in instance.aws.operations()
    assert context.deferred == []


def test_an_empty_first_scan_page_is_read_on(tmp_path: Path) -> None:
    """A scan MAY answer an empty page with a `LastEvaluatedKey` (Scan's page): it reads on."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=1, empty_first_page=True)
    context = instance.context(tmp_path)
    DATA_TABLE.run(context)
    assert instance.aws.operations("dynamodb").count("Scan") == 2  # noqa: PLR2004
    assert instance.aws.table is not None
    assert context.deferred


def test_a_table_already_deleting_is_waited_on(tmp_path: Path) -> None:
    """A table a stopped run began deleting is waited on, with no second delete."""
    instance = whole_instance()
    instance.aws.table = FakeTable(status="DELETING", reads_to_delete=3, items=5)
    DATA_TABLE.run(instance.context(tmp_path))
    assert instance.aws.table is None
    assert "DeleteTable" not in instance.aws.operations()


# The certificate and the address (D190, 3).


def test_the_recorded_certificate_and_address_are_deleted_and_ses_forgotten(
    tmp_path: Path,
) -> None:
    """Exactly the `aws` stage's certificate and the `ses` stage's recorded address."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    CERTIFICATE.run(context)
    assert instance.aws.certificates == set()
    assert instance.aws.identities == {DOMAIN}
    deleted = [p for s, op, p in instance.aws.calls if op == "DeleteEmailIdentity"]
    assert deleted == [{"EmailIdentity": ADDRESS}]
    assert [p for s, op, p in instance.aws.calls if op == "DeleteCertificate"] == [
        {"CertificateArn": CERTIFICATE_ARN}
    ]
    assert "ses" not in context.saved.stages
    assert "aws" in context.saved.stages


def test_an_address_the_ses_stage_did_not_make_is_never_deleted(tmp_path: Path) -> None:
    """Without `address_identity_created`, no identity is deleted, whatever is recorded."""
    instance = whole_instance()
    instance.saved.stages["ses"] = {"finished": True, "address_identity": ADDRESS}
    CERTIFICATE.run(instance.context(tmp_path))
    assert ADDRESS in instance.aws.identities
    assert "DeleteEmailIdentity" not in instance.aws.operations()
    instance.saved.stages["ses"] = {"finished": True}
    CERTIFICATE.run(instance.context(tmp_path))
    assert ADDRESS in instance.aws.identities
    assert "DeleteEmailIdentity" not in instance.aws.operations()


def test_the_recorded_address_wins_over_admin_email(tmp_path: Path) -> None:
    """An old record's `address_identity` is deleted, lower-cased, though `admin_email` changed."""
    instance = whole_instance()
    instance.aws.identities.add("first@example.com")
    instance.saved.stages["ses"] = {
        "address_identity_created": True,
        "address_identity": "First@Example.com",
    }
    CERTIFICATE.run(instance.context(tmp_path))
    assert "first@example.com" not in instance.aws.identities
    assert ADDRESS in instance.aws.identities


def test_with_the_flag_and_no_recorded_address_admin_email_is_deleted(tmp_path: Path) -> None:
    """The fallback of D190 (3): the flag set and no address recorded."""
    instance = whole_instance()
    instance.saved.stages["ses"] = {"address_identity_created": True}
    CERTIFICATE.run(instance.context(tmp_path))
    assert ADDRESS not in instance.aws.identities


EARLIER = "earlier@example.com"


def _two_identities(*, gone: str | None = None) -> Instance:
    # A changed `admin_email`: the stage made the earlier address, then `ADDRESS`, in that order.
    instance = whole_instance()
    instance.aws.identities.add(EARLIER)
    instance.saved.stages["ses"] = {
        "finished": True,
        "address_identity_created": True,
        "address_identities": f"{EARLIER} {ADDRESS}",
    }
    if gone is not None:
        instance.aws.identities.discard(gone)
    return instance


def test_every_identity_the_command_made_is_deleted_each_in_a_line_of_its_own(
    tmp_path: Path,
) -> None:
    """E0.11-T01-S02: the earlier address of a changed `admin_email` is deleted too, in order."""
    instance = _two_identities()
    context = instance.context(tmp_path)
    CERTIFICATE.run(context)
    assert instance.aws.identities == {DOMAIN}
    deleted = [p for s, op, p in instance.aws.calls if op == "DeleteEmailIdentity"]
    assert deleted == [{"EmailIdentity": EARLIER}, {"EmailIdentity": ADDRESS}]
    said = context.out.stream.getvalue()  # type: ignore[attr-defined]
    assert f"Deleted the address identity {EARLIER}.\n" in said
    assert f"Deleted the address identity {ADDRESS}.\n" in said
    assert said.index(EARLIER) < said.index(ADDRESS), "In the order the command made them"
    assert "ses" not in context.saved.stages


@pytest.mark.parametrize("gone", [EARLIER, ADDRESS])
def test_one_of_two_identities_already_gone_is_success_and_the_other_is_deleted(
    tmp_path: Path, gone: str
) -> None:
    """A missing identity is `NotFoundException`, which is success; the other still goes."""
    instance = _two_identities(gone=gone)
    context = instance.context(tmp_path)
    CERTIFICATE.run(context)
    assert instance.aws.identities == {DOMAIN}
    said = context.out.stream.getvalue()  # type: ignore[attr-defined]
    assert f"The address identity {gone} is already gone.\n" in said
    assert "ses" not in context.saved.stages


def test_a_teardown_stopped_between_two_identities_deletes_the_other_when_run_again(
    tmp_path: Path,
) -> None:
    """The record is kept until both are gone, so the second run still knows the one left."""
    instance = _two_identities()
    real_delete = instance.aws._sesv2_DeleteEmailIdentity  # noqa: SLF001

    def refused(params: Mapping[str, object]) -> dict[str, object]:
        if params["EmailIdentity"] == EARLIER:
            return real_delete(params)
        # One of the errors its page lists (API_DeleteEmailIdentity.html).
        raise AwsRefusal(code="BadRequestException", message="The input you provided is invalid.")

    instance.aws._sesv2_DeleteEmailIdentity = refused  # type: ignore[method-assign]  # noqa: SLF001
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="BadRequestException"):
        CERTIFICATE.run(context)
    assert instance.aws.identities == {ADDRESS, DOMAIN}
    assert context.saved.stages["ses"]["address_identities"] == f"{EARLIER} {ADDRESS}"
    instance.aws._sesv2_DeleteEmailIdentity = real_delete  # type: ignore[method-assign]  # noqa: SLF001
    CERTIFICATE.run(context)
    assert instance.aws.identities == {DOMAIN}
    assert "ses" not in context.saved.stages


def test_the_state_looks_at_each_identity(tmp_path: Path) -> None:
    """Not done while either is there, whichever it is; done once both are gone."""
    for left in (EARLIER, ADDRESS):
        instance = _two_identities()
        instance.aws.certificates.clear()
        instance.aws.identities.discard(ADDRESS if left == EARLIER else EARLIER)
        report = CERTIFICATE.state(instance.context(tmp_path))
        assert report.state is StageState.NOT_DONE
        assert left in report.detail
    instance = _two_identities()
    CERTIFICATE.run(instance.context(tmp_path))
    assert instance.aws.certificates == set()
    instance.saved.stages["ses"] = {
        "address_identity_created": True,
        "address_identities": f"{EARLIER} {ADDRESS}",
    }
    assert CERTIFICATE.state(instance.context(tmp_path)).state is StageState.DONE


def test_an_old_record_and_an_identity_it_did_not_make_are_still_handled(tmp_path: Path) -> None:
    """An old record deletes its one address and leaves an identity it never recorded."""
    instance = whole_instance()
    instance.aws.identities.add(EARLIER)
    instance.saved.stages["ses"] = {
        "finished": True,
        "address_identity_created": True,
        "address_identity": ADDRESS,
    }
    CERTIFICATE.run(instance.context(tmp_path))
    assert instance.aws.identities == {EARLIER, DOMAIN}


def test_a_saved_file_written_before_the_list_loads_and_its_address_is_deleted(
    tmp_path: Path,
) -> None:
    """E0.11-T01-S02: the file as the earlier command wrote it, `address_identity` and the flag."""
    path = tmp_path / "old.json"
    path.write_text(
        json.dumps(
            {
                "values": {},
                "account_id": ACCOUNT,
                "stages": {
                    "ses": {
                        "address_identity": ADDRESS,
                        "address_identity_created": True,
                        "finished": True,
                    }
                },
            }
        ),
        encoding="utf-8",
    )
    loaded = SavedState.load(path)
    assert loaded is not None
    instance = whole_instance()
    instance.saved.stages["ses"] = loaded.stages["ses"]
    CERTIFICATE.run(instance.context(tmp_path))
    assert instance.aws.identities == {DOMAIN}


def test_a_certificate_still_in_use_stops_with_acms_words(tmp_path: Path) -> None:
    """ACM's `ResourceInUseException` is exit 6 with its words, the address left for a run again."""
    instance = whole_instance()

    def in_use(params: object) -> dict[str, object]:
        del params
        raise AwsRefusal(code="ResourceInUseException", message="Certificate is in use.")

    instance.aws._acm_DeleteCertificate = in_use  # type: ignore[method-assign]  # noqa: SLF001
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="Certificate is in use"):
        CERTIFICATE.run(context)
    assert ADDRESS in instance.aws.identities
    assert "ses" in context.saved.stages


# The deploy role and the bootstrap.


def test_the_deploy_role_stack_is_deleted(tmp_path: Path) -> None:
    """`itinerarywatch-deploy-role`, deleted and waited on."""
    instance = whole_instance()
    DEPLOY_ROLE.run(instance.context(tmp_path))
    assert DEPLOY_ROLE_STACK not in instance.aws.stacks


def test_the_bootstrap_bucket_is_emptied_then_the_stack_then_the_bucket_deleted(
    tmp_path: Path,
) -> None:
    """Every version emptied, the stack deleted, then the retained bucket.

    Each S3 call names the recorded account as the bucket's owner.
    """
    instance = whole_instance()
    BOOTSTRAP.run(instance.context(tmp_path))
    assert BUCKET not in instance.aws.buckets
    assert TOOLKIT_STACK not in instance.aws.stacks
    writes = [w for w in instance.aws.writes() if w.startswith(("s3.", "cloudformation."))]
    assert writes == ["s3.DeleteObjects", "cloudformation.DeleteStack", "s3.DeleteBucket"]
    for service, _, params in instance.aws.calls:
        if service == "s3":
            assert params["Bucket"] == BUCKET
            assert params["ExpectedBucketOwner"] == ACCOUNT


def test_a_bootstrap_bucket_of_another_owner_is_refused_and_kept(tmp_path: Path) -> None:
    """S3 refuses a bucket whose owner is not the expected one: nothing of it is deleted."""
    instance = whole_instance()
    instance.aws.bucket_owners[BUCKET] = OTHER_ACCOUNT
    with pytest.raises(ProviderRefused, match="Access Denied"):
        BOOTSTRAP.run(instance.context(tmp_path))
    assert len(instance.aws.buckets[BUCKET]) == 2  # noqa: PLR2004
    assert TOOLKIT_STACK in instance.aws.stacks


def test_the_bootstrap_is_the_qualifiers_own(tmp_path: Path) -> None:
    """Another qualifier's toolkit stack is not this instance's, and is left."""
    instance = whole_instance()
    instance.aws.stacks["CDKToolkit-other"] = FakeStack()
    BOOTSTRAP.run(instance.context(tmp_path))
    assert "CDKToolkit-other" in instance.aws.stacks


# The policies.


def test_each_policy_loses_its_other_versions_then_goes(tmp_path: Path) -> None:
    """Every version that is not the default first, then the policy (DeletePolicy's page).

    The `aws` record is kept: the certificate's validation record, the stage's last, goes later.
    """
    instance = whole_instance()
    context = instance.context(tmp_path)
    POLICIES.run(context)
    assert instance.aws.policies == {}
    versions = [p["VersionId"] for s, op, p in instance.aws.calls if op == "DeletePolicyVersion"]
    assert versions == ["v1", "v1", "v1"]
    assert "aws" in context.saved.stages


def test_a_policy_still_attached_stops_with_iams_words(tmp_path: Path) -> None:
    """`DeleteConflict` is exit 6, and the `aws` record is kept for a run again."""
    instance = whole_instance()
    instance.aws.attached.add(POLICY_NAMES[0])
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="attached"):
        POLICIES.run(context)
    assert "aws" in context.saved.stages


# The DNS records and the Worker (D179, D186, D190).


def test_only_the_commands_own_records_are_deleted(tmp_path: Path) -> None:
    """Records with the mark go, and no other.

    A record of the owner's, unmarked or marked for another domain, stays (D179, 4).
    """
    instance = whole_instance()
    cloudflare = instance.cloudflare
    owners = cloudflare.add_record(f"www.{DOMAIN}", "CNAME", "elsewhere.example.com")
    other = cloudflare.add_record(
        f"other.{DOMAIN}", "TXT", '"x"', comment="itinerarywatch other.example.com"
    )
    DNS_AND_WORKER.run(instance.context(tmp_path))
    assert cloudflare.records[ZONE_ID] == [owners, other]


def test_this_instances_worker_is_deleted_with_the_rolled_workers_token(tmp_path: Path) -> None:
    """The deploy's own token is rolled and its new value deletes the Worker, without `force`."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert WORKER not in cloudflare.scripts
    (delete,) = [r for r in cloudflare.fake.requests if "/workers/scripts/" in r.path]
    assert delete.method == "DELETE"
    assert "force" not in delete.params
    assert cloudflare.role_of(delete.authorization) == WORKERS_NAME
    rolls = [r for r in cloudflare.fake.requests if r.method == "PUT"]
    assert len(rolls) == 1
    assert "deploy" not in context.saved.stages
    assert_no_values(cloudflare, printed(context))


def test_a_setup_after_a_teardown_stopped_at_the_worker_sets_the_rolled_tokens_secret_again(
    tmp_path: Path,
) -> None:
    """The roll ends the value the fork's secret holds, so the saved record says it is not set.

    The Worker's delete is refused, with a made-up 500, and the owner sets the instance up again:
    the `cloudflare` stage MUST NOT take the secret as set, since its token's value has changed.
    """
    instance = whole_instance()
    cloudflare = instance.cloudflare
    (token,) = cloudflare.named(WORKERS_NAME)
    old = token.value
    record = instance.saved.stages["cloudflare"]
    record["CLOUDFLARE_WORKERS_TOKEN_token_id"] = token.id
    record["CLOUDFLARE_WORKERS_TOKEN_set"] = True
    path = f"/accounts/{ACCOUNT_ID}/workers/scripts/{WORKER}"
    cloudflare.fake.refuse("DELETE", path, [(10013, "Made up: an internal error")], status=500)
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="Made up"):
        DNS_AND_WORKER.run(context)
    assert token.value != old
    saved = json.loads(context.saved_path.read_text(encoding="utf-8"))
    assert saved["stages"]["cloudflare"]["CLOUDFLARE_WORKERS_TOKEN_set"] is False
    answer_github(instance.runner)
    CLOUDFLARE_STAGE.run(instance.context(tmp_path))
    secrets = [
        call.stdin
        for call in instance.runner.calls_to("gh", "secret", "set")
        if "CLOUDFLARE_WORKERS_TOKEN" in call.args
    ]
    assert secrets == [token.value]


def test_a_worker_whose_token_is_gone_is_deleted_with_one_minted_anew(tmp_path: Path) -> None:
    """With no Workers token left, one is minted exactly as the `cloudflare` stage mints it."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    (token,) = cloudflare.named(WORKERS_NAME)
    del cloudflare.tokens[token.id]
    DNS_AND_WORKER.run(instance.context(tmp_path))
    assert WORKER not in cloudflare.scripts
    assert [body["name"] for body in cloudflare.minted() if body["name"] == WORKERS_NAME] == [
        WORKERS_NAME
    ]
    (minted,) = cloudflare.minted(WORKERS_NAME)
    assert "expires_on" not in minted


def test_a_worker_that_is_not_this_instances_is_left(tmp_path: Path) -> None:
    """A Worker of the name that serves another domain, with no deploy record, is not deleted."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    cloudflare.domains.clear()
    serve(cloudflare, "other.example.com")
    instance.saved.stages["deploy"] = {"finished": True}
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert WORKER in cloudflare.scripts
    assert [r for r in cloudflare.fake.requests if "/workers/scripts/" in r.path] == []
    assert "not this instance's" in printed(context)
    assert cloudflare.named(WORKERS_NAME)[0].value in cloudflare.issued


def test_a_worker_that_serves_the_domain_is_this_instances_without_a_record(
    tmp_path: Path,
) -> None:
    """D179 (5): the custom domain naming the instance's domain makes it this instance's."""
    instance = whole_instance()
    instance.saved.stages.pop("deploy")
    DNS_AND_WORKER.run(instance.context(tmp_path))
    assert WORKER not in instance.cloudflare.scripts


# The tokens (D179, 2; D181).


def test_the_domains_four_tokens_go_and_no_other(tmp_path: Path) -> None:
    """The deploy's two, then the setup and lookup tokens; Terry's own and another domain's stay."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    for name in FOREIGN_NAMES:
        cloudflare.add_token(name)
    cloudflare.add_token(SETUP_NAME)
    cloudflare.add_token(LOOKUP_NAME)
    context = instance.context(tmp_path)
    TOKENS.run(context)
    assert sorted(token.name for token in cloudflare.tokens.values()) == sorted(FOREIGN_NAMES)
    deleted = [r.path for r in cloudflare.fake.requests if r.method == "DELETE"]
    assert len(deleted) == 4  # noqa: PLR2004
    for request in cloudflare.fake.requests:
        assert cloudflare.role_of(request.authorization) == "owner"
    assert "cloudflare" not in context.saved.stages
    assert "Account API tokens" in printed(context)
    assert "Create additional tokens" not in printed(context)


def _expired_instance() -> Instance:
    """Return a whole instance that also holds an expired setup and an expired lookup token."""
    instance = whole_instance()
    instance.cloudflare.add_token(SETUP_NAME, status="expired")
    instance.cloudflare.add_token(LOOKUP_NAME, status="expired")
    return instance


def test_expired_tokens_of_the_domains_own_names_go_too_and_no_other(tmp_path: Path) -> None:
    """D205: Cloudflare lists them only when asked; another domain's expired token stays."""
    instance = _expired_instance()
    cloudflare = instance.cloudflare
    foreign = cloudflare.add_token(f"itinerarywatch-setup other.{DOMAIN}", status="expired")
    context = instance.context(tmp_path)
    TOKENS.run(context)
    assert not cloudflare.named(SETUP_NAME)
    assert not cloudflare.named(LOOKUP_NAME)
    assert foreign.id in cloudflare.tokens
    assert f"Deleted the token {SETUP_NAME}." in printed(context)
    assert f"Deleted the token {LOOKUP_NAME}." in printed(context)


def test_several_tokens_of_one_name_are_each_said(tmp_path: Path) -> None:
    """A live and an expired token of one name: a line for each."""
    instance = whole_instance()
    instance.cloudflare.add_token(SETUP_NAME)
    instance.cloudflare.add_token(SETUP_NAME, status="expired")
    context = instance.context(tmp_path)
    TOKENS.run(context)
    assert not instance.cloudflare.named(SETUP_NAME)
    assert printed(context).splitlines().count(f"Deleted the token {SETUP_NAME}.") == 2  # noqa: PLR2004


def test_the_tokens_state_counts_only_live_tokens_as_left(tmp_path: Path) -> None:
    """D205: expired tokens alone are done, and named; a live one is left, not the expired one."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    TOKENS.run(context)
    instance.cloudflare.add_token(SETUP_NAME, status="expired")
    only_expired = TOKENS.state(instance.context(tmp_path))
    assert only_expired.state == StageState.DONE
    assert SETUP_NAME in only_expired.detail
    instance.cloudflare.add_token(LOOKUP_NAME)
    found = TOKENS.state(instance.context(tmp_path))
    assert found.state != StageState.DONE
    assert LOOKUP_NAME in str(found.detail)
    assert SETUP_NAME not in str(found.detail)


def test_a_refused_delete_of_an_expired_token_is_said_and_the_teardown_goes_on(
    tmp_path: Path,
) -> None:
    """D205: a line names it, nothing raises, the others go, and it is not said deleted."""
    instance = _expired_instance()
    cloudflare = instance.cloudflare
    (stuck,) = cloudflare.named(SETUP_NAME)
    cloudflare.undeletable.add(stuck.id)
    context = instance.context(tmp_path)
    TOKENS.run(context)
    text = printed(context)
    assert stuck.id in cloudflare.tokens
    assert not cloudflare.named(LOOKUP_NAME)
    assert f"An expired token named {SETUP_NAME} was not deleted." in text
    assert "Cloudflare answered HTTP 400" in text
    assert f"Deleted the token {SETUP_NAME}" not in text
    assert f"There is no token named {SETUP_NAME}" not in text
    assert f"Deleted the token {LOOKUP_NAME}." in text
    assert "cloudflare" not in context.saved.stages
    assert_no_values(cloudflare, text)
    assert stuck.id not in text


def test_a_refused_delete_of_a_live_token_still_stops_the_teardown(tmp_path: Path) -> None:
    """A refusal for a token that has not expired stops the step with Cloudflare's words."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    live = cloudflare.add_token(SETUP_NAME)
    cloudflare.undeletable.add(live.id)
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused):
        TOKENS.run(context)
    assert live.id in cloudflare.tokens


# The Clerk application (D184, D188).


def test_the_recorded_clerk_application_is_deleted_by_its_id_and_never_named_by_it(
    tmp_path: Path,
) -> None:
    """`clerk api --platform -X DELETE` with `--app`; another application of the same name stays."""
    instance = whole_instance()
    instance.clerk.applications[OTHER_APP_ID] = APP_NAME
    context = instance.context(tmp_path)
    CLERK_APPLICATION.run(context)
    assert instance.clerk.applications == {OTHER_APP_ID: APP_NAME}
    (call,) = clerk_deletes(instance)
    assert call[len(CLERK) : len(CLERK) + 2] == ("api", f"/v1/platform/applications/{APP_ID}")
    assert "--platform" in call
    assert "clerk" not in context.saved.stages
    assert APP_ID not in printed(context)
    assert f"Deleted the Clerk application {APP_NAME}." in printed(context)


def test_no_recorded_application_means_none_is_deleted(tmp_path: Path) -> None:
    """One the `clerk` stage did not record is never deleted, whatever its name."""
    instance = whole_instance()
    instance.saved.stages.pop("clerk")
    CLERK_APPLICATION.run(instance.context(tmp_path))
    assert instance.clerk.applications == {APP_ID: APP_NAME}
    assert clerk_deletes(instance) == []


def test_an_application_gone_before_its_delete_is_gone(tmp_path: Path) -> None:
    """Listed, then gone before its delete: Clerk's 404, read again, is success."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    workspace = instance.clerk

    def gone_on_delete(call: object) -> object:
        workspace.applications.clear()
        return original(call)  # type: ignore[arg-type]

    original = workspace._delete  # noqa: SLF001
    instance.runner.answer([*CLERK, "api"], gone_on_delete)  # type: ignore[arg-type]
    CLERK_APPLICATION.run(context)
    assert "already gone" in printed(context)
    assert "clerk" not in context.saved.stages


def test_the_clerk_step_keeps_the_account(tmp_path: Path) -> None:
    """D190 (2): the account is kept; the frame, not the step, says so last."""
    instance = whole_instance()
    context: Context = instance.context(tmp_path)
    CLERK_APPLICATION.run(context)
    assert context.saved.account_id == ACCOUNT
    assert "keeps the AWS account's id" not in printed(context)


def test_a_delete_clerk_refuses_while_the_application_is_listed_stops(tmp_path: Path) -> None:
    """Refused and still listed: exit 6 with Clerk's words, and the `clerk` record kept."""
    instance = whole_instance()
    refusal = {"errors": [{"message": "forbidden", "long_message": "Not allowed", "code": "x"}]}
    instance.runner.answer(
        [*CLERK, "api"], stdout=json.dumps(refusal), stderr="Not allowed\n", returncode=1
    )
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused):
        CLERK_APPLICATION.run(context)
    assert instance.clerk.applications == {APP_ID: APP_NAME}
    assert "clerk" in context.saved.stages


# The log groups (D192, 1).


def test_the_instances_log_groups_go_after_the_stack_and_no_other(tmp_path: Path) -> None:
    """Both prefixes, read page by page; a group of another name is never touched."""
    instance = whole_instance()
    APP_STACK_STEP.run(instance.context(tmp_path))
    assert sorted(instance.aws.log_groups) == sorted(OTHER_LOG_GROUPS)
    deleted = [str(p["logGroupName"]) for s, op, p in instance.aws.calls if op == "DeleteLogGroup"]
    assert sorted(deleted) == sorted(OWN_LOG_GROUPS)
    prefixes = [
        p["logGroupNamePrefix"]
        for s, op, p in instance.aws.calls
        if s == "logs" and (op == "DescribeLogGroups")
    ]
    assert prefixes.count("/aws/lambda/itinerarywatch-") == 2  # noqa: PLR2004 - Two pages.
    ops = instance.aws.operations()
    assert ops.index("DeleteStack") < ops.index("DeleteLogGroup")


def test_a_log_group_gone_before_its_delete_is_success(tmp_path: Path) -> None:
    """`ResourceNotFoundException` on the delete is a group already gone."""
    instance = whole_instance()
    original = instance.aws._logs_DescribeLogGroups  # noqa: SLF001

    def listed_then_gone(params: Mapping[str, object]) -> dict[str, object]:
        answer = original(params)
        instance.aws.log_groups.clear()
        return answer

    instance.aws._logs_DescribeLogGroups = listed_then_gone  # type: ignore[method-assign]  # noqa: SLF001
    context = instance.context(tmp_path)
    APP_STACK_STEP.run(context)
    assert "already gone" in printed(context)


def test_the_app_stacks_state_names_a_log_group_left(tmp_path: Path) -> None:
    """With the stack gone and a group of the instance's left, the step is not done."""
    instance = whole_instance()
    instance.aws.stacks.pop(APP_STACK)
    found = APP_STACK_STEP.state(instance.context(tmp_path))
    assert found.state == StageState.NOT_DONE
    assert "log groups" in found.detail


# What the owner deleted by hand (D195, 2).


def test_a_fork_already_deleted_counts_as_actions_off(tmp_path: Path) -> None:
    """GitHub's 404 for the fork: nothing is switched off, the record goes, the run goes on."""
    instance = gone_instance()
    instance.fork.gone = True
    context = instance.context(tmp_path)
    ACTIONS.run(context)
    assert gh_writes(instance) == []
    assert "github" not in context.saved.stages
    assert "The fork in the clone's origin is gone" in printed(context)
    assert ACTIONS.state(context).state == StageState.DONE


def test_a_fork_refusing_otherwise_still_stops(tmp_path: Path) -> None:
    """Only a 404 is a fork gone: any other refusal is exit 6, and the record is kept."""
    instance = whole_instance()
    instance.runner.answer(
        ["gh", "api", "--method", "GET", f"repos/{FORK}"],
        stderr="gh: Forbidden (HTTP 403)\n",
        returncode=1,
    )
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="HTTP 403"):
        ACTIONS.run(context)
    assert "github" in context.saved.stages


def test_a_zone_already_removed_has_no_records_and_its_worker_is_found_by_the_account(
    tmp_path: Path,
) -> None:
    """No zone: no record is listed or deleted; the Worker is found in the recorded account."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    cloudflare.zones.clear()
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert [r for r in cloudflare.fake.requests if "/dns_records" in r.path] == []
    assert WORKER not in cloudflare.scripts
    assert "is gone from Cloudflare" in printed(context)
    assert {"deploy", "aws"}.isdisjoint(context.saved.stages)
    assert DNS_AND_WORKER.state(context).state == StageState.DONE


def test_a_zone_removed_and_no_recorded_account_skips_the_worker_saying_so(
    tmp_path: Path,
) -> None:
    """Without a zone or a recorded Cloudflare account there is nowhere to look: it is said."""
    instance = whole_instance()
    instance.cloudflare.zones.clear()
    instance.saved.stages["cloudflare"].pop("account_id")
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert WORKER in instance.cloudflare.scripts
    assert f"Skipped the Worker {WORKER}" in printed(context)
    assert "deploy" not in context.saved.stages


def test_a_zone_removed_with_the_workers_token_gone_skips_the_worker(tmp_path: Path) -> None:
    """The token's policies name the zone: with both gone it cannot be made again, and is not."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    cloudflare.zones.clear()
    (token,) = cloudflare.named(WORKERS_NAME)
    del cloudflare.tokens[token.id]
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert WORKER in cloudflare.scripts
    assert cloudflare.minted(WORKERS_NAME) == []
    assert "cannot be made again" in printed(context)


# Gone between the read and the delete: success, not exit 6.


def test_a_record_gone_between_its_list_and_its_delete_is_success(tmp_path: Path) -> None:
    """Cloudflare's 404 for a record no longer listed is a record already gone."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    record = cloudflare.records[ZONE_ID][0]

    def gone(request: httpx.Request) -> httpx.Response:
        del request
        cloudflare.records[ZONE_ID].remove(record)
        # https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/delete/
        body = {"success": False, "errors": [{"code": 81044, "message": "Record not found"}]}
        return httpx.Response(404, json={**body, "messages": [], "result": None})

    cloudflare.fake.route("DELETE", f"/zones/{ZONE_ID}/dns_records/{record['id']}", gone)
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert cloudflare.records[ZONE_ID] == []
    assert "Deleted 1 DNS record the command wrote" in printed(context)


def test_a_worker_gone_between_its_read_and_its_delete_is_success(tmp_path: Path) -> None:
    """Cloudflare's refusal of the delete, the Worker no longer listed, is a Worker gone."""
    instance = whole_instance()
    cloudflare = instance.cloudflare

    def gone(request: httpx.Request) -> httpx.Response:
        del request
        cloudflare.scripts.remove(WORKER)
        return cloudflare._missing(f"script {WORKER}")  # noqa: SLF001

    cloudflare.fake.route("DELETE", f"/accounts/{ACCOUNT_ID}/workers/scripts/{WORKER}", gone)
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert f"The Worker {WORKER} is already gone." in printed(context)


def test_a_table_gone_between_its_read_and_its_delete_is_success(tmp_path: Path) -> None:
    """`ResourceNotFoundException` on the delete is a table already gone."""
    instance = whole_instance()
    original = instance.aws._dynamodb_DescribeTable  # noqa: SLF001

    def described_then_gone(params: Mapping[str, object]) -> dict[str, object]:
        answer = original(params)
        instance.aws.table = None
        return answer

    instance.aws._dynamodb_DescribeTable = described_then_gone  # type: ignore[method-assign]  # noqa: SLF001
    context = instance.context(tmp_path, delete_data=True)
    DATA_TABLE.run(context)
    assert "is already gone" in printed(context)


def test_a_policy_gone_between_its_read_and_its_delete_is_said_to_be_gone(tmp_path: Path) -> None:
    """`NoSuchEntity` on the delete: the line says the policy was already gone."""
    instance = whole_instance()
    original = instance.aws._iam_ListPolicyVersions  # noqa: SLF001

    def listed_then_gone(params: Mapping[str, object]) -> dict[str, object]:
        answer = original(params)
        instance.aws.policies.pop(str(params["PolicyArn"]).rsplit("/", 1)[-1])
        return answer

    instance.aws._iam_ListPolicyVersions = listed_then_gone  # type: ignore[method-assign]  # noqa: SLF001
    context = instance.context(tmp_path)
    POLICIES.run(context)
    assert printed(context).count("is already gone") == 3  # noqa: PLR2004
    assert "Deleted the policy" not in printed(context)


def test_a_stack_left_in_review_is_deleted_not_waited_on(tmp_path: Path) -> None:
    """`REVIEW_IN_PROGRESS`, a change set never executed, would never move: it is deleted."""
    instance = whole_instance()
    instance.aws.stacks[APP_STACK] = FakeStack(status="REVIEW_IN_PROGRESS")
    APP_STACK_STEP.run(instance.context(tmp_path))
    assert APP_STACK not in instance.aws.stacks
    assert instance.aws.operations().count("DeleteStack") == 1


# The nits.


def test_the_tokens_step_deletes_exactly_the_domains_own_names() -> None:
    """The four names are the command's own (D179, 2; D181), in the order they are deleted."""
    assert set(names_in_order(DOMAIN)) == set(own_token_names(DOMAIN))
    assert len(names_in_order(DOMAIN)) == len(own_token_names(DOMAIN))


def test_the_dns_step_counts_what_it_deleted(tmp_path: Path) -> None:
    """It says how many records it deleted, or that none was left."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert "Deleted 2 DNS records the command wrote in example.com." in printed(context)
    again = instance.context(tmp_path)
    DNS_AND_WORKER.run(again)
    assert "No DNS record of the command's was left in example.com." in printed(again)


def test_the_aws_record_goes_with_the_certificates_validation_record(tmp_path: Path) -> None:
    """`dns-and-worker` removes the `aws` record: its validation record is that stage's last."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    assert "aws" not in context.saved.stages
    assert context.saved.account_id == ACCOUNT


def test_only_check_asks_for_the_cloudflare_token(tmp_path: Path) -> None:
    """Only `check`, the first step, asks for the owner's token (D223, 4); the others use it."""
    context = whole_instance().context(tmp_path)
    asking = [
        step.name for step in ALL_STEPS if any("token from" in line for line in step.plan(context))
    ]
    assert asking == ["check"]


def test_the_refusal_with_no_account_names_the_tokens_step_by_hand(tmp_path: Path) -> None:
    """D192 (2): exit 3, naming docs/setup.md 5.3 for the tokens."""
    instance = whole_instance(account_id=None)
    with pytest.raises(CheckRefused) as raised:
        ACTIONS.run(instance.context(tmp_path))
    assert "docs/setup.md 5.3" in str(raised.value)
    assert raised.value.code == 3  # noqa: PLR2004


def test_a_404_on_the_forks_actions_still_stops(tmp_path: Path) -> None:
    """Only the repository's 404 is a fork gone: one on its Actions' read is exit 6."""
    instance = whole_instance()
    instance.runner.answer(
        ["gh", "api", "--method", "GET", f"repos/{FORK}/actions/permissions"],
        stderr="gh: Not Found (HTTP 404)\n",
        returncode=1,
    )
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused, match="HTTP 404"):
        ACTIONS.run(context)
    assert "github" in context.saved.stages
