"""The teardown's `deploy-role-stack` step: the deploy role's stack, deleted and waited on.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.5 as calls, E0.10-T03-S02:

- **It deletes `itinerarywatch-deploy-role` and waits until it is gone**: the role
  `itinerarywatch-github-deploy`, and GitHub's OIDC provider when the stack made it. A provider the
  account held before is not the stack's, and stays.
- **It MUST run before the bootstrap's step**, whose CloudFormation role deletes it.
- **It runs after the account guard** (D168), and **is idempotent**, as `undo.delete_stack` is.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.stage_aws import DEPLOY_ROLE_STACK_NAME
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

STEP_NAME = "deploy-role-stack"
DEPLOY_ROLE_STEP = "teardown-deploy-role-stack"
DEPLOY_ROLE_LIMIT = 900.0


@dataclass
class DeployRoleStackStep:
    """`deploy-role-stack`: delete the deploy role's stack (docs/setup-by-hand.md 9.5)."""

    name: str = STEP_NAME
    summary: str = "Delete the deploy-role stack."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                f"Delete the stack {DEPLOY_ROLE_STACK_NAME} and wait up to"
                f" {DEPLOY_ROLE_LIMIT / 60:.0f} minutes for it to be gone."
            ),
        ]

    def run(self, context: Context) -> None:
        """Delete the deploy role's stack and wait for it to be gone.

        Raises:
            CheckRefused: The account guard refused.
            WaitingOnWorld: The stack is changing, or its delete is not done within the limit.
            ProviderRefused: AWS refused, or the delete failed.
        """
        guard(context)
        delete_stack(
            context, DEPLOY_ROLE_STACK_NAME, step=DEPLOY_ROLE_STEP, limit=DEPLOY_ROLE_LIMIT
        )

    def state(self, context: Context) -> StageReport:
        """Say whether the deploy role's stack is gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        with aws_refusals(DEPLOY_ROLE_STEP):
            return report(self.name, stack_left(context, DEPLOY_ROLE_STACK_NAME))


STEP = DeployRoleStackStep()
