"""The teardown's first step: Actions off on the fork, so that nothing deploys while it runs.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.1 as calls, E0.10-T03-S02:

- **The fork is `fork.read_fork`'s**, from the clone's `origin` and checked to be a fork and not the
  upstream (D179, 1); **`gh`'s default repository is never used**.
- **It runs after the account guard** (D168), like every step, and **is idempotent**: Actions
  already off are left off.
- **Once Actions are off, the `github` stage's record is removed** (D176): the fork's secrets and
  variable go with the fork, which the owner deletes by hand (docs/setup.md 9.11).

GitHub's REST documentation: `GET` and `PUT repos/{owner}/{repo}/actions/permissions`, whose body
and answer hold `enabled` (https://docs.github.com/en/rest/actions/permissions).
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.fork import read_fork
from itinerarywatch_setup.stage_github import STAGE_NAME as GITHUB_STAGE
from itinerarywatch_setup.stage_github import _actions_enabled
from itinerarywatch_setup.undo import forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "actions"
ACTIONS_STEP = "teardown-actions"


@dataclass(frozen=True)
class ActionsStep:
    """`actions`: switch Actions off on the fork (docs/setup.md 9.1)."""

    name: str = STEP_NAME
    summary: str = "Switch Actions off on the fork."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                "Read the fork from the clone's origin and gh; refuse the upstream or a repository"
                " that is not a fork."
            ),
            "Switch the fork's Actions off, unless they are already off.",
            "Remove the github stage's record from the saved file.",
        ]

    def run(self, context: Context) -> None:
        """Switch Actions off on the fork, then forget the `github` stage's record.

        Raises:
            CheckRefused: The account guard refused, or the clone's origin is not a fork.
            ProviderRefused: GitHub refused.
        """
        guard(context)
        fork = read_fork(context)
        gh = context.providers.gh
        if _actions_enabled(gh, fork):
            gh.api(
                f"repos/{fork.full_name}/actions/permissions",
                method="PUT",
                body={"enabled": False},
                step=ACTIONS_STEP,
            )
            context.out.line(f"Switched Actions off for {fork.full_name}.")
        else:
            context.out.line(f"Actions are already off for {fork.full_name}.")
        forget_stage(context, GITHUB_STAGE)

    def state(self, context: Context) -> StageReport:
        """Say whether the fork's Actions are off, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        fork = read_fork(context)
        on = _actions_enabled(context.providers.gh, fork)
        return report(self.name, f"Actions are on for {fork.full_name}." if on else None)


STEP = ActionsStep()
