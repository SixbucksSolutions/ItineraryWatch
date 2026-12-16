"""The `deploy` stage: the variable, the deploy, SES's records, the checks and the first admin.

RFC 2119 keywords; the capitals are load-bearing. E0.10-T03-S01, after docs/epics/v0.10.md ("The
stages", 7) and docs/setup-by-hand.md 6.2, 8.3 to 8.6, in this order:

1. **`ITINERARYWATCH_INSTANCE` is built from the derived values**, the 17 keys and `webWorkerName`
   (D177), **and checked by `parse_instance`, the function `instance_from_environment` wraps,
   before anything is set** (`derive.derive_instance`). It is set with
   `stage_github.set_instance_variable` (D187) only when GitHub's value differs, and then replaced,
   saying so (D193, 2). **A variable for another domain, or one whose `domain` cannot be read, is
   never replaced**: the stage refuses with exit 3.
2. **`deploy.yml` is started with `workflow_dispatch` on `main`** and watched to its end. **A run
   started for the same variable that is still going, or that succeeded, is taken up**, never
   started again; one that failed stops the stage with its words, and the next run starts anew,
   as it does for a recorded run GitHub no longer has. **`dispatched_at` is saved before the
   dispatch**, so that a run whose id is lost is found among the dispatched runs on `main`
   (D194); a dispatch with no run after the window is taken as never started, and made anew.
3. **SES's three DKIM records**, the app stack's `DkimRecord<n>Name` and `DkimRecord<n>Value`
   outputs (docs/setup-by-hand.md 6.2), **and `_dmarc` only when the zone has none** (D184, 1,
   `dns.ensure_dmarc`), are written through the DNS writer, so that each carries the instance's
   mark and `teardown` removes it. SES's domain identity is then waited on.
4. **The API answers 401 and the web app 200**, each waited on with a limit, over the plain HTTP
   client, which follows no redirect and holds no credential. The web app's 200 records
   `web_worker_deployed` (D179, 5; D186).
5. **The first admin** (D165, D191, D204), through the pinned CLI (D182), each body on standard
   input. **A user that already holds `admin_email` is made an admin**, its public metadata merged
   with `{"admin": true}` unless it already holds it, and is not invited. **Otherwise Clerk's
   invitation to the address is sent**, with that metadata, unless Clerk holds one pending or
   accepted for the address: **Clerk's lists decide, not the record**, so that one revoked or
   expired is replaced. **It carries no `redirect_url`**, so its link opens the Account Portal's
   sign-up page: with one, the page it names MUST handle the sign-up, and the web app has none.
   **The users and the invitations are each read once, 500 at most, and matched here**, so that
   the address never goes on a command line. A list that comes back full stops the stage with exit
   3 before any write (D191, 2), **unless the record says the invitation was sent**: the stage
   then says so and finishes (D204).

- **Every write is preceded by the account guard** (D168): `stage_aws.guarded_account`, the
  `aws` stage's own (D191, 3), before the variable is set, since the DKIM records are read from
  that account.
- **A wait past its limit exits 4 with the step** (`WaitingOnWorld`), and the next run takes up
  from there.
- **No Clerk id and no email address is printed** (D92, D184, 4); `npx`'s `npm notice` lines are
  dropped, as `providers.clerk_failure` drops them.

The providers' documentation, for each call used (read 2026-12-13):

- A repository variable, `GET repos/{owner}/{repo}/actions/variables/{name}`, answering `name` and
  `value`: https://docs.github.com/en/rest/actions/variables
- A workflow dispatch, `POST repos/{owner}/{repo}/actions/workflows/{workflow_id}/dispatches` with
  `ref`, answering 200 with `workflow_run_id`, `run_url` and `html_url`; a workflow's runs, `GET
  .../actions/workflows/{workflow_id}/runs` with the query parameters `event` and `branch`,
  answering `workflow_runs`, each with `id`, `event`, `head_branch` and `created_at`; a workflow
  run, `GET .../actions/runs/{run_id}` with `status` and `conclusion`; and its jobs, `GET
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
  6bb1add, `commands/api/README.md`); `GET /invitations` with `limit`, at most 500, a plain list
  of those that are not revoked, each with `email_address` and `status`; `POST /invitations` with
  `email_address`, `public_metadata` and `ignore_existing`, which makes the invitation even where
  the address already has one or is a user's; `GET /users` with `limit`, a plain list, each with
  `id`, `public_metadata` and `email_addresses[].email_address`; and `PATCH
  /users/{user_id}/metadata`, which deep-merges `public_metadata` into the user's and answers the
  user (Clerk's Backend API specification, `bapi/2026-08-20.yml` at `b6cf4ee`,
  `ListInvitations`, `CreateInvitation`, `GetUserList` and `UpdateUserMetadata`).
- An invitation's link, which opens the Account Portal's sign-up page when the invitation has no
  `redirect_url`, and an invitation's expiry after a month (read 2026-12-15):
  https://clerk.com/docs/guides/users/inviting
"""

