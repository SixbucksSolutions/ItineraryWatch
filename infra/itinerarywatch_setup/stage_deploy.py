"""The `deploy` stage: the variable, the deploy, SES's records, the checks and the first admin.

RFC 2119 keywords; the capitals are load-bearing. E0.10-T03-S01, after docs/epics/v0.10.md ("The
stages", 7) and docs/setup.md 6.2, 8.3 to 8.6, in this order:

1. **`ITINERARYWATCH_INSTANCE` is built from the derived values**, the 17 keys and `webWorkerName`
   (D177), **and checked by `parse_instance`, the function `instance_from_environment` wraps,
   before anything is set** (`derive.derive_instance`). It is set once, with
   `stage_github.set_instance_variable` (D187), and not at all when GitHub already holds it.
2. **`deploy.yml` is started with `workflow_dispatch` on `main`** and watched to its end. **A run
   started for the same variable that is still going, or that succeeded, is taken up**, never
   started again; one that failed stops the stage with its words, and the next run starts anew.
3. **SES's three DKIM records**, the app stack's `DkimRecord<n>Name` and `DkimRecord<n>Value`
   outputs (docs/setup.md 6.2), **and `_dmarc` only when the zone has none** (D184, 1,
   `dns.ensure_dmarc`), are written through the DNS writer, so that each carries the instance's
   mark and `teardown` removes it. SES's domain identity is then waited on.
4. **The API answers 401 and the web app 200**, each waited on with a limit, over the plain HTTP
   client, which follows no redirect and holds no credential. The web app's 200 records
   `web_worker_deployed` (D179, 5; D186).
5. **Clerk's invitation to `admin_email`**, with the public metadata `{"admin": true}` and the web
   app as its redirect (D165), through the pinned CLI (D182), its body on standard input. **It is
   not sent again** once the record says it was sent, or Clerk holds one pending or accepted for
   the address, or a user with the address.

- **Every write is preceded by the account guard** (D168): `stage_ses.guarded_account`, the `aws`
  stage's own, before the variable is set, since the DKIM records are read from that account.
- **A wait past its limit exits 4 with the step** (`WaitingOnWorld`), and the next run takes up
  from there.
- **No Clerk id and no email address is printed** (D92, D184, 4); `npx`'s `npm notice` lines are
  dropped, as `providers.clerk_failure` drops them.

The providers' documentation, for each call used (read 2026-12-13):

- A repository variable, `GET repos/{owner}/{repo}/actions/variables/{name}`, answering `name` and
  `value`: https://docs.github.com/en/rest/actions/variables
- A workflow dispatch, `POST repos/{owner}/{repo}/actions/workflows/{workflow_id}/dispatches` with
  `ref`, answering 200 with `workflow_run_id`, `run_url` and `html_url`; a workflow run, `GET
  .../actions/runs/{run_id}` with `status` and `conclusion`; and its jobs, `GET
  .../actions/runs/{run_id}/jobs` with each job's and step's `name` and `conclusion`:
  https://docs.github.com/en/rest/actions/workflows and
  https://docs.github.com/en/rest/actions/workflow-runs and
  https://docs.github.com/en/rest/actions/workflow-jobs
- A stack's outputs, `DescribeStacks`:
  https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DescribeStacks.html
- A domain identity's `VerifiedForSendingStatus` and `DkimAttributes.Status`, `GetEmailIdentity`:
  https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html
- Clerk's Backend API through `clerk api <path> --app <app> --instance prod`, which uses the
  instance's secret key itself, with `-X`, `--yes` and a body on standard input (clerk/cli at
  6bb1add, `commands/api/README.md`); `GET /invitations`, a plain list of at most 500 that are not
  revoked, each with `email_address` and `status`; `POST /invitations` with `email_address`,
  `public_metadata` and `redirect_url`; and `GET /users`, a plain list, each with
  `email_addresses[].email_address` (Clerk's Backend API specification, `bapi/2026-08-20.yml` at
  `b6cf4ee`, `ListInvitations`, `CreateInvitation` and `GetUserList`).
"""

