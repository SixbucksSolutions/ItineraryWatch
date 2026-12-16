"""The teardown's `check` step: the AWS account and the Cloudflare token, before any delete.

RFC 2119 keywords; the capitals are load-bearing. D223 (4), within D168, D192 and D223 (1):

- **It is the teardown's first step, and changes nothing**: it mints no token, deletes nothing
  and switches nothing off. It is **not** `setup`'s `check` stage (`stages.CheckStage`), which
  looks for the tools and runs every stage's own check; this step is only the teardown's, and
  `setup` never runs it.
- **It runs the account guard first** (`undo.guard`, D168): with no AWS account recorded, or
  another one signed in, the teardown is refused whole (D192) and **the owner's Cloudflare token
  has not been asked for**.
- **Then it asks for the owner's Cloudflare token and verifies it**, through the run's one
  `CloudflareSession` (`session_for`): its account is read, the token checked there and compared
  with the recorded account (D221, D223 (1)). **A wrong token stops the teardown here**, with
  nothing deleted or switched off, instead of at the `dns-and-worker` step half-way through. The
  session is the one the later steps share, and the Cloudflare client holds the token once, so
  the prompt is shown once in a run and the account is read once.
- **`--dry-run` asks for nothing**: the frame calls no step's `run` then, and `plan` calls no
  provider.
- **It says only what it checked**: with no Cloudflare account recorded, as after a complete
  teardown, there is none to compare the token's with (D223, 1), and the line it ends with says so.
- **Every later step keeps its own guard** (D168): the profile's sign-in MAY change or expire while
  a teardown runs.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import ACCOUNT_ID_KEY, STAGE_RECORD, session_for
from itinerarywatch_setup.providers import CLOUDFLARE_OWNER_TOKEN
from itinerarywatch_setup.undo import guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "check"
# What `run` says once both passed. A teardown run again MAY follow one that deleted, so each speaks
# of this run only.
PASSED = (
    "Checked the AWS account and the Cloudflare token: each is for the account the saved file"
    " records. This run has deleted nothing yet."
)
PASSED_WITH_NO_ACCOUNT = (
    "Checked the AWS account, which is the one the saved file records, and the Cloudflare token,"
    " which is active; the saved file records no Cloudflare account to compare the token's with."
    " This run has deleted nothing yet."
)


@dataclass
class CheckStep:
    """`check`: the AWS account guard, then the Cloudflare token asked for and verified."""

    name: str = STEP_NAME
    summary: str = "Check the AWS account and the Cloudflare token; change nothing."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing and asking for nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                "Ask for a Cloudflare token from the dashboard,"
                f" {CLOUDFLARE_OWNER_TOKEN}, and check that it is active and for the account the"
                " saved file records, if it records one, so that a wrong one stops the teardown"
                " before anything is deleted."
            ),
            "Delete and change nothing.",
        ]

    def run(self, context: Context) -> None:
        """Check the AWS account, then the Cloudflare token, and say that both passed.

        Raises:
            CheckRefused: The account guard refused, or the token is not the one to use.
            ProviderRefused: AWS or Cloudflare refused.
        """
        guard(context)
        session_for(context).account_id()
        recorded = context.saved.stages.get(STAGE_RECORD, {}).get(ACCOUNT_ID_KEY)
        context.out.line(PASSED if recorded else PASSED_WITH_NO_ACCOUNT)

    def state(self, context: Context) -> StageReport:
        """Say whether the account guard passes: the step leaves nothing behind to read."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        return report(self.name, None)


STEP = CheckStep()