import hashlib
import json
import re
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import TYPE_CHECKING, cast

import httpx
from botocore.exceptions import ClientError

from itinerarywatch_infra.config import INSTANCE_VARIABLE, KEY_DOMAIN
from itinerarywatch_setup import stage_clerk, suggest
from itinerarywatch_setup.derive import DerivedValues, derive_instance
from itinerarywatch_setup.dns import ensure_dmarc
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnWorld
from itinerarywatch_setup.fork import read_fork
from itinerarywatch_setup.providers import CLERK, GITHUB
from itinerarywatch_setup.stage_aws import APP_STACK_NAME, guarded_account
from itinerarywatch_setup.stage_cloudflare import WEB_WORKER_DEPLOYED
from itinerarywatch_setup.stage_github import DEPLOY_WORKFLOW_PATH, set_instance_variable
from itinerarywatch_setup.stage_ses import (
    AWS,
    aws_refusals,
    error_code,
    read_identity,
)
from itinerarywatch_setup.stages import StageReport, StageState

if TYPE_CHECKING:
    from collections.abc import Mapping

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
STEP_ADMIN = "deploy-admin"
# The record's keys: ids, times, hashes and flags, never a secret, an address or a Clerk id.
RECORD_RUN_ID = "run_id"
# The run a new dispatch replaces, which the search for the new one's run MUST NOT take.
RECORD_SUPERSEDED_RUN_ID = "superseded_run_id"
RECORD_DISPATCHED_AT = "dispatched_at"
RECORD_RUN_SHA256 = "run_instance_sha256"
RECORD_RUN_SUCCEEDED = "run_succeeded"
# An invitation was sent, or found; Clerk's lists, not this, decide whether one is sent, but where
# a list comes back full (D204).
RECORD_INVITATION_SENT = "invitation_sent"
# An existing user that holds `admin_email` is an admin, by this command's merge or already
# (D191, 1).
RECORD_ADMIN_ON_EXISTING_USER = "admin_set_on_existing_user"
RECORD_WEB_WORKER_DEPLOYED = WEB_WORKER_DEPLOYED
# The workflow and the branch a dispatch names (D50): only `main` deploys.
DEPLOY_WORKFLOW_FILE = DEPLOY_WORKFLOW_PATH.rsplit("/", 1)[-1]
DEPLOY_BRANCH = "main"
# The DMARC policy docs/setup-by-hand.md 6.2 gives, with no `rua` tag, which would publish an
# address.
DMARC_POLICY = "v=DMARC1; p=none"
# The app stack's DKIM outputs (infra/itinerarywatch_infra/app_stack.py, `DKIM_RECORDS`).
DKIM_RECORDS = 3
DKIM_NAME_OUTPUT = "DkimRecord{number}Name"
DKIM_VALUE_OUTPUT = "DkimRecord{number}Value"
# The waits, each in seconds: the deploy's two jobs time out after 30 and 10 minutes.
RUN_POLL_SECONDS = 20.0
RUN_LIMIT_SECONDS = 45 * 60
# A dispatched run is looked for this long after its dispatch, and one not listed by then was never
# started (D194, 1); the owner's clock MAY run this far ahead of GitHub's (D194, 2).
FIND_POLL_SECONDS = 10.0
FIND_WINDOW_SECONDS = 5 * 60
CLOCK_ALLOWANCE_SECONDS = 60
SES_POLL_SECONDS = 30.0
SES_LIMIT_SECONDS = 30 * 60
HTTP_POLL_SECONDS = 15.0
HTTP_LIMIT_SECONDS = 10 * 60
# The answers the checks wait for (docs/setup-by-hand.md 8.4): the API refuses a call with no
# token, and the web app serves its home page.
API_PATH = "/watches"
API_STATUS = 401
WEB_STATUS = 200
# GitHub's run states (https://docs.github.com/en/rest/actions/workflow-runs).
_COMPLETED = "completed"
_SUCCESS = "success"
_NOT_FOUND = "HTTP 404"
# GitHub's answer of a client error, in `gh`'s words, such as `gh: Not Found (HTTP 404)`.
_CLIENT_ERROR = re.compile(r"\bHTTP 4\d\d\b")
_DISPATCH_EVENT = "workflow_dispatch"
# SES's DKIM states (`DkimAttributes.Status`).
_DKIM_SUCCESS = "SUCCESS"
_DKIM_FAILED = "FAILED"
# Clerk's invitation states that mean the address needs no other one.
_INVITATION_HELD = ("pending", "accepted")
_PRODUCTION = ("--instance", "prod")
# Each list answers 10 by default and 500 at most; a new application holds a few, and a full one
# MAY hide the address, so it stops the stage (D191, 2), unless the invitation was already sent
# (D204). Neither path holds `&` or `%`, which a
# `.cmd` argument MUST NOT carry on Windows (`providers.SubprocessRunner`).
_LIST_LIMIT = 500
_INVITATIONS_PATH = f"/invitations?limit={_LIST_LIMIT}"
_USERS_PATH = f"/users?limit={_LIST_LIMIT}"
# A Clerk user's id, as it goes into the metadata's path: nothing a command line could misread.
_USER_ID = re.compile(r"user_[A-Za-z0-9]+")


