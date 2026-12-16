"""What every teardown step shares: the account guard, the waits and the records (E0.10-T03-S02).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("`teardown`") and D168,
D176 and D190 are the design. This module is not a step: `lookup.py` looks up only the names
`stages._TEARDOWN_PLACEHOLDERS` gives, and none of them is `undo`.

- **Every step runs the account guard before anything it deletes** (D168): the AWS account MUST be
  the one the saved file records, and **with no recorded account the teardown refuses**, since it
  cannot tell whose resources it would delete. The guard is the `aws` stage's own, never a weaker
  copy.
- **Every delete is idempotent**: a thing already gone is success, so that a run stopped half-way
  runs again to the end.
- **A wait reads every so often up to a limit**, through `Context.sleep` and `Context.monotonic`,
  and past it stops with exit 4 and the step.
- **A name another story uses MUST be public** (D191, 3): the guard is
  `stage_aws.guarded_account`, the Clerk call `stage_clerk.call_clerk`, and what finds what setup
  made is the stages' own, by public names; only the error plumbing here is the teardown's own.
- **A stage's record is removed once everything that stage made is undone** (D176), so that the
  locked values (D175) are free again and no later setup reads an id of something gone. **The
  saved file's AWS account id is kept** (D190, 2).
"""

import contextlib
from typing import TYPE_CHECKING

from botocore.exceptions import BotoCoreError, ClientError

from itinerarywatch_setup import suggest
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnWorld
from itinerarywatch_setup.stage_aws import AWS, find_stack, guarded_account
from itinerarywatch_setup.stage_clerk import call_clerk
from itinerarywatch_setup.stages import StageReport, StageState
from itinerarywatch_setup.values import setup_command

if TYPE_CHECKING:
    from collections.abc import Callable, Iterator, Sequence

    from itinerarywatch_setup.providers import CommandResult
    from itinerarywatch_setup.stages import Context

# A stack's statuses, as CloudFormation's `DescribeStacks` gives them
# (https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_Stack.html).
DELETE_IN_PROGRESS = "DELETE_IN_PROGRESS"
DELETE_FAILED = "DELETE_FAILED"
IN_PROGRESS_SUFFIX = "_IN_PROGRESS"
# A change set made and never executed leaves a stack `REVIEW_IN_PROGRESS`, with no resource, which
# nothing will move on; `DeleteStack` deletes it (the Stack page: "Ongoing creation of one or more
# stacks with an expected StackId but without any templates or resources").
REVIEW_IN_PROGRESS = "REVIEW_IN_PROGRESS"
DELETABLE_IN_PROGRESS = (DELETE_IN_PROGRESS, REVIEW_IN_PROGRESS)
# How often a stack's delete is read.
STACK_INTERVAL = 15.0


def no_account_message(context: Context) -> str:
    """Return the refusal for a saved file that records no AWS account."""
    domain = context.values.domain
    # A teardown has saved its values before any step (`stages._record_values`), so the command
    # is whole with `--domain`; the helper is the one every stage uses all the same.
    setup_aws = setup_command(context.values, context.saved, "aws")
    return (
        f"The saved file {context.saved_path} records no AWS account for {domain}, so the teardown"
        " cannot tell whose resources it would delete, and deletes none. The account is recorded"
        f" by `{setup_aws}`; anything made before it, such as Cloudflare's tokens, is deleted by"
        " hand (docs/setup.md 5.3)."
    )


def again_command(context: Context) -> str:
    """Return the teardown to run again, whole: its domain, and `--delete-data` if it was given.

    The flag is carried, since a run again without it leaves a table that holds items (D190).
    """
    flags = (suggest.DELETE_DATA_FLAG,) if context.delete_data else ()
    return suggest.command("teardown", domain=context.values.domain, flags=flags)


def guard(context: Context) -> str:
    """Return the AWS account, once it is the one the saved file records (D168).

    It is the `aws` stage's own guard: its sign-in, then its comparison with the recorded account.

    Raises:
        CheckRefused: The saved file records no account, the profile cannot sign in, or it signs
            in to another account than the recorded one.
        ProviderRefused: AWS refused the sign-in's read.
    """
    if context.saved.account_id is None:
        # The teardown's own words, which name the tokens' hand step (D192, 2).
        raise CheckRefused(no_account_message(context))
    return guarded_account(context)


def clerk_call(context: Context, args: Sequence[str], *, step: str) -> CommandResult:
    """Run the pinned Clerk CLI in agent mode, and return its answer once it succeeded.

    It is the `clerk` stage's own call, `stage_clerk.call_clerk` (D191, 3).

    Raises:
        WaitingOnOwner: The CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused, in its words.
    """
    return call_clerk(context, args, step=step)


def aws_code(error: ClientError) -> str:
    """Return the code of AWS's error answer, or an empty string."""
    return error.response.get("Error", {}).get("Code", "")


