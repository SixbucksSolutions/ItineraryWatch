"""The teardown's `app-stack` step: the application stack, deleted and waited on.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.2 as calls, E0.10-T03-S02:

- **It deletes `itinerarywatch-app` and waits until it is gone**: the functions, the schedules,
  the queues, the API and its domain, SES's domain identity, the rehearsal's table and the log
  groups go with it. The data table is retained, and is the next step's.
- **Card #101 is applied** (D162, D178): the execution policy reads any event source mapping, so
  the delete needs no fallback, and **none is made** (D171). A resource that cannot be deleted
  stops the step with CloudFormation's own words, exit 6.
- **Then it deletes the log groups the stack's resources leave behind** (D192, 1;
  docs/setup-by-hand.md 9.8): only those named for the instance's own resources,
  `/aws/lambda/itinerarywatch-*` and `itinerarywatch-*` (D46), found by prefix page by page; **no
  other log group is touched**. The setup's account guard holds one instance to an account, so
  those names are this instance's.
- **It runs after the account guard** (D168), and **is idempotent**: a stack already gone is
  success, one being deleted is waited on, and one whose delete failed is deleted again; a log
  group already gone is success.

CloudWatch Logs' API reference, read 2026-12-13: `DescribeLogGroups`, its `logGroupNamePrefix` and
`nextToken`
(https://docs.aws.amazon.com/AmazonCloudWatchLogs/latest/APIReference/API_DescribeLogGroups.html),
and `DeleteLogGroup`, a group that is not there answering `ResourceNotFoundException`
(https://docs.aws.amazon.com/AmazonCloudWatchLogs/latest/APIReference/API_DeleteLogGroup.html).
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

from botocore.exceptions import ClientError

from itinerarywatch_setup.stage_aws import APP_STACK_NAME
from itinerarywatch_setup.undo import (
    aws_code,
    aws_refusals,
    delete_stack,
    guard,
    guard_report,
    report,
    stack_left,
)

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "app-stack"
APP_STACK_STEP = "teardown-app-stack"
# How long the delete is waited on, in seconds: the API's custom domain takes the longest.
APP_STACK_LIMIT = 1800.0
LOG_GROUPS_STEP = "teardown-log-groups"
# The prefixes of the log groups named for the instance's own resources (D46, D192).
LOG_GROUP_PREFIXES = ("/aws/lambda/itinerarywatch-", "itinerarywatch-")
_GONE = "ResourceNotFoundException"


def log_groups(context: Context) -> list[str]:
    """Return the names of the log groups named for the instance's resources, reading only.

    Raises:
        ClientError: AWS refused.
    """
    # The lock holds no stubs for CloudWatch Logs: its client is `Any` to mypy.
    logs: Any = context.providers.aws.client("logs")
    names: list[str] = []
    for prefix in LOG_GROUP_PREFIXES:
        token: str | None = None
        while True:
            page = logs.describe_log_groups(
                logGroupNamePrefix=prefix, **({"nextToken": token} if token else {})
            )
            for group in page.get("logGroups", []):
                name = group.get("logGroupName")
                if isinstance(name, str) and name.startswith(prefix) and name not in names:
                    names.append(name)
            token = page.get("nextToken")
            if not token:
                break
    return names


def delete_log_groups(context: Context) -> None:
    """Delete the log groups named for the instance's resources; one already gone is success.

    Raises:
        ProviderRefused: AWS refused.
    """
    with aws_refusals(LOG_GROUPS_STEP):
        names = log_groups(context)
        logs: Any = context.providers.aws.client("logs")
        for name in names:
            try:
                logs.delete_log_group(logGroupName=name)
            except ClientError as error:
                if aws_code(error) != _GONE:
                    raise
                context.out.line(f"The log group {name} is already gone.")
                continue
            context.out.line(f"Deleted the log group {name}.")
    if not names:
        context.out.line("No log group of the instance's was left.")


@dataclass
class AppStackStep:
    """`app-stack`: delete the application stack (docs/setup-by-hand.md 9.2)."""

    name: str = STEP_NAME
    summary: str = "Delete the application stack."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                f"Delete the stack {APP_STACK_NAME} and wait up to {APP_STACK_LIMIT / 60:.0f}"
                " minutes for it to be gone; the data table is retained by it."
            ),
            (
                "Delete the log groups whose names start /aws/lambda/itinerarywatch- or"
                " itinerarywatch-, and no other."
            ),
        ]

    def run(self, context: Context) -> None:
        """Delete the application stack and wait for it to be gone.

        Raises:
            CheckRefused: The account guard refused.
            WaitingOnWorld: The stack is changing, or its delete is not done within the limit.
            ProviderRefused: AWS refused, or the delete failed.
        """
        guard(context)
        delete_stack(context, APP_STACK_NAME, step=APP_STACK_STEP, limit=APP_STACK_LIMIT)
        delete_log_groups(context)

    def state(self, context: Context) -> StageReport:
        """Say whether the application stack is gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        with aws_refusals(APP_STACK_STEP):
            left = stack_left(context, APP_STACK_NAME)
            groups = log_groups(context)
        if left is None and groups:
            left = (
                f"The log group {groups[0]} is left."
                if len(groups) == 1
                else f"{len(groups)} log groups of the instance's are left, such as {groups[0]}."
            )
        return report(self.name, left)


STEP = AppStackStep()