import hashlib
import json
from dataclasses import dataclass
from typing import TYPE_CHECKING, cast

import httpx
from botocore.exceptions import ClientError

from itinerarywatch_infra.config import INSTANCE_VARIABLE
from itinerarywatch_setup import stage_clerk
from itinerarywatch_setup.derive import DerivedValues, derive_instance
from itinerarywatch_setup.dns import ensure_dmarc
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnWorld
from itinerarywatch_setup.fork import read_fork
from itinerarywatch_setup.providers import CLERK, GITHUB
from itinerarywatch_setup.stage_aws import APP_STACK_NAME
from itinerarywatch_setup.stage_cloudflare import WEB_WORKER_DEPLOYED
from itinerarywatch_setup.stage_github import DEPLOY_WORKFLOW_PATH, set_instance_variable
from itinerarywatch_setup.stage_ses import (
    AWS,
    aws_refusals,
    error_code,
    guarded_account,
    read_identity,
)
from itinerarywatch_setup.stages import StageReport, StageState

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping

    from itinerarywatch_setup.fork import Fork
    from itinerarywatch_setup.providers import CommandResult
    from itinerarywatch_setup.stages import Context

STAGE_NAME = "deploy"
# The steps a refusal or a wait names.
STEP_VARIABLE = "deploy-variable"
STEP_RUN = "deploy-run"
STEP_DKIM = "deploy-dkim"
STEP_DMARC = "deploy-dmarc"
STEP_SES_DOMAIN = "deploy-ses-domain"
STEP_API = "deploy-api"
STEP_WEB = "deploy-web"
STEP_INVITATION = "deploy-invitation"
# The record's keys: ids, hashes and flags, never a secret, an address or a Clerk id.
RECORD_VARIABLE_SHA256 = "instance_variable_sha256"
RECORD_RUN_ID = "run_id"
RECORD_RUN_SHA256 = "run_instance_sha256"
RECORD_RUN_SUCCEEDED = "run_succeeded"
RECORD_INVITATION_SENT = "invitation_sent"
RECORD_ADMIN_USER_EXISTED = "admin_user_existed"
RECORD_WEB_WORKER_DEPLOYED = WEB_WORKER_DEPLOYED
# The workflow and the branch a dispatch names (D50): only `main` deploys.
DEPLOY_WORKFLOW_FILE = DEPLOY_WORKFLOW_PATH.rsplit("/", 1)[-1]
DEPLOY_BRANCH = "main"
# The DMARC policy docs/setup.md 6.2 gives, with no `rua` tag, which would publish an address.
DMARC_POLICY = "v=DMARC1; p=none"
# The app stack's DKIM outputs (infra/itinerarywatch_infra/app_stack.py, `DKIM_RECORDS`).
DKIM_RECORDS = 3
DKIM_NAME_OUTPUT = "DkimRecord{number}Name"
DKIM_VALUE_OUTPUT = "DkimRecord{number}Value"
# The waits, each in seconds: the deploy's two jobs time out after 30 and 10 minutes.
RUN_POLL_SECONDS = 20.0
RUN_LIMIT_SECONDS = 45 * 60
SES_POLL_SECONDS = 30.0
SES_LIMIT_SECONDS = 30 * 60
HTTP_POLL_SECONDS = 15.0
HTTP_LIMIT_SECONDS = 10 * 60
# The answers the checks wait for (docs/setup.md 8.4): the API refuses a call with no token, and
# the web app serves its home page.
API_PATH = "/watches"
API_STATUS = 401
WEB_STATUS = 200
# GitHub's run states (https://docs.github.com/en/rest/actions/workflow-runs).
_COMPLETED = "completed"
_SUCCESS = "success"
_NOT_FOUND = "HTTP 404"
# SES's DKIM states (`DkimAttributes.Status`).
_DKIM_SUCCESS = "SUCCESS"
_DKIM_FAILED = "FAILED"
# Clerk's invitation states that mean the address needs no other one.
_INVITATION_HELD = ("pending", "accepted")
_PRODUCTION = ("--instance", "prod")
# `GET /users` answers 10 by default and 500 at most; a new application holds a few.
_USERS_PATH = "/users?limit=500"


