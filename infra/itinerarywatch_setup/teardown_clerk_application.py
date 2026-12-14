"""The teardown's last step: the Clerk application the `clerk` stage recorded.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.10, 1 as a call, E0.10-T03-S02,
within D180, D182, D184 and D188:

- **The application is exactly the one the `clerk` stage recorded**, found by its recorded id in
  `apps list`; **one it did not record is never deleted**, whatever its name, and with none
  recorded nothing is deleted.
- **It is deleted through the pinned CLI**, `clerk api --platform -X DELETE` on the Platform API's
  application (docs/research/clerk-setup.md, step 9), with `--app` (D180); its users and its
  invitation go with it.
- **No Clerk id is printed** (D184, 4): the application is named by its name.
- **It runs after the account guard** (D168), and **is idempotent**: an application no longer
  listed is gone, and so is one whose delete Clerk refuses but that is then no longer listed,
  such as one deleted in between. **Once it is gone, the `clerk` stage's record
  is removed** (D176), since the stage refuses a recorded application that is gone (D188).
- **Its last line says that the saved file keeps the AWS account's id** (D190, 2), and that it is
  moved aside to set the domain up in another account.

Clerk's Platform API specification, `platform/beta.yml`
(https://github.com/clerk/openapi-specs/blob/main/platform/beta.yml), `PlatformDeleteApplication`:
`DELETE /platform/applications/{applicationID}`, answering 200 with `PlatformDeletedObjectResponse`
(`deleted`, `object`, `id`), or 404 with `ClerkErrors`. The `clerk api` arguments are the api
command's README's (clerk/cli at 6bb1add): the path, `--platform`, `--app`, `-X` and `--yes`.
"""

import json
from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.errors import ProviderRefused
from itinerarywatch_setup.providers import CLERK
from itinerarywatch_setup.stage_clerk import RECORD_APP_ID, find_recorded, list_applications
from itinerarywatch_setup.stage_clerk import STAGE_NAME as CLERK_STAGE
from itinerarywatch_setup.undo import clerk_call, forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "clerk-application"
CLERK_APPLICATION_STEP = "teardown-clerk-application"


def kept_account_line(context: Context) -> str:
    """Return the teardown's last line: the saved file keeps the account's id (D190, 2)."""
    return (
        f"The saved file {context.saved_path} keeps the AWS account's id, so the teardown can run"
        f" again; {context.values.domain} can be set up again only in that account. To set it up"
        " in another account, move that file aside first."
    )


def recorded_application(context: Context) -> str | None:
    """Return the application's id the `clerk` stage recorded, or `None`; it is never printed."""
    app_id = context.saved.stages.get(CLERK_STAGE, {}).get(RECORD_APP_ID)
    return app_id if isinstance(app_id, str) and app_id else None


def delete_args(app_id: str) -> list[str]:
    """Return `clerk api`'s arguments for the application's delete on the Platform API."""
    path = f"/v1/platform/applications/{app_id}"
    return ["api", path, "--platform", "--app", app_id, "-X", "DELETE", "--yes"]


def delete_application(context: Context, app_id: str) -> bool:
    """Delete the application `app_id` through the pinned CLI; say whether it was there.

    A delete Clerk refuses is read again: an application no longer listed is gone.

    Raises:
        WaitingOnOwner: The CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused, or its answer does not say the application was deleted.
    """
    try:
        result = clerk_call(context, delete_args(app_id), step=CLERK_APPLICATION_STEP)
    except ProviderRefused:
        listed = list_applications(context, step=CLERK_APPLICATION_STEP)
        if find_recorded(listed, app_id) is None:
            return False
        raise
    try:
        answer = json.loads(result.stdout)
    except json.JSONDecodeError:
        # Its output is never repeated: an answer MAY hold what MUST NOT be shown.
        message = "Its output for the application's delete is not JSON."
        raise ProviderRefused(CLERK, CLERK_APPLICATION_STEP, message) from None
    if not isinstance(answer, dict) or answer.get("deleted") is not True:
        message = "Its answer to the application's delete does not say it was deleted."
        raise ProviderRefused(CLERK, CLERK_APPLICATION_STEP, message)
    return True


@dataclass
class ClerkApplicationStep:
    """`clerk-application`: delete the recorded Clerk application, and no other."""

    name: str = STEP_NAME
    summary: str = "Delete the Clerk application."

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling nothing."""
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                "Delete the Clerk application the clerk stage recorded, if it is still listed,"
                " through npx --yes clerk@<pinned version>; never one it did not record."
            ),
            "Remove the clerk stage's record from the saved file.",
        ]

    def run(self, context: Context) -> None:
        """Delete the recorded application, then forget the `clerk` stage's record.

        Raises:
            CheckRefused: The account guard refused.
            WaitingOnOwner: Clerk's CLI is not signed in.
            ProviderRefused: Clerk refused.
        """
        guard(context)
        app_id = recorded_application(context)
        if app_id is None:
            context.out.line("No Clerk application is recorded, so none is deleted.")
        else:
            app = find_recorded(list_applications(context, step=CLERK_APPLICATION_STEP), app_id)
            if app is None or not delete_application(context, app_id):
                context.out.line("The recorded Clerk application is already gone.")
            else:
                context.out.line(f"Deleted the Clerk application {app.name}.")
        forget_stage(context, CLERK_STAGE)
        context.out.line(kept_account_line(context))

    def state(self, context: Context) -> StageReport:
        """Say whether the recorded application is gone, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        app_id = recorded_application(context)
        if app_id is None:
            return report(self.name, None)
        app = find_recorded(list_applications(context, step=CLERK_APPLICATION_STEP), app_id)
        return report(
            self.name, None if app is None else f"The Clerk application {app.name} is still there."
        )


STEP = ClerkApplicationStep()