def instance_sha256(instance: Mapping[str, object]) -> str:
    """Return the SHA-256 of the instance's variable, its keys sorted, as the record holds it."""
    return hashlib.sha256(json.dumps(instance, sort_keys=True).encode()).hexdigest()


def utc_now() -> datetime:
    """Return the time now, in UTC, which `dispatched_at` records; the tests set their own."""
    return datetime.now(UTC)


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
        setup = suggest.command("setup", domain=context.values.domain)
        message = (
            f"These stages have not recorded what the deploy needs: {stages}. Run `{setup}` to"
            " run every stage in order, then run this stage again."
        )
        raise CheckRefused(message)
    recorded_fork = (
        _recorded(context, "github", "github_repository"),
        _recorded(context, "github", "github_owner_id"),
        _recorded(context, "github", "github_repository_id"),
    )
    if recorded_fork != (fork.full_name, fork.owner_id, fork.repository_id):
        setup_github = suggest.command("setup", "github", domain=context.values.domain)
        message = (
            f"The clone's origin is {fork.full_name}, which is not the fork the github stage"
            f" recorded. Run the command from infra/ of the fork's clone, or run `{setup_github}`"
            " again, then run this stage again."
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
    """Say whether GitHub's `ITINERARYWATCH_INSTANCE` already holds `instance`, as JSON.

    A variable for the same domain that holds other values is to be replaced, and this says so
    (D193, 2).

    Raises:
        CheckRefused: The variable is for another domain, or its `domain` cannot be read: it is
            not replaced, since it MAY be another instance's.
        ProviderRefused: GitHub refused, other than with a 404.
    """
    path = f"repos/{fork.full_name}/actions/variables/{INSTANCE_VARIABLE}"
    try:
        answer = context.providers.gh.api(path, step=STEP_VARIABLE)
    except ProviderRefused as refusal:
        if _NOT_FOUND in refusal.words:
            return False
        raise
    value = _mapping(answer, STEP_VARIABLE, "the variable").get("value")
    held: object = None
    if isinstance(value, str):
        try:
            held = cast("object", json.loads(value))
        except json.JSONDecodeError:
            held = None
    domain = held.get(KEY_DOMAIN) if isinstance(held, dict) else None
    if not isinstance(domain, str) or not domain:
        # Its value is never printed: whatever it holds is not this command's to show.
        message = (
            f"The repository variable {INSTANCE_VARIABLE} on {fork.full_name} is not a JSON"
            f" object with a {KEY_DOMAIN}, so whose instance it is cannot be told, and it is not"
            " replaced. If it is no other instance's, delete it by hand, in the fork's Settings,"
            " then Secrets and variables, then Actions, then Variables, or with `gh variable"
            f" delete {INSTANCE_VARIABLE} --repo {fork.full_name}`, then run the command again."
        )
        raise CheckRefused(message)
    if domain.lower() != context.values.domain.lower():
        message = (
            f"The repository variable {INSTANCE_VARIABLE} on {fork.full_name} is for the domain"
            f" {domain}, not {context.values.domain}: the fork is another instance's, and its"
            " variable is not replaced. Run the command from a clone of this instance's own"
            " fork, then run this stage again."
        )
        raise CheckRefused(message)
    if held == dict(instance):
        return True
    context.out.line(
        f"The repository variable {INSTANCE_VARIABLE} holds other values for {domain}; it is"
        " replaced with the derived ones."
    )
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


def _dispatch(context: Context, fork: Fork) -> int | None:
    """Start `deploy.yml` on `main`, and return the run's id, or `None` when GitHub gave none.

    Raises:
        ProviderRefused: GitHub refused.
    """
    path = f"repos/{fork.full_name}/actions/workflows/{DEPLOY_WORKFLOW_FILE}/dispatches"
    answer = context.providers.gh.api(
        path, method="POST", body={"ref": DEPLOY_BRANCH}, step=STEP_RUN
    )
    run_id = answer.get("workflow_run_id") if isinstance(answer, dict) else None
    if not isinstance(run_id, int):
        context.out.line(
            f"Started the deploy on {DEPLOY_BRANCH}; GitHub's answer gives no run's id, so the run"
            " is looked for among the deploy's runs."
        )
        return None
    html_url = answer.get("html_url") if isinstance(answer, dict) else None
    where = html_url if isinstance(html_url, str) else f"the run {run_id}"
    context.out.line(f"Started the deploy on {DEPLOY_BRANCH}: {where}.")
    return run_id


def _parse_time(value: object) -> datetime | None:
    """Return an ISO 8601 time, as GitHub and the record write it, or `None`."""
    if not isinstance(value, str):
        return None
    try:
        moment = datetime.fromisoformat(value)
    except ValueError:
        return None
    return moment if moment.tzinfo is not None else None


def _list_dispatched(
    context: Context, fork: Fork, dispatched_at: datetime, superseded: int | None
) -> int | None:
    """Return the id of the dispatched run on `main` created first since `dispatched_at`, if any.

    The query's parameters go as `gh api`'s `--raw-field`s, which it adds to a GET's query, so no
    `&` is on the command line; `created_at` is compared here, less the clock's allowance (D194,
    2). The run the dispatch replaced, `superseded`, is never taken, though it MAY fall within the
    allowance.

    Raises:
        ProviderRefused: GitHub refused.
    """
    path = f"repos/{fork.full_name}/actions/workflows/{DEPLOY_WORKFLOW_FILE}/runs"
    fields = {"event": _DISPATCH_EVENT, "branch": DEPLOY_BRANCH}
    answer = _mapping(
        context.providers.gh.api(path, fields=fields, step=STEP_RUN), STEP_RUN, "the deploy's runs"
    )
    earliest = dispatched_at - timedelta(seconds=CLOCK_ALLOWANCE_SECONDS)
    found: list[tuple[datetime, int]] = []
    runs = answer.get("workflow_runs")
    for run in runs if isinstance(runs, list) else []:
        if not isinstance(run, dict):
            continue
        run_id = run.get("id")
        created = _parse_time(run.get("created_at"))
        if (
            isinstance(run_id, int)
            and run_id != superseded
            and created is not None
            and created >= earliest
            and run.get("event") == _DISPATCH_EVENT
            and run.get("head_branch") == DEPLOY_BRANCH
        ):
            found.append((created, run_id))
    return min(found)[1] if found else None


def _find_dispatched(
    context: Context, fork: Fork, dispatched_at: datetime, superseded: int | None
) -> int | None:
    """Look for the dispatch's run until it is listed, or its window has passed (D194).

    Returns:
        The run's id, or `None` once the window after `dispatched_at` has passed with none.

    Raises:
        ProviderRefused: GitHub refused.
    """
    start = context.monotonic()
    while True:
        run_id = _list_dispatched(context, fork, dispatched_at, superseded)
        if run_id is not None:
            context.out.line(f"Found the run the deploy's dispatch started, the run {run_id}.")
            return run_id
        age = (utc_now() - dispatched_at).total_seconds()
        if age >= FIND_WINDOW_SECONDS or context.monotonic() - start >= FIND_WINDOW_SECONDS:
            return None
        context.sleep(FIND_POLL_SECONDS)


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
                f"The deploy run {run.html_url} {_ended(run)}{_failed_steps(context, fork, run)}."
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


def _ended(run: Run) -> str:
    return f"ended {run.conclusion}" if run.conclusion else "ended with no conclusion"


def _take_up(context: Context, fork: Fork, record: Mapping[str, object]) -> int | None:
    """Return the recorded run for this variable when it is going or succeeded, else `None`.

    A recorded run GitHub no longer has, or one that did not succeed, is not taken up. A dispatch
    recorded with no run's id is looked for, and is taken as never started once its window has
    passed with no run (D194, 1).

    Raises:
        ProviderRefused: GitHub refused, other than with a 404 for the recorded run.
    """
    run_id = record.get(RECORD_RUN_ID)
    if isinstance(run_id, int):
        try:
            run = read_run(context, fork, run_id)
        except ProviderRefused as refusal:
            if _NOT_FOUND not in refusal.words:
                raise
            context.out.line(
                f"GitHub no longer has the deploy run {run_id}, recorded for this variable; a new"
                " one is started."
            )
            return None
        if run.status != _COMPLETED or run.conclusion == _SUCCESS:
            context.out.line(f"Taking up the deploy run already started: {run.html_url}.")
            return run_id
        context.out.line(f"The deploy run {run.html_url} {_ended(run)}; a new one is started.")
        return None
    dispatched_at = _parse_time(record.get(RECORD_DISPATCHED_AT))
    if dispatched_at is None:
        return None
    superseded = record.get(RECORD_SUPERSEDED_RUN_ID)
    found = _find_dispatched(
        context, fork, dispatched_at, superseded if isinstance(superseded, int) else None
    )
    if found is None:
        context.out.line(
            f"GitHub lists no run of the deploy's last dispatch, {FIND_WINDOW_SECONDS // 60}"
            " minutes or more after it, so it never started; the deploy is started anew."
        )
    return found


def _start(context: Context, fork: Fork, sha256: str) -> int:
    """Dispatch the deploy, `dispatched_at` saved first, and return its run's id.

    Raises:
        ProviderRefused: GitHub refused the dispatch.
        WaitingOnWorld: GitHub gave no run's id, and lists no run of the dispatch within its
            window; the next run looks again, and dispatches anew only if there is still none.
    """
    record = context.record(STAGE_NAME)
    dispatched_at = utc_now()
    # The run this dispatch replaces: the recorded one, or the one an earlier dispatch replaced
    # when that dispatch's own run was never found.
    replaced = record.pop(RECORD_RUN_ID, None)
    if isinstance(replaced, int):
        record[RECORD_SUPERSEDED_RUN_ID] = replaced
    held = record.get(RECORD_SUPERSEDED_RUN_ID)
    superseded = held if isinstance(held, int) else None
    record[RECORD_DISPATCHED_AT] = dispatched_at.isoformat()
    record[RECORD_RUN_SHA256] = sha256
    record[RECORD_RUN_SUCCEEDED] = False
    context.save()
    try:
        run_id = _dispatch(context, fork)
    except ProviderRefused as refusal:
        # GitHub's own client error started nothing, so there is nothing to find. A failure on
        # the way, such as a timeout, MAY have started it, so `dispatched_at` is kept, and the
        # next run looks for its run before it dispatches anew (D194, 1).
        if _CLIENT_ERROR.search(refusal.words):
            record.pop(RECORD_DISPATCHED_AT, None)
            context.save()
        raise
    if run_id is None:
        run_id = _find_dispatched(context, fork, dispatched_at, superseded)
    if run_id is None:
        message = (
            f"GitHub lists no run of the deploy dispatched on {DEPLOY_BRANCH} within"
            f" {FIND_WINDOW_SECONDS // 60} minutes. Run the command again: it looks for the run"
            " again, and starts the deploy anew only if there is still none."
        )
        raise WaitingOnWorld(STEP_RUN, message)
    return run_id


def _deploy_run(context: Context, fork: Fork, sha256: str) -> None:
    """Take up the recorded run for this variable, or start one, and watch it to its end."""
    record = context.record(STAGE_NAME)
    run_id: int | None = None
    if record.get(RECORD_RUN_SHA256) == sha256:
        if record.get(RECORD_RUN_SUCCEEDED) is True and isinstance(record.get(RECORD_RUN_ID), int):
            context.out.line(
                "The deploy already succeeded for this variable; it is not started again."
            )
            return
        run_id = _take_up(context, fork, record)
    if run_id is None:
        run_id = _start(context, fork, sha256)
    record[RECORD_RUN_ID] = run_id
    record.pop(RECORD_SUPERSEDED_RUN_ID, None)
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


def _dkim_failed_words(domain: str) -> str:
    # D193, 3: both causes, and the owner's steps for each.
    return (
        f"SES's DKIM status for {domain} is {_DKIM_FAILED}. Either a DKIM record is wrong or"
        " proxied, or SES stopped looking for the records 72 hours after the identity was made"
        " because they came later. In Cloudflare's dashboard, check that the zone's three"
        " _domainkey CNAMEs are DNS only, the grey cloud, and name the targets the stack"
        f" {APP_STACK_NAME}'s DkimRecord outputs give (docs/setup.md 3.5), and fix any that is"
        " not. If they are right, the 72 hours lapsed: restart the domain's DKIM verification"
        " from its identity's page in SES's console. Then run the command again."
    )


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
            raise ProviderRefused(AWS, STEP_SES_DOMAIN, _dkim_failed_words(domain))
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
            context.out.line(f"{url} answers {wanted}.")
            return
        if context.monotonic() - start >= HTTP_LIMIT_SECONDS:
            last = f"HTTP {got}" if isinstance(got, int) else f"no answer ({got})"
            message = (
                f"{url} has not answered {wanted} within"
                f" {HTTP_LIMIT_SECONDS // 60} minutes; its last was {last}. A new domain MAY take"
                " some minutes; run the command again later."
            )
            raise WaitingOnWorld(step, message)
        context.sleep(HTTP_POLL_SECONDS)


def api_url(context: Context) -> str:
    """Return the URL the API's check reads: a path that needs a token.

    It is docs/setup-by-hand.md 8.4's check.
    """
    return f"https://{context.values.api_subdomain}.{context.values.domain}{API_PATH}"


def web_url(context: Context) -> str:
    """Return the web app's address."""
    return f"https://{context.values.domain}"


# ---- Clerk's invitation -----------------------------------------------------------------------


def _clerk_json(result: CommandResult, what: str, step: str) -> object:
    try:
        return cast("object", json.loads(result.stdout))
    except json.JSONDecodeError:
        # Its output is never repeated: an answer MAY hold an address or a Clerk id.
        message = f"Its output for {what} is not JSON."
        raise ProviderRefused(CLERK, step, message) from None


def _clerk_list(context: Context, app_id: str, path: str, what: str) -> list[object]:
    """Read one of Clerk's lists, 500 entries at most (D191, 2); a full one MAY hide the address.

    Raises:
        WaitingOnOwner: Clerk's CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused, or its answer is not a JSON list.
    """
    result = stage_clerk.call_clerk(
        context, ["api", path, "--app", app_id, *_PRODUCTION, "--include"], step=STEP_INVITATION
    )
    answer = _clerk_json(result, f"the {what}", STEP_INVITATION)
    if not isinstance(answer, list):
        message = f"Its answer for the {what} is not a JSON list."
        raise ProviderRefused(CLERK, STEP_INVITATION, message)
    return cast("list[object]", answer)


def _held_invitation(invitations: list[object], address: str) -> str | None:
    # The status of an invitation to `address` that needs no other one, or `None`.
    for invitation in invitations:
        if not isinstance(invitation, dict):
            continue
        given = invitation.get("email_address")
        status = invitation.get("status")
        if isinstance(given, str) and given.lower() == address and status in _INVITATION_HELD:
            return str(status)
    return None


def _user_with(users: list[object], address: str) -> dict[str, object] | None:
    # The user that holds `address`, matched here so that it is never on a command line.
    for user in users:
        addresses = user.get("email_addresses") if isinstance(user, dict) else None
        for entry in addresses if isinstance(addresses, list) else []:
            given = entry.get("email_address") if isinstance(entry, dict) else None
            if isinstance(given, str) and given.lower() == address:
                return cast("dict[str, object]", user)
    return None


def _is_admin(user: Mapping[str, object]) -> bool:
    metadata = user.get("public_metadata")
    return isinstance(metadata, dict) and metadata.get("admin") is True


def _make_admin(context: Context, app_id: str, user: Mapping[str, object]) -> None:
    """Make the existing user an admin, merging `{"admin": true}` into its public metadata.

    `PATCH /users/{user_id}/metadata` deep-merges, so the user's other metadata is kept (D191,
    1). The user's id goes into the path, never into the output (D92, D184, 4).

    Raises:
        WaitingOnOwner: Clerk's CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused, or its answer does not hold the admin's flag.
    """
    if _is_admin(user):
        context.out.line(
            "Clerk already holds a user with the admin's address, and it is an admin already;"
            " nothing is changed, and no invitation is sent."
        )
        return
    user_id = user.get("id")
    if not isinstance(user_id, str) or not _USER_ID.fullmatch(user_id):
        # The id is never repeated, whatever it holds (D92, D184, 4).
        message = "Its answer for the users gives the admin's user no id of Clerk's own form."
        raise ProviderRefused(CLERK, STEP_ADMIN, message)
    result = stage_clerk.call_clerk(
        context,
        [
            "api",
            f"/users/{user_id}/metadata",
            "--app",
            app_id,
            *_PRODUCTION,
            "-X",
            "PATCH",
            "--yes",
            "--include",
        ],
        step=STEP_ADMIN,
        stdin=json.dumps({"public_metadata": {"admin": True}}),
    )
    answer = _clerk_json(result, "the user's metadata", STEP_ADMIN)
    if not isinstance(answer, dict) or not _is_admin(cast("dict[str, object]", answer)):
        message = 'Its answer to the metadata\'s merge does not hold {"admin": true}.'
        raise ProviderRefused(CLERK, STEP_ADMIN, message)
    context.out.line(
        "Clerk already held a user with the admin's address; it is now an admin, its other"
        " metadata kept, and no invitation is sent."
    )


def _first_admin(context: Context) -> None:
    """Make `admin_email` the first admin: its user made one, or an invitation sent.

    Clerk's lists decide, not the saved `invitation_sent`, so that an invitation revoked or
    expired is replaced (D204). The saved flag counts only where a list comes back full.

    Raises:
        CheckRefused: The `clerk` stage has recorded no application, or a list came back full
            with no invitation recorded as sent.
        WaitingOnOwner: Clerk's CLI is not signed in (exit 5).
        ProviderRefused: Clerk refused.
    """
    record = context.record(STAGE_NAME)
    if record.get(RECORD_ADMIN_ON_EXISTING_USER) is True:
        context.out.line("The admin's user was already made an admin; nothing is changed.")
        return
    app_id = _recorded(context, "clerk", stage_clerk.RECORD_APP_ID)
    if app_id is None:
        setup_clerk = suggest.command("setup", "clerk", domain=context.values.domain)
        message = (
            f"The clerk stage has not recorded its application. Run `{setup_clerk}` first, then"
            " run this stage again."
        )
        raise CheckRefused(message)
    address = context.values.admin_email
    # Both lists are read, and checked for being full, before anything is written (D191, 2).
    invitations = _clerk_list(context, app_id, _INVITATIONS_PATH, "invitations")
    users = _clerk_list(context, app_id, _USERS_PATH, "users")
    for entries, what in ((invitations, "invitations"), (users, "users")):
        if len(entries) < _LIST_LIMIT:
            continue
        if record.get(RECORD_INVITATION_SENT) is True:
            context.out.line(
                "The first admin's invitation was already sent; Clerk's production instance holds"
                f" {_LIST_LIMIT} {what} or more, too many to check it against, so it is not sent"
                " again."
            )
            return
        message = (
            f"Clerk's production instance holds {_LIST_LIMIT} {what} or more, too many for the"
            " command to check for the admin's address, so it invites no one and changes no"
            " user. An instance's Clerk application is its own and new (docs/setup.md"
            " 1.4): check that the clerk stage recorded this instance's application."
        )
        raise CheckRefused(message)
    user = _user_with(users, address)
    if user is not None:
        _make_admin(context, app_id, user)
        record[RECORD_ADMIN_ON_EXISTING_USER] = True
        context.save()
        return
    held = _held_invitation(invitations, address)
    if held is not None:
        record[RECORD_INVITATION_SENT] = True
        context.save()
        context.out.line(
            f"Clerk already holds an invitation to the admin's address that is {held}; no other"
            " is sent."
        )
        return
    # No `redirect_url`: the page it names would have to handle the sign-up, and the web app has
    # none. `ignore_existing`: both lists were just checked here, and Clerk's documentation does
    # not say whether a revoked invitation counts as an existing one (D204).
    body = {
        "email_address": address,
        "public_metadata": {"admin": True},
        "ignore_existing": True,
    }
    stage_clerk.call_clerk(
        context,
        ["api", "/invitations", "--app", app_id, *_PRODUCTION, "-X", "POST", "--yes", "--include"],
        step=STEP_INVITATION,
        stdin=json.dumps(body),
    )
    record[RECORD_INVITATION_SENT] = True
    context.save()
    context.out.line(
        "Clerk has sent the admin's address an invitation, as an admin. Before accepting it, set"
        " Clerk's three redirect fallbacks by hand (docs/setup.md 4.1), which bring you to the web"
        " app after sign-up. Then accept it, and sign up with a password."
    )


def _run_not_done(context: Context, record: Mapping[str, object]) -> str | None:
    # The deploy that succeeded MUST have run for the variable derived now.
    if not isinstance(record.get(RECORD_RUN_ID), int):
        return "Not run yet: no deploy was started."
    if record.get(RECORD_RUN_SUCCEEDED) is not True:
        return "The deploy has not succeeded yet."
    fork = read_fork(context)
    instance = derive_instance(context.values, derived_values(context, fork))
    if record.get(RECORD_RUN_SHA256) != instance_sha256(instance):
        return (
            f"The deploy ran for other values than the {INSTANCE_VARIABLE} derived now; run the"
            " stage again to deploy them."
        )
    return None


def _rest_not_done(context: Context, record: Mapping[str, object]) -> str | None:
    for url, wanted in ((api_url(context), API_STATUS), (web_url(context), WEB_STATUS)):
        got = _probe(context, url)
        if got != wanted:
            return f"{url} answers {got}, not {wanted}."
    if record.get(RECORD_WEB_WORKER_DEPLOYED) is not True:
        return "The web app's deploy is not recorded yet."
    if not (
        record.get(RECORD_INVITATION_SENT) is True
        or record.get(RECORD_ADMIN_ON_EXISTING_USER) is True
    ):
        return "The first admin is neither invited nor made an admin yet."
    return None


def _first_not_done(context: Context) -> str | None:
    """Return what is first not done, in the stage's order, or `None` once it is all done.

    Raises:
        CheckRefused: The fork, a stage's record or the derived variable fails its check.
        ProviderRefused: GitHub refused the fork's read.
    """
    record = context.saved.stages.get(STAGE_NAME, {})
    detail = _run_not_done(context, record)
    return detail if detail is not None else _rest_not_done(context, record)


# ---- The stage --------------------------------------------------------------------------------


class DeployStage:
    """`deploy` (docs/epics/v0.10.md, "The stages", 7)."""

    name: str = STAGE_NAME
    summary: str = "Set the instance's variable, run the deploy, and invite the first admin."
    description: str = (
        "Build ITINERARYWATCH_INSTANCE from what the other stages derived, check it as the deploy"
        " will, and set it on the fork, replacing other values for the same domain only.\n"
        "Start deploy.yml on main with workflow_dispatch and watch it to its end; run again, it"
        " takes up a run already started for the same variable.\n"
        "Write SES's three DKIM records, and _dmarc if the zone has none, through the DNS writer,"
        " and wait for SES to verify the domain.\n"
        "Wait for the API to answer 401 and the web app 200.\n"
        "Make admin_email the first admin: its Clerk user made an admin if it has one, else"
        " invited, unless Clerk holds an invitation for it that is pending or accepted.\n"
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
                " and set it on the fork unless it already holds it; one for another domain is"
                " refused."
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
                "Make admin_email's Clerk user an admin if Clerk holds one, else invite"
                " admin_email as an admin, to sign up on Clerk's Account Portal, unless Clerk"
                " holds an invitation for it that is pending or accepted."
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
        _first_admin(context)

    def state(self, context: Context) -> StageReport:
        """Say whether the stage is done, by its record and one read each of the API and the web.

        The deploy that succeeded MUST have run for the variable derived now: once a stage's
        record changes, the stage is not done until it deploys the new values. It changes
        nothing, and waits on nothing.

        Raises:
            ProviderRefused: GitHub refused the fork's read.
        """
        try:
            detail = _first_not_done(context)
        except CheckRefused as refusal:
            detail = str(refusal)
        if detail is not None:
            return self._not_done(detail)
        return StageReport(self.name, StageState.DONE)

    def _not_done(self, detail: str) -> StageReport:
        return StageReport(self.name, StageState.NOT_DONE, detail)


STAGE = DeployStage()