def instance_sha256(instance: Mapping[str, object]) -> str:
    """Return the SHA-256 of the instance's variable, its keys sorted, as the record holds it."""
    return hashlib.sha256(json.dumps(instance, sort_keys=True).encode()).hexdigest()


# ---- The values -------------------------------------------------------------------------------


def _recorded(context: Context, stage: str, key: str) -> str | None:
    value = context.saved.stages.get(stage, {}).get(key)
    return value if isinstance(value, str) and value else None


def derived_values(context: Context, fork: Fork) -> DerivedValues:
    """Return what the earlier stages found or made, as `derive.DerivedValues`.

    The fork's three keys are read again (`fork.read_fork`) and MUST equal the `github` stage's
    record, since the deploy role trusts that fork (D179, 1).

    Raises:
        CheckRefused: A stage has not recorded what it makes, or the fork is not the recorded one.
    """
    wanted = {
        "cloudflare": ("zone_id",),
        "aws": ("api_certificate_id",),
        "github": ("github_repository", "github_owner_id", "github_repository_id"),
        "clerk": ("frontend_api_origin", "public_key_pem"),
    }
    missing = sorted(
        stage
        for stage, keys in wanted.items()
        if any(_recorded(context, stage, key) is None for key in keys)
    )
    if missing:
        stages = ", ".join(missing)
        message = (
            f"These stages have not recorded what the deploy needs: {stages}. Run"
            " `itinerarywatch setup` to run every stage in order, then run this stage again."
        )
        raise CheckRefused(message)
    recorded_fork = (
        _recorded(context, "github", "github_repository"),
        _recorded(context, "github", "github_owner_id"),
        _recorded(context, "github", "github_repository_id"),
    )
    if recorded_fork != (fork.full_name, fork.owner_id, fork.repository_id):
        message = (
            f"The clone's origin is {fork.full_name}, which is not the fork the github stage"
            " recorded. Run the command from infra/ of the fork's clone, or run"
            " `itinerarywatch setup github` again, then run this stage again."
        )
        raise CheckRefused(message)
    return DerivedValues(
        github_repository=fork.full_name,
        github_owner_id=fork.owner_id,
        github_repository_id=fork.repository_id,
        cloudflare_zone_id=str(_recorded(context, "cloudflare", "zone_id")),
        api_certificate_id=str(_recorded(context, "aws", "api_certificate_id")),
        clerk_frontend_api_origin=str(_recorded(context, "clerk", "frontend_api_origin")),
        clerk_public_key=str(_recorded(context, "clerk", "public_key_pem")),
    )


# ---- GitHub: the variable and the run ---------------------------------------------------------


def _mapping(answer: object, step: str, what: str) -> dict[str, object]:
    if not isinstance(answer, dict):
        message = f"Its answer for {what} is not a JSON object."
        raise ProviderRefused(GITHUB, step, message)
    return cast("dict[str, object]", answer)


def _variable_holds(context: Context, fork: Fork, instance: Mapping[str, object]) -> bool:
    """Say whether GitHub's `ITINERARYWATCH_INSTANCE` already holds `instance`, as JSON."""
    path = f"repos/{fork.full_name}/actions/variables/{INSTANCE_VARIABLE}"
    try:
        answer = context.providers.gh.api(path, step=STEP_VARIABLE)
    except ProviderRefused as refusal:
        if _NOT_FOUND in refusal.words:
            return False
        raise
    value = _mapping(answer, STEP_VARIABLE, "the variable").get("value")
    if not isinstance(value, str):
        return False
    try:
        return cast("object", json.loads(value)) == dict(instance)
    except json.JSONDecodeError:
        return False


