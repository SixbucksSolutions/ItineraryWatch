"""The teardown's `app-stack` step: the application stack, deleted and waited on.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.2 as calls, E0.10-T03-S02:

- **It deletes `itinerarywatch-app` and waits until it is gone**: the functions, the schedules,
  the queues, the API and its domain, SES's domain identity, the rehearsal's table and the log
  groups go with it. The data table is retained, and is the next step's.
- **Card #101 is applied** (D162, D178): the execution policy reads any event source mapping, so
  the delete needs no fallback, and **none is made** (D171). A resource that cannot be deleted
  stops the step with CloudFormation's own words, exit 6.
- **It runs after the account guard** (D168), and **is idempotent**: a stack already gone is
  success, one being deleted is waited on, and one whose delete failed is deleted again.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.stage_aws import APP_STACK_NAME
from itinerarywatch_setup.undo import (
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


@dataclass
class AppStackStep:
    """`app-stack`: delete the application stack (docs/setup.md 9.2)."""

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

    def state(self, context: Context) -> StageReport:
        """Say whether the application stack is gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        with aws_refusals(APP_STACK_STEP):
            return report(self.name, stack_left(context, APP_STACK_NAME))


STEP = AppStackStep()