@contextlib.contextmanager
def aws_refusals(step: str) -> Iterator[None]:
    """Stop with AWS's own words and the step on any refusal not handled inside (D171).

    Raises:
        ProviderRefused: AWS refused, or botocore failed; neither's words hold a credential.
    """
    try:
        yield
    except ClientError as error:
        detail = error.response.get("Error", {})
        code = detail.get("Code") or "an error with no code"
        message = detail.get("Message") or "It gave no message."
        words = f"{message} ({code}, at {error.operation_name})"
        raise ProviderRefused(AWS, step, words) from None
    except BotoCoreError as error:
        raise ProviderRefused(AWS, step, f"{type(error).__name__}: {error}") from None


def guard_report(context: Context, name: str) -> StageReport | None:
    """Return a step's report when the guard refuses, reading nothing else; `None` when it passes.

    A step's `state` reads nothing of an account that is not the recorded one.
    """
    try:
        guard(context)
    except CheckRefused as error:
        return StageReport(name, StageState.UNKNOWN, str(error))
    return None


def report(name: str, left: str | None) -> StageReport:
    """Return a step's state: done when nothing is left, else not done, saying what is left."""
    if left is None:
        return StageReport(name, StageState.DONE)
    return StageReport(name, StageState.NOT_DONE, left)


def forget_stage(context: Context, stage: str) -> None:
    """Remove `stage`'s record from the saved file, since what it made is undone (D176)."""
    if context.saved.stages.pop(stage, None) is not None:
        context.save()
        context.out.line(f"Removed the {stage} stage's record from the saved file.")


def wait_for(  # noqa: PLR0913 - Each is one part of a wait.
    context: Context,
    *,
    step: str,
    done: Callable[[], bool],
    interval: float,
    limit: float,
    waiting: str,
) -> None:
    """Call `done` every `interval` seconds until it is true, for up to `limit` seconds.

    Args:
        context: The run's context, whose clock and sleep the wait uses.
        step: The step, for the wait's message.
        done: What reads whether the wait is over; it MAY raise to stop the run.
        interval: The seconds between reads.
        limit: The seconds after which the wait stops.
        waiting: What is still waited on, starting with a capital, for the message.

    Raises:
        WaitingOnWorld: `done` was not true within `limit` seconds.
    """
    start = context.monotonic()
    while not done():
        if context.monotonic() - start >= limit:
            message = (
                f"{waiting} after {limit:.0f} seconds. Run `{again_command(context)}` again later;"
                " it takes up from there."
            )
            raise WaitingOnWorld(step, message)
        context.sleep(interval)


def delete_stack(context: Context, name: str, *, step: str, limit: float) -> None:
    """Delete the CloudFormation stack `name` and wait until it is gone; gone already is success.

    A stack being deleted is waited on, and one whose delete failed is deleted again, as
    docs/setup-by-hand.md 9.2 has the owner do; so is one `REVIEW_IN_PROGRESS`, a change set never
    executed. **A stack in any other change, such as a deploy still
    running, is not touched**: the step stops with exit 4, to be run again once it settles. There
    is no fallback for a resource that cannot be deleted (D162, D171): the step stops with
    CloudFormation's own words.

    Raises:
        WaitingOnWorld: The stack is changing, or its delete took longer than `limit` seconds.
        ProviderRefused: AWS refused, or the delete failed; CloudFormation's reason is the message.
    """
    cloudformation = context.providers.aws.cloudformation()
    with aws_refusals(step):
        stack = find_stack(cloudformation, name)
        if stack is None:
            context.out.line(f"The stack {name} is already gone.")
            return
        status = stack.get("StackStatus", "")
        if status.endswith(IN_PROGRESS_SUFFIX) and status not in DELETABLE_IN_PROGRESS:
            message = (
                f"The stack {name} is {status}, which may be a deploy still running. Wait for it"
                f" to finish, then run `{again_command(context)}` again."
            )
            raise WaitingOnWorld(step, message)
        if status != DELETE_IN_PROGRESS:
            cloudformation.delete_stack(StackName=name)
            context.out.line(f"Deleting the stack {name}.")

        def gone() -> bool:
            found = find_stack(cloudformation, name)
            if found is None:
                return True
            if found.get("StackStatus") == DELETE_FAILED:
                reason = found.get("StackStatusReason") or "It gave no reason."
                words = f"The stack {name} is {DELETE_FAILED}: {reason}"
                raise ProviderRefused(AWS, step, words)
            return False

        wait_for(
            context,
            step=step,
            done=gone,
            interval=STACK_INTERVAL,
            limit=limit,
            waiting=f"The stack {name} is still being deleted",
        )
    context.out.line(f"Deleted the stack {name}.")


def stack_left(context: Context, name: str) -> str | None:
    """Say what is left of the stack `name`, reading only: `None` when it is gone.

    Raises:
        ClientError: AWS refused, other than to say the stack does not exist.
    """
    stack = find_stack(context.providers.aws.cloudformation(), name)
    if stack is None:
        return None
    return f"The stack {name} is {stack.get('StackStatus', 'there')}."