@dataclass(frozen=True)
class Run:
    """A run of `deploy.yml`, as GitHub gives it.

    Attributes:
        run_id: Its id.
        status: `queued`, `in_progress`, `completed` and the like.
        conclusion: `success`, `failure` and the like, once it is completed, else `None`.
        html_url: Its page.
    """

    run_id: int
    status: str
    conclusion: str | None
    html_url: str


def read_run(context: Context, fork: Fork, run_id: int) -> Run:
    """Read the run `run_id` of the fork.

    Raises:
        ProviderRefused: GitHub refused, or its answer lacks the run's `status`.
    """
    answer = _mapping(
        context.providers.gh.api(f"repos/{fork.full_name}/actions/runs/{run_id}", step=STEP_RUN),
        STEP_RUN,
        "the deploy's run",
    )
    status = answer.get("status")
    if not isinstance(status, str):
        message = "Its answer for the deploy's run lacks `status`."
        raise ProviderRefused(GITHUB, STEP_RUN, message)
    conclusion = answer.get("conclusion")
    html_url = answer.get("html_url")
    return Run(
        run_id,
        status,
        conclusion if isinstance(conclusion, str) else None,
        html_url if isinstance(html_url, str) else f"the run {run_id}",
    )


def _failed_steps(context: Context, fork: Fork, run: Run) -> str:
    # Each job and step that did not succeed, by name, as GitHub lists them; a run with no such
    # step, as one cancelled before it started, names none.
    answer = _mapping(
        context.providers.gh.api(
            f"repos/{fork.full_name}/actions/runs/{run.run_id}/jobs", step=STEP_RUN
        ),
        STEP_RUN,
        "the deploy's jobs",
    )
    failed: list[str] = []
    jobs = answer.get("jobs")
    for job in jobs if isinstance(jobs, list) else []:
        if not isinstance(job, dict) or job.get("conclusion") in {_SUCCESS, "skipped", None}:
            continue
        steps = job.get("steps")
        names = [
            str(step.get("name"))
            for step in (steps if isinstance(steps, list) else [])
            if isinstance(step, dict) and step.get("conclusion") not in {_SUCCESS, "skipped", None}
        ]
        where = f" at the step {', '.join(names)}" if names else ""
        failed.append(f"the job {job.get('name')} ended {job.get('conclusion')}{where}")
    return f": {'; '.join(failed)}" if failed else ""


def _dispatch(context: Context, fork: Fork) -> int:
    """Start `deploy.yml` on `main` and return the run's id.

    Raises:
        ProviderRefused: GitHub refused, or gave no run's id.
    """
    path = f"repos/{fork.full_name}/actions/workflows/{DEPLOY_WORKFLOW_FILE}/dispatches"
    answer = context.providers.gh.api(
        path, method="POST", body={"ref": DEPLOY_BRANCH}, step=STEP_RUN
    )
    run_id = answer.get("workflow_run_id") if isinstance(answer, dict) else None
    if not isinstance(run_id, int):
        message = "Its answer to the workflow dispatch holds no workflow_run_id."
        raise ProviderRefused(GITHUB, STEP_RUN, message)
    html_url = answer.get("html_url") if isinstance(answer, dict) else None
    where = html_url if isinstance(html_url, str) else f"the run {run_id}"
    context.out.line(f"Started the deploy on {DEPLOY_BRANCH}: {where}.")
    return run_id


def _watch(context: Context, fork: Fork, run_id: int) -> None:
    """Read the run until it is completed, up to the limit; return once it succeeded.

    Raises:
        WaitingOnWorld: It is not completed within the limit.
        ProviderRefused: It completed, and did not succeed.
    """
    start = context.monotonic()
    while True:
        run = read_run(context, fork, run_id)
        if run.status == _COMPLETED:
            if run.conclusion == _SUCCESS:
                context.out.line(f"The deploy succeeded: {run.html_url}.")
                return
            words = (
                f"The deploy run {run.html_url} ended {run.conclusion}"
                f"{_failed_steps(context, fork, run)}."
            )
            raise ProviderRefused(GITHUB, STEP_RUN, words)
        if context.monotonic() - start >= RUN_LIMIT_SECONDS:
            message = (
                f"The deploy run {run.html_url} is still {run.status} after"
                f" {RUN_LIMIT_SECONDS // 60} minutes. Run the command again to watch it on;"
                " it is not started a second time."
            )
            raise WaitingOnWorld(STEP_RUN, message)
        context.sleep(RUN_POLL_SECONDS)


def _deploy_run(context: Context, fork: Fork, sha256: str) -> None:
    """Take up the recorded run for this variable, or start one, and watch it to its end."""
    record = context.record(STAGE_NAME)
    run_id = record.get(RECORD_RUN_ID)
    same = isinstance(run_id, int) and record.get(RECORD_RUN_SHA256) == sha256
    if same and record.get(RECORD_RUN_SUCCEEDED) is True:
        context.out.line("The deploy already succeeded for this variable; it is not started again.")
        return
    if same and isinstance(run_id, int):
        run = read_run(context, fork, run_id)
        if run.status != _COMPLETED or run.conclusion == _SUCCESS:
            context.out.line(f"Taking up the deploy run already started: {run.html_url}.")
        else:
            run_id = None
    else:
        run_id = None
    if run_id is None:
        run_id = _dispatch(context, fork)
        record[RECORD_RUN_ID] = run_id
        record[RECORD_RUN_SHA256] = sha256
        record[RECORD_RUN_SUCCEEDED] = False
        context.save()
    _watch(context, fork, run_id)
    record[RECORD_RUN_SUCCEEDED] = True
    context.save()


# ---- SES's records ----------------------------------------------------------------------------


def dkim_records(context: Context) -> list[tuple[str, str]]:
    """Return SES's three DKIM CNAMEs, each a name and a target, from the app stack's outputs.

    Raises:
        ProviderRefused: AWS refused, or the stack or an output is missing.
    """
    with aws_refusals(STEP_DKIM):
        try:
            answer = context.providers.aws.cloudformation().describe_stacks(
                StackName=APP_STACK_NAME
            )
        except ClientError as error:
            if error_code(error) != "ValidationError":
                raise
            stacks = []
        else:
            stacks = answer.get("Stacks", [])
    if not stacks:
        message = f"The stack {APP_STACK_NAME} does not exist, though the deploy succeeded."
        raise ProviderRefused(AWS, STEP_DKIM, message)
    outputs = {
        output.get("OutputKey", ""): output.get("OutputValue", "")
        for output in stacks[0].get("Outputs", [])
    }
    records: list[tuple[str, str]] = []
    for number in range(1, DKIM_RECORDS + 1):
        keys = (DKIM_NAME_OUTPUT.format(number=number), DKIM_VALUE_OUTPUT.format(number=number))
        name, value = (outputs.get(key, "") for key in keys)
        if not name or not value:
            message = f"The stack {APP_STACK_NAME} has no output {keys[0]} and {keys[1]}."
            raise ProviderRefused(AWS, STEP_DKIM, message)
        records.append((name.rstrip("."), value.rstrip(".")))
    return records


def _wait_for_ses_domain(context: Context) -> None:
    """Read the domain's identity until SES has verified it and its DKIM, up to the limit.

    Raises:
        WaitingOnWorld: It is not verified within the limit.
        ProviderRefused: SES refused, has no such identity, or says DKIM failed.
    """
    domain = context.values.domain
    sesv2 = context.providers.aws.sesv2()
    start = context.monotonic()
    while True:
        with aws_refusals(STEP_SES_DOMAIN):
            identity = read_identity(sesv2, domain)
        if identity is None:
            message = f"SES holds no identity for {domain}, though the deploy succeeded."
            raise ProviderRefused(AWS, STEP_SES_DOMAIN, message)
        dkim = identity.get("DkimAttributes", {}).get("Status", "")
        if identity.get("VerifiedForSendingStatus") is True and dkim == _DKIM_SUCCESS:
            context.out.line(f"SES has verified {domain}.")
            return
        if dkim == _DKIM_FAILED:
            message = (
                f"SES's DKIM status for {domain} is {_DKIM_FAILED}: a DKIM record is wrong or"
                " proxied (docs/setup.md 6.2)."
            )
            raise ProviderRefused(AWS, STEP_SES_DOMAIN, message)
        if context.monotonic() - start >= SES_LIMIT_SECONDS:
            message = (
                f"SES has not verified {domain} within {SES_LIMIT_SECONDS // 60} minutes; its DKIM"
                f" status is {dkim or 'not given'}. It can take up to 72 hours. Run the command"
                " again later."
            )
            raise WaitingOnWorld(STEP_SES_DOMAIN, message)
        context.sleep(SES_POLL_SECONDS)


# ---- The API and the web app ------------------------------------------------------------------


def _probe(context: Context, url: str) -> str | int:
    """Return `url`'s status, or the name of the failure that kept it from answering."""
    try:
        return context.providers.http.get(url).status_code
    except httpx.HTTPError as error:
        return type(error).__name__


def _wait_for_status(context: Context, url: str, wanted: int, step: str) -> None:
    """GET `url` until it answers `wanted`, up to the limit.

    Raises:
        WaitingOnWorld: It has not answered `wanted` within the limit.
    """
    start = context.monotonic()
    while True:
        got = _probe(context, url)
        if got == wanted:
            context.out.line(f"The address {url} answers {wanted}.")
            return
        if context.monotonic() - start >= HTTP_LIMIT_SECONDS:
            last = f"HTTP {got}" if isinstance(got, int) else f"no answer ({got})"
            message = (
                f"The address {url} has not answered {wanted} within"
                f" {HTTP_LIMIT_SECONDS // 60} minutes; its last was {last}. A new domain MAY take"
                " some minutes; run the command again later."
            )
            raise WaitingOnWorld(step, message)
        context.sleep(HTTP_POLL_SECONDS)


def api_url(context: Context) -> str:
    """Return the URL the API's check reads: a path that needs a token (docs/setup.md 8.4)."""
    return f"https://{context.values.api_subdomain}.{context.values.domain}{API_PATH}"


def web_url(context: Context) -> str:
    """Return the web app's address, which is also the invitation's redirect."""
    return f"https://{context.values.domain}"


# ---- Clerk's invitation -----------------------------------------------------------------------


def _clerk_list(context: Context, app_id: str, path: str, what: str) -> list[object]:
    call: Callable[..., CommandResult] = stage_clerk._call  # noqa: SLF001 - The clerk stage's own.
    result = call(
        context, ["api", path, "--app", app_id, *_PRODUCTION, "--include"], step=STEP_INVITATION
    )
    try:
        answer = cast("object", json.loads(result.stdout))
    except json.JSONDecodeError:
        message = f"Its output for {what} is not JSON."
        raise ProviderRefused(CLERK, STEP_INVITATION, message) from None
    if not isinstance(answer, list):
        message = f"Its answer for {what} is not a JSON list."
        raise ProviderRefused(CLERK, STEP_INVITATION, message)
    return cast("list[object]", answer)


def _held_invitation(context: Context, app_id: str, address: str) -> str | None:
    # The status of an invitation to `address` that needs no other one, or `None`.
    for invitation in _clerk_list(context, app_id, "/invitations", "the invitations"):
        if not isinstance(invitation, dict):
            continue
        given = invitation.get("email_address")
        status = invitation.get("status")
        if isinstance(given, str) and given.lower() == address and status in _INVITATION_HELD:
            return str(status)
    return None


def _user_exists(context: Context, app_id: str, address: str) -> bool:
    # The address is never put in the command line: the list is read whole and matched here.
    for user in _clerk_list(context, app_id, _USERS_PATH, "the users"):
        addresses = user.get("email_addresses") if isinstance(user, dict) else None
        for entry in addresses if isinstance(addresses, list) else []:
            given = entry.get("email_address") if isinstance(entry, dict) else None
            if isinstance(given, str) and given.lower() == address:
                return True
    return False


def _invite(context: Context) -> None:
    """Invite `admin_email` as an admin, unless Clerk already holds an invitation or a user.

    Raises:
        CheckRefused: The `clerk` stage has recorded no application.
        WaitingOnOwner: Clerk's CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused.
    """
    record = context.record(STAGE_NAME)
    if record.get(RECORD_INVITATION_SENT) is True or record.get(RECORD_ADMIN_USER_EXISTED) is True:
        context.out.line("The first admin's invitation was already sent; it is not sent again.")
        return
    app_id = _recorded(context, "clerk", stage_clerk.RECORD_APP_ID)
    if app_id is None:
        message = (
            "The clerk stage has not recorded its application. Run `itinerarywatch setup clerk`"
            " first, then run this stage again."
        )
        raise CheckRefused(message)
    address = context.values.admin_email
    held = _held_invitation(context, app_id, address)
    if held is not None:
        record[RECORD_INVITATION_SENT] = True
        context.save()
        context.out.line(
            f"Clerk already holds an invitation to the admin's address that is {held}; no other"
            " is sent."
        )
        return
    if _user_exists(context, app_id, address):
        record[RECORD_ADMIN_USER_EXISTED] = True
        context.save()
        context.out.line(
            "Clerk already holds a user with the admin's address, so no invitation is sent. If it"
            ' is not an admin yet, set its public metadata to {"admin": true} in Clerk\'s'
            " dashboard, as docs/setup.md 5.6 says."
        )
        return
    body = {
        "email_address": address,
        "public_metadata": {"admin": True},
        "redirect_url": web_url(context),
    }
    call: Callable[..., CommandResult] = stage_clerk._call  # noqa: SLF001 - The clerk stage's own.
    call(
        context,
        ["api", "/invitations", "--app", app_id, *_PRODUCTION, "-X", "POST", "--yes", "--include"],
        step=STEP_INVITATION,
        stdin=json.dumps(body),
    )
    record[RECORD_INVITATION_SENT] = True
    context.save()
    context.out.line(
        "Clerk has sent the admin's address an invitation, as an admin, which leads to"
        f" {web_url(context)}. Accept it, and sign up with a password."
    )


# ---- The stage --------------------------------------------------------------------------------


class DeployStage:
    """`deploy` (docs/epics/v0.10.md, "The stages", 7)."""

    name: str = STAGE_NAME
    summary: str = "Set the instance's variable, run the deploy, and invite the first admin."
    description: str = (
        "Build ITINERARYWATCH_INSTANCE from what the other stages derived, check it as the deploy"
        " will, and set it on the fork once.\n"
        "Start deploy.yml on main with workflow_dispatch and watch it to its end; run again, it"
        " takes up a run already started for the same variable.\n"
        "Write SES's three DKIM records, and _dmarc if the zone has none, through the DNS writer,"
        " and wait for SES to verify the domain.\n"
        "Wait for the API to answer 401 and the web app 200.\n"
        "Invite admin_email through Clerk as the first admin, once.\n"
        "It needs every other stage done, and acts only as the AWS account the aws stage recorded."
    )

    def check(self, context: Context) -> None:
        """Pass: the other stages' checks cover the sign-ins and the accounts it uses.

        A first run's check runs before any stage has recorded anything, so nothing here MAY
        depend on a record (`stages.Stage.check`).
        """

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        domain = context.values.domain
        return [
            "Check that AWS signs in to the account the aws stage recorded.",
            (
                f"Build {INSTANCE_VARIABLE} from the values the other stages recorded, check it,"
                " and set it on the fork once, unless it already holds it."
            ),
            (
                f"Start {DEPLOY_WORKFLOW_FILE} on {DEPLOY_BRANCH} with workflow_dispatch, or take"
                f" up the run already started for it, and watch it for up to"
                f" {RUN_LIMIT_SECONDS // 60} minutes."
            ),
            (
                f"Write SES's three DKIM records from the stack {APP_STACK_NAME}'s outputs, and"
                f" _dmarc.{domain} as {DMARC_POLICY!r} only if the zone has no DMARC policy."
            ),
            f"Wait up to {SES_LIMIT_SECONDS // 60} minutes for SES to verify {domain}.",
            (
                f"Wait up to {HTTP_LIMIT_SECONDS // 60} minutes each for {api_url(context)} to"
                f" answer {API_STATUS} and {web_url(context)} to answer {WEB_STATUS}."
            ),
            (
                "Invite admin_email through Clerk as an admin, redirected to"
                f" {web_url(context)}, unless Clerk already holds an invitation or a user for it."
            ),
        ]

    def run(self, context: Context) -> None:
        """Do the stage, in the epic's order; each step finds what an earlier run did.

        Raises:
            CheckRefused: The account guard refused, a stage has not recorded a value, or the
                derived variable fails the instance's check.
            WaitingOnWorld: A wait passed its limit.
            WaitingOnOwner: The zone's `_dmarc` needs the owner, or Clerk's CLI is not signed in.
            ProviderRefused: A provider refused, or the deploy failed.
        """
        guarded_account(context)
        fork = read_fork(context)
        instance = derive_instance(context.values, derived_values(context, fork))
        context.out.line(f"{INSTANCE_VARIABLE} passes the instance's check.")
        sha256 = instance_sha256(instance)
        record = context.record(STAGE_NAME)
        if _variable_holds(context, fork, instance):
            context.out.line(f"The repository variable {INSTANCE_VARIABLE} already holds it.")
        else:
            set_instance_variable(context, fork, instance)
        record[RECORD_VARIABLE_SHA256] = sha256
        context.save()
        _deploy_run(context, fork, sha256)
        for name, value in dkim_records(context):
            context.dns().ensure_record(name, "CNAME", value, step=STEP_DKIM)
            context.out.line(f"SES's DKIM record {name} is in the zone.")
        ensure_dmarc(context, f"_dmarc.{context.values.domain}", DMARC_POLICY, step=STEP_DMARC)
        _wait_for_ses_domain(context)
        _wait_for_status(context, api_url(context), API_STATUS, STEP_API)
        _wait_for_status(context, web_url(context), WEB_STATUS, STEP_WEB)
        record[RECORD_WEB_WORKER_DEPLOYED] = True
        context.save()
        _invite(context)

    def state(self, context: Context) -> StageReport:
        """Say whether the stage is done, by its record and one read each of the API and the web.

        It changes nothing, and waits on nothing.
        """
        record = context.saved.stages.get(STAGE_NAME, {})
        if not isinstance(record.get(RECORD_RUN_ID), int):
            return self._not_done("Not run yet: no deploy was started.")
        if record.get(RECORD_RUN_SUCCEEDED) is not True:
            return self._not_done("The deploy has not succeeded yet.")
        for url, wanted in ((api_url(context), API_STATUS), (web_url(context), WEB_STATUS)):
            got = _probe(context, url)
            if got != wanted:
                return self._not_done(f"The address {url} answers {got}, not {wanted}.")
        if record.get(RECORD_WEB_WORKER_DEPLOYED) is not True:
            return self._not_done("The web app's deploy is not recorded yet.")
        if not (
            record.get(RECORD_INVITATION_SENT) is True
            or record.get(RECORD_ADMIN_USER_EXISTED) is True
        ):
            return self._not_done("The first admin has not been invited yet.")
        return StageReport(self.name, StageState.DONE)

    def _not_done(self, detail: str) -> StageReport:
        return StageReport(self.name, StageState.NOT_DONE, detail)


STAGE = DeployStage()
