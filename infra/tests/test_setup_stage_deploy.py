"""Tests of the `deploy` stage, and of `setup` running every stage in order (E0.10-T03-S01).

RFC 2119 keywords; the capitals are load-bearing. No test reaches GitHub, AWS, Cloudflare, Clerk or
the network: `gh`, `git` and Clerk's pinned CLI are the `FakeRunner`, answered by `DeployWorld`
below, a small stateful stand-in for the fork and the Clerk instance; STS, CloudFormation and SES
are botocore's `Stubber`; the DNS writer is `FakeDnsWriter`; and the plain HTTP client has a mock
transport. Each answer is written from the provider's public documentation, cited beside it. Every
value is `example.com`'s or plainly false: `111122223333` is AWS's documentation example account.
"""

import copy
import dataclasses
import io
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from typing import TYPE_CHECKING, Any

import httpx
import pytest

from itinerarywatch_setup import stage_deploy
from itinerarywatch_setup.derive import PLACEHOLDER_DERIVED, DerivedValues, derive_instance
from itinerarywatch_setup.errors import (
    CheckRefused,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import (
    CLERK_CLI_VERSION,
    CLERK_SIGN_IN,
    Aws,
    Cdk,
    Clerk,
    CommandResult,
    Gh,
    Providers,
    http_client,
)
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_deploy import (
    CLOCK_ALLOWANCE_SECONDS,
    DMARC_POLICY,
    FIND_WINDOW_SECONDS,
    HTTP_LIMIT_SECONDS,
    RECORD_ADMIN_ADDRESS,
    RECORD_ADMIN_ON_EXISTING_USER,
    RECORD_DISPATCHED_AT,
    RECORD_INVITATION_SENT,
    RECORD_RUN_ID,
    RECORD_RUN_SHA256,
    RECORD_RUN_SUCCEEDED,
    RECORD_WEB_WORKER_DEPLOYED,
    RUN_LIMIT_SECONDS,
    SES_LIMIT_SECONDS,
    STAGE,
    STEP_API,
    STEP_RUN,
    STEP_SES_DOMAIN,
    instance_sha256,
)
from itinerarywatch_setup.stages import (
    STAGE_NAMES,
    Context,
    NotBuiltStage,
    StageReport,
    StageState,
    default_stages,
    load_stage,
    run_status,
)
from tests.setup_fakes import FakeAws, FakeClock, FakeDnsWriter, FakeRunner, RecordedCall
from tests.setup_rig import (
    REQUIRED_FLAGS,
    assert_lines_capitalized,
    hide_other_stages,
    invoke,
    make_rig,
    owner_values,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Iterator
    from pathlib import Path

    from itinerarywatch_setup.providers import Cloudflare

DOMAIN = "example.com"
ADDRESS = "admin@example.com"
ACCOUNT_ID = "111122223333"
OTHER_ACCOUNT_ID = "444455556666"
ORIGIN_URL = "https://github.com/example-owner/ItineraryWatch.git"
ORIGIN_PATH = "repos/example-owner/ItineraryWatch"
FULL_NAME = "Example-Owner/ItineraryWatch"
BASE = f"repos/{FULL_NAME}"
OWNER_ID = 1234
REPOSITORY_ID = 56789
ZONE_ID = "0123456789abcdef0123456789abcdef"
CERTIFICATE_ID = "12345678-1234-4123-8123-123456789012"
FRONTEND_API_ORIGIN = f"https://clerk.{DOMAIN}"
# A plainly false Clerk application id: it MUST NOT reach the output (D92, D184, 4).
APP_ID = "app_example000000000000000000"
RUN_ID = 9001
SECOND_RUN_ID = 9002
VARIABLE_PATH = f"{BASE}/actions/variables/ITINERARYWATCH_INSTANCE"
DISPATCH_PATH = f"{BASE}/actions/workflows/deploy.yml/dispatches"
RUNS_PATH = f"{BASE}/actions/workflows/deploy.yml/runs"
# The wall clock's start, for `dispatched_at` and a run's `created_at`; the rig's clock moves it.
T0 = datetime(2026, 12, 13, 17, 0, tzinfo=UTC)
API_URL = f"https://api.{DOMAIN}/watches"
WEB_URL = f"https://{DOMAIN}"
DKIM = [
    (f"examplekey{number}._domainkey.{DOMAIN}", f"examplekey{number}.dkim.amazonses.com")
    for number in (1, 2, 3)
]
PINNED = ("npx", "--yes", f"clerk@{CLERK_CLI_VERSION}", "--mode", "agent")
PROD = ("--app", APP_ID, "--instance", "prod")
INVITATIONS_GET = (*PINNED, "api", "/invitations?limit=500", *PROD, "--include")
USERS_GET = (*PINNED, "api", "/users?limit=500", *PROD, "--include")
INVITATIONS_POST = (*PINNED, "api", "/invitations", *PROD, "-X", "POST", "--yes", "--include")
# `CreateInvitation`'s body, whole (bapi/2026-08-20.yml at b6cf4ee). **It MUST NOT hold a
# `redirect_url`** (D204): the page one names must handle the sign-up, and the web app has none.
INVITATION_BODY = {
    "email_address": ADDRESS,
    "public_metadata": {"admin": True},
    "ignore_existing": True,
}
# A plainly false Clerk user id: it MUST NOT reach the output either.
USER_ID = "user_example000000000000000000"
USER_PATCH = (
    *PINNED,
    "api",
    f"/users/{USER_ID}/metadata",
    *PROD,
    "-X",
    "PATCH",
    "--yes",
    "--include",
)
NPM_NOTICE = f"npm notice Running clerk@{CLERK_CLI_VERSION} with --app {APP_ID}"


def _ok(payload: object = None) -> CommandResult:
    return CommandResult(0, "" if payload is None else json.dumps(payload), "")


def _clerk_ok(payload: object) -> CommandResult:
    # Clerk's CLI, `commands/api/index.ts`: `--include` writes the status and the headers on
    # standard error, after `npx`'s own notice, and the body alone on standard output.
    return CommandResult(0, json.dumps(payload), f"{NPM_NOTICE}\nHTTP 200\n")


def derived() -> DerivedValues:
    """The values the earlier stages record, as the deploy derives them."""
    return DerivedValues(
        github_repository=FULL_NAME,
        github_owner_id=str(OWNER_ID),
        github_repository_id=str(REPOSITORY_ID),
        cloudflare_zone_id=ZONE_ID,
        api_certificate_id=CERTIFICATE_ID,
        clerk_frontend_api_origin=FRONTEND_API_ORIGIN,
        clerk_public_key=PLACEHOLDER_DERIVED.clerk_public_key,
    )


def instance() -> dict[str, object]:
    """The instance's variable the deploy MUST set: the 17 keys and `webWorkerName` (D177)."""
    return derive_instance(owner_values(), derived())


def stage_records() -> dict[str, dict[str, str | int | bool | None]]:
    """The records the stages before `deploy` leave, ids and public values only."""
    return {
        "cloudflare": {"zone_id": ZONE_ID, "finished": True},
        "aws": {"api_certificate_id": CERTIFICATE_ID, "finished": True},
        "github": {
            "github_repository": FULL_NAME,
            "github_owner_id": str(OWNER_ID),
            "github_repository_id": str(REPOSITORY_ID),
            "finished": True,
        },
        "clerk": {
            "app_id": APP_ID,
            "frontend_api_origin": FRONTEND_API_ORIGIN,
            "public_key_pem": PLACEHOLDER_DERIVED.clerk_public_key,
            "finished": True,
        },
    }


@dataclass
class DeployWorld:
    """The fork, its runs and the Clerk instance, answering a `FakeRunner` and keeping state.

    Attributes:
        variable: `ITINERARYWATCH_INSTANCE`'s value on GitHub, or `None` when it is not set.
        runs: Each run's states, in the order GitHub gives them as it is read again, the last
            repeated: a `status` and a `conclusion`.
        next_run: The id the next dispatch's run gets.
        failed_jobs: The jobs' answer for a run that did not succeed.
        invitations: Clerk's invitations, as `GET /invitations` lists them.
        users: Clerk's users, as `GET /users` lists them.
        signed_in: Whether Clerk's CLI is signed in.
        clock: The rig's clock; the wall clock is `T0` moved on by it.
        created_after: How long after its dispatch a run is created, in seconds.
        dispatch_gives_id: Whether the dispatch's answer holds `workflow_run_id`.
        listed_after: How many reads of the runs' list pass before a dispatched run is in it.
        created: Each run's `created_at`, by its id; a run with none is not in the list.
        gone: The runs GitHub no longer has, which it answers with a 404.
        starts_run: Whether a dispatch starts a run at all.
        metadata_patches: Each body of a user's metadata merge.
    """

    runner: FakeRunner
    clock: FakeClock = field(default_factory=FakeClock)
    variable: str | None = None
    runs: dict[int, list[tuple[str, str | None]]] = field(default_factory=dict)
    next_run: int = RUN_ID
    first_run_states: list[tuple[str, str | None]] = field(
        default_factory=lambda: [("queued", None), ("completed", "success")]
    )
    failed_jobs: list[dict[str, object]] = field(default_factory=list)
    invitations: list[dict[str, object]] = field(default_factory=list)
    users: list[dict[str, object]] = field(default_factory=list)
    signed_in: bool = True
    invitation_bodies: list[object] = field(default_factory=list)
    created_after: float = 2.0
    dispatch_gives_id: bool = True
    listed_after: int = 0
    created: dict[int, datetime] = field(default_factory=dict)
    gone: set[int] = field(default_factory=set)
    metadata_patches: list[object] = field(default_factory=list)
    list_reads: int = 0
    starts_run: bool = True
    dispatched: set[int] = field(default_factory=set)

    def wall(self) -> datetime:
        """The wall clock: `T0`, moved on by the rig's clock."""
        return T0 + timedelta(seconds=self.clock.now)

    def install(self) -> None:
        """Register every answer on the runner."""
        runner = self.runner
        runner.answer(["git", "remote", "get-url", "origin"], stdout=ORIGIN_URL + "\n")
        # https://docs.github.com/en/rest/repos/repos#get-a-repository: `full_name`, `id`,
        # `owner.id` and `fork`.
        runner.answer(["gh", "api", "--method", "GET", ORIGIN_PATH], self._repository)
        # https://docs.github.com/en/rest/actions/variables#get-a-repository-variable: `name`,
        # `value` and dates; a variable not set is a 404, in `gh api`'s own words on standard
        # error, `gh: Not Found (HTTP 404)`.
        runner.answer(["gh", "api", "--method", "GET", VARIABLE_PATH], self._get_variable)
        # https://cli.github.com/manual/gh_variable_set: the value on standard input.
        runner.answer(
            ["gh", "variable", "set", "ITINERARYWATCH_INSTANCE", "--repo", FULL_NAME],
            self._set_variable,
        )
        # https://docs.github.com/en/rest/actions/workflows#create-a-workflow-dispatch-event:
        # `ref`, answered 200 with `workflow_run_id`, `run_url` and `html_url`.
        runner.answer(["gh", "api", "--method", "POST", DISPATCH_PATH], self._dispatch)
        # https://docs.github.com/en/rest/actions/workflow-runs#list-workflow-runs-for-a-workflow:
        # the query parameters `event` and `branch`, which `gh api` adds to a GET's query from its
        # `--raw-field`s (https://cli.github.com/manual/gh_api); `total_count` and
        # `workflow_runs`, newest first, each with `id`, `event`, `head_branch`, `created_at`,
        # `status`, `conclusion` and `html_url`.
        runner.answer(["gh", "api", "--method", "GET", RUNS_PATH], self._list_runs)
        self._answer_runs()
        # Clerk's Backend API through `clerk api` (bapi/2026-08-20.yml at b6cf4ee):
        # `ListInvitations` and `GetUserList` answer plain lists; `CreateInvitation` an
        # `Invitation`.
        runner.answer(list(INVITATIONS_GET), self._clerk(lambda: _clerk_ok(self.invitations)))
        runner.answer(list(USERS_GET), self._clerk(lambda: _clerk_ok(self.users)))
        runner.answer(list(INVITATIONS_POST), self._invite)
        # `UpdateUserMetadata`, `PATCH /users/{user_id}/metadata`: `public_metadata` deep-merged
        # into the user's, which it answers.
        runner.answer(list(USER_PATCH), self._clerk_call(self._merge_metadata))

    def _answer_runs(self) -> None:
        # https://docs.github.com/en/rest/actions/workflow-runs#get-a-workflow-run: `id`,
        # `status`, `conclusion` and `html_url`; and
        # https://docs.github.com/en/rest/actions/workflow-jobs: `jobs`, each with `name`,
        # `conclusion` and `steps`, each with `name` and `conclusion`.
        for run_id in (RUN_ID, SECOND_RUN_ID, RUN_ID - 1):
            self.runner.answer(
                ["gh", "api", "--method", "GET", f"{BASE}/actions/runs/{run_id}"],
                self._run_reader(run_id),
            )
            self.runner.answer(
                ["gh", "api", "--method", "GET", f"{BASE}/actions/runs/{run_id}/jobs"],
                lambda _call: _ok({"total_count": len(self.failed_jobs), "jobs": self.failed_jobs}),
            )

    def _repository(self, _call: RecordedCall) -> CommandResult:
        return _ok(
            {"full_name": FULL_NAME, "id": REPOSITORY_ID, "owner": {"id": OWNER_ID}, "fork": True}
        )

    def _get_variable(self, _call: RecordedCall) -> CommandResult:
        if self.variable is None:
            return CommandResult(1, "", "gh: Not Found (HTTP 404)")
        return _ok({"name": "ITINERARYWATCH_INSTANCE", "value": self.variable})

    def _set_variable(self, call: RecordedCall) -> CommandResult:
        assert call.stdin is not None
        self.variable = call.stdin
        return _ok()

    def _dispatch(self, call: RecordedCall) -> CommandResult:
        assert call.args[-2:] == ("--input", "-")
        assert call.stdin is not None
        assert json.loads(call.stdin) == {"ref": "main"}
        if not self.starts_run:
            return _ok()
        run_id = self.next_run
        self.next_run += 1
        self.runs[run_id] = list(self.first_run_states)
        self.created[run_id] = self.wall() + timedelta(seconds=self.created_after)
        self.dispatched.add(run_id)
        self.list_reads = 0
        if not self.dispatch_gives_id:
            # An answer of 204 with no body, as the dispatch gave before it named the run.
            return _ok()
        return _ok(
            {
                "workflow_run_id": run_id,
                "run_url": f"https://api.github.com/{BASE}/actions/runs/{run_id}",
                "html_url": f"https://github.com/{FULL_NAME}/actions/runs/{run_id}",
            }
        )

    def _list_runs(self, call: RecordedCall) -> CommandResult:
        fields = call.args[call.args.index(RUNS_PATH) + 1 :]
        assert fields == (
            "--raw-field",
            "event=workflow_dispatch",
            "--raw-field",
            "branch=main",
        )
        self.list_reads += 1
        listed = self.list_reads > self.listed_after
        runs = [
            {
                "id": run_id,
                "event": "workflow_dispatch",
                "head_branch": "main",
                "created_at": created.strftime("%Y-%m-%dT%H:%M:%SZ"),
                "status": "queued",
                "conclusion": None,
                "html_url": f"https://github.com/{FULL_NAME}/actions/runs/{run_id}",
            }
            for run_id, created in sorted(self.created.items(), key=lambda item: item[1])
            if listed or run_id not in self.dispatched
        ]
        runs.reverse()
        return _ok({"total_count": len(runs), "workflow_runs": runs})

    def _run_reader(self, run_id: int) -> Callable[[RecordedCall], CommandResult]:
        def read(_call: RecordedCall) -> CommandResult:
            if run_id in self.gone:
                return CommandResult(1, "", "gh: Not Found (HTTP 404)")
            states = self.runs[run_id]
            status, conclusion = states.pop(0) if len(states) > 1 else states[0]
            return _ok(
                {
                    "id": run_id,
                    "status": status,
                    "conclusion": conclusion,
                    "html_url": f"https://github.com/{FULL_NAME}/actions/runs/{run_id}",
                    "head_branch": "main",
                    "event": "workflow_dispatch",
                }
            )

        return read

    def _clerk(
        self, answer: Callable[[], CommandResult]
    ) -> Callable[[RecordedCall], CommandResult]:
        return self._clerk_call(lambda _call: answer())

    def _clerk_call(
        self, answer: Callable[[RecordedCall], CommandResult]
    ) -> Callable[[RecordedCall], CommandResult]:
        def call(recorded: RecordedCall) -> CommandResult:
            if not self.signed_in:
                # The CLI's error in agent mode when it is not signed in (clerk/cli at 6bb1add,
                # `src/lib/errors.ts`, `AUTH_REQUIRED`; `cli-program.ts`, `outputJsonError`).
                error = {"error": {"code": "auth_required", "message": "Not authenticated."}}
                return CommandResult(1, "", f"{NPM_NOTICE}\n{json.dumps(error)}\n")
            return answer(recorded)

        return call

    def _merge_metadata(self, call: RecordedCall) -> CommandResult:
        assert call.stdin is not None
        body = json.loads(call.stdin)
        self.metadata_patches.append(body)
        (user,) = [user for user in self.users if user["id"] == USER_ID]
        held = user.get("public_metadata")
        user["public_metadata"] = {
            **(held if isinstance(held, dict) else {}),
            **body["public_metadata"],
        }
        return _clerk_ok(user)

    def _invite(self, call: RecordedCall) -> CommandResult:
        assert call.stdin is not None
        body = json.loads(call.stdin)
        self.invitation_bodies.append(body)
        invitation = {
            "object": "invitation",
            "id": "inv_example000000000000000000",
            "email_address": body["email_address"],
            "public_metadata": body["public_metadata"],
            "revoked": False,
            "status": "pending",
            "url": "https://accounts.example.com/sign-up",
            "created_at": 1765584000000,
            "updated_at": 1765584000000,
        }
        self.invitations.append(invitation)
        return _clerk_ok(invitation)


type HttpAnswer = int | type[httpx.TransportError]


@dataclass
class Web:
    """The API and the web app as the plain HTTP client reaches them, by URL.

    Each URL's answers are taken in order, the last repeated: a status, or a failure such as a
    name that does not resolve yet.
    """

    answers: dict[str, list[HttpAnswer]] = field(
        default_factory=lambda: {API_URL: [401], WEB_URL: [200]}
    )
    requests: list[str] = field(default_factory=list)

    def handle(self, request: httpx.Request) -> httpx.Response:
        """Answer `request` by its URL, without its query."""
        url = str(request.url)
        self.requests.append(url)
        assert request.method == "GET"
        assert "authorization" not in request.headers, "The checks hold no credential"
        queue = self.answers[url]
        answer = queue.pop(0) if len(queue) > 1 else queue[0]
        if isinstance(answer, int):
            return httpx.Response(answer)
        message = f"A fake failure for {url}."
        raise answer(message, request=request)


@dataclass
class Rig:
    """A context over the fakes, and what a test looks at after a run."""

    world: DeployWorld
    runner: FakeRunner
    aws: FakeAws
    dns: FakeDnsWriter
    web: Web
    clock: FakeClock
    context: Context
    stream: io.StringIO

    @property
    def record(self) -> dict[str, str | int | bool | None]:
        """The stage's record in the saved state."""
        return self.context.record("deploy")

    def gh_writes(self) -> list[RecordedCall]:
        """Every `gh` call that changes something: a non-GET `gh api`, or a variable set."""
        return [
            call
            for call in self.runner.calls
            if (
                call.args[:2] == ("gh", "api")
                and call.args[call.args.index("--method") + 1] != "GET"
            )
            or call.args[:2] == ("gh", "variable")
        ]

    def dispatches(self) -> list[RecordedCall]:
        """Every workflow dispatch."""
        return self.runner.calls_to("gh", "api", "--method", "POST", DISPATCH_PATH)

    def signed_in(self, account: str = ACCOUNT_ID) -> None:
        """Queue STS's answer for `account` (`signed_in`)."""
        signed_in(self.aws, account)

    def stack_outputs(self, outputs: list[tuple[str, str]] | None = None) -> None:
        """Queue the app stack's outputs (`stack_outputs`)."""
        stack_outputs(self.aws, outputs)

    def domain_identity(self, *states: tuple[bool, str]) -> None:
        """Queue SES's domain identity, once for each state (`domain_identity`)."""
        domain_identity(self.aws, *states)

    def the_world_answers(self) -> None:
        """Queue AWS's answers for a whole run that finishes (`the_world_answers`)."""
        the_world_answers(self.aws)

    def output(self) -> str:
        """Everything the stage printed."""
        return self.stream.getvalue()


def signed_in(fake_aws: FakeAws, account: str = ACCOUNT_ID) -> None:
    """Queue STS's `GetCallerIdentity`.

    https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html
    """
    fake_aws.stubber("sts").add_response(
        "get_caller_identity",
        {
            "UserId": "AIDAEXAMPLEEXAMPLE",
            "Account": account,
            "Arn": f"arn:aws:iam::{account}:user/example",
        },
        {},
    )


def stack_outputs(fake_aws: FakeAws, outputs: list[tuple[str, str]] | None = None) -> None:
    """Queue CloudFormation's `DescribeStacks` for the app stack, with its DKIM outputs.

    https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DescribeStacks.html:
    `Stacks`, each with `StackName`, `CreationTime`, `StackStatus` and `Outputs` of
    `OutputKey` and `OutputValue`. SES gives the names and the targets with no final dot
    here, and one with a dot is read the same.
    """
    if outputs is None:
        outputs = []
        for number, (name, value) in enumerate(DKIM, start=1):
            outputs += [(f"DkimRecord{number}Name", name), (f"DkimRecord{number}Value", value)]
        outputs.append(("ApiDomainName", f"api.{DOMAIN}"))
    fake_aws.stubber("cloudformation").add_response(
        "describe_stacks",
        {
            "Stacks": [
                {
                    "StackName": "itinerarywatch-app",
                    "CreationTime": datetime(2026, 12, 13, tzinfo=UTC),
                    "StackStatus": "CREATE_COMPLETE",
                    "Outputs": [{"OutputKey": key, "OutputValue": value} for key, value in outputs],
                }
            ]
        },
        {"StackName": "itinerarywatch-app"},
    )


def domain_identity(fake_aws: FakeAws, *states: tuple[bool, str]) -> None:
    """Queue SES's `GetEmailIdentity` for the domain, once for each verified flag and status.

    https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html:
    `IdentityType`, `VerifiedForSendingStatus` and `DkimAttributes.Status`, one of
    `PENDING`, `SUCCESS`, `FAILED`, `TEMPORARY_FAILURE` and `NOT_STARTED`.
    """
    for verified, status in states:
        fake_aws.stubber("sesv2").add_response(
            "get_email_identity",
            {
                "IdentityType": "DOMAIN",
                "VerifiedForSendingStatus": verified,
                "DkimAttributes": {
                    "SigningEnabled": True,
                    "Status": status,
                    "Tokens": [name.split(".", 1)[0] for name, _ in DKIM],
                },
            },
            {"EmailIdentity": DOMAIN},
        )


def the_world_answers(fake_aws: FakeAws) -> None:
    """Queue AWS's answers for a whole run that finishes: the guard, the stack and SES."""
    signed_in(fake_aws)
    stack_outputs(fake_aws)
    domain_identity(fake_aws, (False, "PENDING"), (True, "SUCCESS"))


# The world whose clock `stage_deploy.utc_now` reads, the last built.
_WALLS: list[DeployWorld] = []


@pytest.fixture(autouse=True)
def _wall_clock(monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
    """`dispatched_at` is read from the rig's clock, from `T0`, never from the machine's."""
    monkeypatch.setattr(stage_deploy, "utc_now", lambda: _WALLS[-1].wall() if _WALLS else T0)
    yield
    _WALLS.clear()


def _no_cloudflare() -> Cloudflare:
    message = "The deploy stage MUST NOT call Cloudflare but through the DNS writer."
    raise AssertionError(message)


def build(
    tmp_path: Path,
    *,
    account_id: str | None = ACCOUNT_ID,
    records: dict[str, dict[str, str | int | bool | None]] | None = None,
    **world: Any,  # noqa: ANN401 - `DeployWorld`'s fields, each test names its own.
) -> Rig:
    """Build a rig; `world` gives `DeployWorld`'s fields, and `records` the saved stages."""
    runner = FakeRunner()
    clock = FakeClock()
    deploy_world = DeployWorld(runner, clock, **world)
    deploy_world.install()
    _WALLS.append(deploy_world)
    fake_aws = FakeAws()
    dns = FakeDnsWriter()
    web = Web()
    stream = io.StringIO()
    # The values are saved before a stage runs (D175), so a run's saved file holds them.
    saved = SavedState(
        values=owner_values().to_json(),
        account_id=account_id,
        stages=records if records is not None else stage_records(),
    )
    context = Context(
        values=owner_values(),
        saved=saved,
        saved_path=tmp_path / ".itinerarywatch" / "example.com.json",
        providers=Providers(
            aws=Aws(None, "eu-west-1", fake_aws.session_factory),
            gh=Gh(runner),
            clerk=Clerk(runner),
            cdk=Cdk(runner),
            cloudflare=_no_cloudflare,
            http=http_client(httpx.MockTransport(web.handle)),
        ),
        dry_run=False,
        out=Reporter(stream),
        sleep=clock.sleep,
        monotonic=clock.monotonic,
        dns_writer_factory=dns.factory,
    )
    return Rig(deploy_world, runner, fake_aws, dns, web, clock, context, stream)


def assert_nothing_private(text: str) -> None:
    """No address and no Clerk id is printed (D92, D184, 4), nor `npx`'s own lines."""
    assert ADDRESS not in text.lower()
    assert APP_ID not in text
    assert "npm notice" not in text
    assert "inv_" not in text
    assert "user_" not in text


# ---- The whole stage --------------------------------------------------------------------------


def test_the_stage_is_found_by_the_runner_under_its_name() -> None:
    """`lookup.py`'s convention: `stage_deploy.STAGE`, named `deploy`."""
    assert load_stage("deploy", "Summary.", "E0.10-T03-S01") is STAGE


def test_a_first_run_does_every_step_in_order(tmp_path: Path) -> None:
    """The variable once, the run watched, DKIM and DMARC, SES, the API, the web, the invitation."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    # The variable is set once, to the derived and checked instance, before the dispatch.
    sets = rig.runner.calls_to("gh", "variable", "set")
    assert len(sets) == 1
    assert sets[0].stdin is not None
    assert json.loads(sets[0].stdin) == instance()
    assert json.loads(sets[0].stdin)["webWorkerName"] == "itinerarywatch-web"
    assert rig.runner.calls.index(sets[0]) < rig.runner.calls.index(rig.dispatches()[0])
    assert len(rig.dispatches()) == 1
    # SES's DKIM records, then `_dmarc`, through the writer, so that each carries the mark.
    written = [(write.name, write.record_type, write.content) for write in rig.dns.writes]
    assert written == [
        *((name, "CNAME", value) for name, value in DKIM),
        (f"_dmarc.{DOMAIN}", "TXT", DMARC_POLICY),
    ]
    assert rig.dns.reads == [(f"_dmarc.{DOMAIN}", "deploy-dmarc")]
    # The API's 401, then the web app's 200.
    assert rig.web.requests == [API_URL, WEB_URL]
    # Clerk's invitation: the address, the admin's metadata, and no `redirect_url` (D204).
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    record = rig.record
    assert record[RECORD_RUN_ID] == RUN_ID
    assert record[RECORD_RUN_SUCCEEDED] is True
    assert record[RECORD_WEB_WORKER_DEPLOYED] is True
    assert record[RECORD_INVITATION_SENT] is True
    assert record[RECORD_RUN_SHA256] == instance_sha256(instance())
    assert record[RECORD_DISPATCHED_AT] == T0.isoformat()
    assert f"{API_URL} answers 401." in rig.output()
    rig.aws.assert_no_pending()
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())


def test_the_saved_record_holds_no_address_and_no_clerk_id(tmp_path: Path) -> None:
    """D92, D167, D223: the record holds ids, hashes and flags, and the settled admin address."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    # The settled address is in the owner's saved file only (D223), as `address_identity` was.
    assert saved.stages["deploy"][RECORD_ADMIN_ADDRESS] == ADDRESS
    text = json.dumps({**saved.stages["deploy"], RECORD_ADMIN_ADDRESS: None})
    assert ADDRESS not in text
    assert APP_ID not in text
    assert set(saved.stages["deploy"]) == {
        RECORD_ADMIN_ADDRESS,
        RECORD_DISPATCHED_AT,
        RECORD_RUN_ID,
        RECORD_RUN_SHA256,
        RECORD_RUN_SUCCEEDED,
        RECORD_WEB_WORKER_DEPLOYED,
        RECORD_INVITATION_SENT,
    }


def test_a_run_again_once_finished_changes_nothing(tmp_path: Path) -> None:
    """D167: no variable set, no dispatch, no record written, no invitation; only reads."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    calls = len(rig.runner.calls)
    writes = len(rig.dns.writes)
    rig.signed_in()
    rig.stack_outputs()
    rig.domain_identity((True, "SUCCESS"))
    STAGE.run(rig.context)
    assert len(rig.runner.calls_to("gh", "variable", "set")) == 1
    assert len(rig.dispatches()) == 1
    assert len(rig.world.invitation_bodies) == 1
    later = rig.runner.calls[calls:]
    # Clerk's two lists are read, which decide (D204), and nothing is written.
    asked = [call.args for call in later if call.args[:2] == ("npx", "--yes")]
    assert asked == [INVITATIONS_GET, USERS_GET]
    # The writer leaves a record already right: the same calls return the same ids.
    assert [write.name for write in rig.dns.writes[writes:]] == [name for name, _ in DKIM]
    assert "DMARC policy already in the zone" in rig.output()
    rig.aws.assert_no_pending()


# ---- The variable ----------------------------------------------------------------------------


def test_a_variable_already_held_is_not_set_again(tmp_path: Path) -> None:
    """D187: set once; GitHub already holding the same JSON is left as it is."""
    rig = build(tmp_path, variable=json.dumps(instance(), indent=2))
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.runner.calls_to("gh", "variable", "set") == []
    assert len(rig.dispatches()) == 1


def test_a_variable_holding_other_values_for_the_domain_is_replaced_and_says_so(
    tmp_path: Path,
) -> None:
    """D193, 2: the derived values are the truth; the output says the variable was replaced."""
    other = {**instance(), "webWorkerName": "itinerarywatch-web-old"}
    rig = build(tmp_path, variable=json.dumps(other))
    rig.the_world_answers()
    STAGE.run(rig.context)
    sets = rig.runner.calls_to("gh", "variable", "set")
    assert len(sets) == 1
    assert sets[0].stdin is not None
    assert json.loads(sets[0].stdin) == instance()
    assert (
        f"The repository variable ITINERARYWATCH_INSTANCE holds other values for {DOMAIN}; it is"
        " replaced with the derived ones."
    ) in rig.output()
    assert "itinerarywatch-web-old" not in rig.output()


def test_a_variable_for_another_domain_is_refused_and_nothing_is_written(
    tmp_path: Path,
) -> None:
    """D193, 2: another instance's fork; exit 3, naming both domains, and nothing is written."""
    other = {**instance(), "domain": "example.org"}
    rig = build(tmp_path, variable=json.dumps(other))
    rig.signed_in()
    with pytest.raises(CheckRefused) as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.REFUSED
    assert "example.org" in str(raised.value)
    assert f"not {DOMAIN}" in str(raised.value)
    assert rig.gh_writes() == []
    assert rig.record == {}


@pytest.mark.parametrize(
    "value",
    ["{not json", json.dumps(["a list"]), json.dumps({"region": "eu-west-1"}), '{"domain": ""}'],
)
def test_a_variable_whose_domain_cannot_be_read_is_refused_and_named_to_clear(
    tmp_path: Path, value: str
) -> None:
    """D193, 2: whose it is cannot be told; exit 3, naming what to clear and where, unwritten."""
    rig = build(tmp_path, variable=value)
    rig.signed_in()
    with pytest.raises(CheckRefused) as raised:
        STAGE.run(rig.context)
    words = str(raised.value)
    assert f"gh variable delete ITINERARYWATCH_INSTANCE --repo {FULL_NAME}" in words
    assert "Secrets and variables" in words
    assert value not in words
    assert rig.gh_writes() == []


def test_a_value_that_fails_the_instances_check_stops_before_anything_is_set(
    tmp_path: Path,
) -> None:
    """The epic's stage 7: `parse_instance` refuses it, and GitHub is not written (exit 3)."""
    records = stage_records()
    records["cloudflare"]["zone_id"] = "not-a-zone-id"
    rig = build(tmp_path, records=records)
    rig.signed_in()
    with pytest.raises(CheckRefused, match="cloudflareZoneId") as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.REFUSED
    assert rig.gh_writes() == []
    assert rig.record == {}


def test_a_stage_not_yet_recorded_is_named_and_nothing_is_written(tmp_path: Path) -> None:
    """Every derived value comes from an earlier stage's record; a gap names the stages."""
    records = stage_records()
    del records["clerk"]
    records["aws"] = {}
    rig = build(tmp_path, records=records)
    rig.signed_in()
    with pytest.raises(CheckRefused, match="aws, clerk"):
        STAGE.run(rig.context)
    assert rig.gh_writes() == []


def test_a_fork_other_than_the_recorded_one_is_refused(tmp_path: Path) -> None:
    """D179, 1: the deploy role trusts the recorded fork; another clone's is refused."""
    records = stage_records()
    records["github"]["github_repository_id"] = "99999"
    rig = build(tmp_path, records=records)
    rig.signed_in()
    with pytest.raises(CheckRefused, match=FULL_NAME) as stop:
        STAGE.run(rig.context)
    assert rig.gh_writes() == []
    run = "uv run itinerarywatch setup"
    words = f"run `{run} github --domain {DOMAIN}` again, then `{run} deploy --domain {DOMAIN}`."
    assert str(stop.value).endswith(words)


def test_another_account_is_refused_before_any_github_call(tmp_path: Path) -> None:
    """D168: the `aws` stage's guard comes first, and nothing else is read or written."""
    rig = build(tmp_path)
    rig.signed_in(OTHER_ACCOUNT_ID)
    with pytest.raises(CheckRefused, match=ACCOUNT_ID):
        STAGE.run(rig.context)
    assert rig.runner.calls == []
    rig.aws.assert_no_pending()


def test_no_account_recorded_is_refused_before_any_call(tmp_path: Path) -> None:
    """D168: the `aws` stage records the account first."""
    rig = build(tmp_path, account_id=None)
    with pytest.raises(CheckRefused, match="setup aws"):
        STAGE.run(rig.context)
    assert rig.runner.calls == []
    assert rig.aws.stubbers == {}


# ---- The run ----------------------------------------------------------------------------------


def test_a_run_past_its_limit_waits_and_the_next_run_takes_it_up(tmp_path: Path) -> None:
    """Exit 4 with the step; run again, the same run is watched on, and none is started."""
    rig = build(tmp_path, first_run_states=[("in_progress", None)])
    rig.signed_in()
    with pytest.raises(WaitingOnWorld) as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.WAITING_ON_WORLD
    assert raised.value.step == STEP_RUN
    assert "not started a second time" in str(raised.value)
    assert rig.clock.now >= RUN_LIMIT_SECONDS
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    assert saved.stages["deploy"][RECORD_RUN_ID] == RUN_ID
    assert saved.stages["deploy"][RECORD_RUN_SUCCEEDED] is False
    rig.world.runs[RUN_ID] = [("completed", "success")]
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert rig.record[RECORD_RUN_SUCCEEDED] is True
    assert "Taking up the deploy run already started" in rig.output()


def test_a_run_already_succeeded_for_the_variable_is_not_read_or_started(tmp_path: Path) -> None:
    """A run recorded as succeeded for the same variable is the deploy; GitHub is not asked."""
    records = stage_records()
    records["deploy"] = {
        RECORD_RUN_ID: RUN_ID - 1,
        RECORD_RUN_SHA256: instance_sha256(instance()),
        RECORD_RUN_SUCCEEDED: True,
    }
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.dispatches() == []
    assert rig.runner.calls_to("gh", "api", "--method", "GET", f"{BASE}/actions/runs/9000") == []


def test_a_succeeded_run_not_yet_recorded_as_such_is_taken_up(tmp_path: Path) -> None:
    """A run that succeeded after the last read is read once, and none is started."""
    records = stage_records()
    records["deploy"] = {
        RECORD_RUN_ID: RUN_ID - 1,
        RECORD_RUN_SHA256: instance_sha256(instance()),
        RECORD_RUN_SUCCEEDED: False,
    }
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.world.runs[RUN_ID - 1] = [("completed", "success")]
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.dispatches() == []
    assert rig.record[RECORD_RUN_SUCCEEDED] is True


def test_a_run_for_another_variable_is_not_taken_up(tmp_path: Path) -> None:
    """A run started for other values deploys them, so a new one is started for these."""
    records = stage_records()
    records["deploy"] = {
        RECORD_RUN_ID: RUN_ID - 1,
        RECORD_RUN_SHA256: "0" * 64,
        RECORD_RUN_SUCCEEDED: True,
    }
    rig = build(tmp_path, records=records)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert rig.record[RECORD_RUN_ID] == RUN_ID


def test_a_failed_run_stops_with_its_job_and_step_and_the_next_starts_anew(
    tmp_path: Path,
) -> None:
    """GitHub's words: the run, its job and its step (exit 6); run again, a new run starts."""
    failed = [
        {
            "id": 1,
            "name": "deploy",
            "status": "completed",
            "conclusion": "failure",
            "steps": [
                {"name": "Check out the repository", "conclusion": "success", "number": 2},
                {"name": "Assume the deploy role", "conclusion": "failure", "number": 4},
                {"name": "Set up uv", "conclusion": "skipped", "number": 5},
            ],
        },
        {"id": 2, "name": "web", "status": "completed", "conclusion": "skipped", "steps": []},
    ]
    rig = build(
        tmp_path,
        first_run_states=[("in_progress", None), ("completed", "failure")],
        failed_jobs=failed,
    )
    rig.signed_in()
    with pytest.raises(ProviderRefused) as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.PROVIDER_REFUSED
    assert raised.value.step == STEP_RUN
    words = str(raised.value)
    assert f"actions/runs/{RUN_ID} ended failure" in words
    assert "the job deploy ended failure at the step Assume the deploy role" in words
    assert "web" not in words.split("ended failure", 1)[1]
    assert rig.dns.writes == []
    rig.world.first_run_states = [("completed", "success")]
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 2  # noqa: PLR2004 - The failed run, then the new one.
    assert rig.record[RECORD_RUN_ID] == SECOND_RUN_ID


def test_a_dispatch_answer_without_a_run_id_finds_the_run_among_the_dispatched(
    tmp_path: Path,
) -> None:
    """D194: the run is looked for, and watched once it is listed; none is started again."""
    rig = build(tmp_path, dispatch_gives_id=False, listed_after=2)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert len(rig.runner.calls_to("gh", "api", "--method", "GET", RUNS_PATH)) == 3  # noqa: PLR2004
    assert rig.record[RECORD_RUN_ID] == RUN_ID
    assert rig.record[RECORD_RUN_SUCCEEDED] is True
    assert f"Found the run the deploy's dispatch started, the run {RUN_ID}." in rig.output()


def test_dispatched_at_is_saved_before_the_dispatch(tmp_path: Path) -> None:
    """D194: the saved file holds `dispatched_at`, and no run, as the dispatch is sent."""
    rig = build(tmp_path)
    seen: list[dict[str, object]] = []

    def dispatch(call: RecordedCall) -> CommandResult:
        saved = SavedState.load(rig.context.saved_path)
        assert saved is not None
        seen.append(dict(saved.stages["deploy"]))
        return rig.world._dispatch(call)  # noqa: SLF001 - The world's own answer, after the look.

    rig.runner.answer(["gh", "api", "--method", "POST", DISPATCH_PATH], dispatch)
    rig.the_world_answers()
    STAGE.run(rig.context)
    (record,) = seen
    assert record[RECORD_DISPATCHED_AT] == T0.isoformat()
    assert RECORD_RUN_ID not in record


def test_a_lost_run_not_listed_within_the_window_waits_and_is_not_dispatched_again(
    tmp_path: Path,
) -> None:
    """Exit 4 past the window, with `dispatched_at` kept and no second dispatch in the run."""
    rig = build(tmp_path, dispatch_gives_id=False, starts_run=False)
    rig.signed_in()
    with pytest.raises(WaitingOnWorld) as raised:
        STAGE.run(rig.context)
    assert raised.value.step == STEP_RUN
    assert "starts the deploy anew only if there is still none" in str(raised.value)
    assert len(rig.dispatches()) == 1
    assert rig.clock.now >= FIND_WINDOW_SECONDS
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    assert saved.stages["deploy"][RECORD_DISPATCHED_AT] == T0.isoformat()
    assert RECORD_RUN_ID not in saved.stages["deploy"]


def _dispatch_recorded(seconds_ago: float) -> dict[str, dict[str, str | int | bool | None]]:
    # The records of a run that dispatched `seconds_ago` before `T0`, and lost the run's id.
    records = stage_records()
    records["deploy"] = {
        RECORD_DISPATCHED_AT: (T0 - timedelta(seconds=seconds_ago)).isoformat(),
        RECORD_RUN_SHA256: instance_sha256(instance()),
        RECORD_RUN_SUCCEEDED: False,
    }
    return records


def test_a_stale_dispatch_with_no_run_is_dispatched_again_and_says_so(tmp_path: Path) -> None:
    """D194, 1: older than the window with no run listed, it never started; one is started."""
    records = _dispatch_recorded(FIND_WINDOW_SECONDS + 1)
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert len(rig.runner.calls_to("gh", "api", "--method", "GET", RUNS_PATH)) == 1
    assert "so it never started; the deploy is started anew" in rig.output()
    assert rig.record[RECORD_RUN_ID] == RUN_ID
    assert rig.record[RECORD_DISPATCHED_AT] == T0.isoformat()


def test_a_fresh_dispatch_is_looked_for_and_not_dispatched_again(tmp_path: Path) -> None:
    """D194, 1: within the window its run is waited for, and taken up once it is listed."""
    records = _dispatch_recorded(30)
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.world.runs[RUN_ID - 1] = [("completed", "success")]
    rig.world.created[RUN_ID - 1] = T0 - timedelta(seconds=28)
    rig.world.dispatched.add(RUN_ID - 1)
    rig.world.listed_after = 2
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.dispatches() == []
    assert rig.record[RECORD_RUN_ID] == RUN_ID - 1
    assert rig.record[RECORD_RUN_SUCCEEDED] is True


def test_a_fresh_dispatch_with_no_run_waits_out_its_window_before_one_is_started(
    tmp_path: Path,
) -> None:
    """D194, 1: none is dispatched until the window after `dispatched_at` has passed."""
    records = _dispatch_recorded(60)
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.the_world_answers()
    STAGE.run(rig.context)
    (dispatch,) = rig.dispatches()
    reads = rig.runner.calls_to("gh", "api", "--method", "GET", RUNS_PATH)
    assert rig.runner.calls.index(reads[-1]) < rig.runner.calls.index(dispatch)
    assert rig.clock.sleeps[: len(reads) - 1] == [10.0] * (len(reads) - 1)
    assert sum(rig.clock.sleeps[: len(reads) - 1]) >= FIND_WINDOW_SECONDS - 60


@pytest.mark.parametrize(
    ("before", "found"),
    [(CLOCK_ALLOWANCE_SECONDS, "found"), (CLOCK_ALLOWANCE_SECONDS + 1, "not found")],
)
def test_a_run_created_up_to_the_allowance_before_dispatched_at_is_found(
    tmp_path: Path, before: int, found: str
) -> None:
    """D194, 2: up to 60 seconds before `dispatched_at` is the dispatch's run; older is not."""
    records = _dispatch_recorded(0)
    rig = build(tmp_path, records=records, variable=json.dumps(instance()))
    rig.world.runs[RUN_ID - 1] = [("completed", "success")]
    rig.world.created[RUN_ID - 1] = T0 - timedelta(seconds=before)
    rig.the_world_answers()
    STAGE.run(rig.context)
    if found == "found":
        assert rig.dispatches() == []
        assert rig.record[RECORD_RUN_ID] == RUN_ID - 1
    else:
        assert len(rig.dispatches()) == 1
        assert rig.record[RECORD_RUN_ID] == RUN_ID


def test_a_dispatch_refused_with_a_client_error_clears_dispatched_at(tmp_path: Path) -> None:
    """GitHub's 4xx started nothing, so there is nothing to look for next time (exit 6)."""
    rig = build(tmp_path)
    rig.runner.answer(
        ["gh", "api", "--method", "POST", DISPATCH_PATH],
        CommandResult(1, "", "gh: Workflow does not have 'workflow_dispatch' trigger (HTTP 422)"),
    )
    rig.signed_in()
    with pytest.raises(ProviderRefused, match="HTTP 422"):
        STAGE.run(rig.context)
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    assert RECORD_DISPATCHED_AT not in saved.stages["deploy"]
    assert RECORD_RUN_ID not in saved.stages["deploy"]


def test_a_dispatch_failing_on_the_way_keeps_dispatched_at_and_the_next_run_finds_it(
    tmp_path: Path,
) -> None:
    """D194, 1: a timeout MAY have started the run, so the next run looks before it dispatches."""
    rig = build(tmp_path)

    def timed_out(call: RecordedCall) -> CommandResult:
        rig.world._dispatch(call)  # noqa: SLF001 - GitHub started the run; its answer was lost.
        words = (
            'Post "https://api.github.com/repos/example/dispatches": net/http: request canceled'
            " (Client.Timeout exceeded while awaiting headers)"
        )
        return CommandResult(1, "", words)

    rig.runner.answer(["gh", "api", "--method", "POST", DISPATCH_PATH], timed_out)
    rig.signed_in()
    with pytest.raises(ProviderRefused, match="request canceled"):
        STAGE.run(rig.context)
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    assert saved.stages["deploy"][RECORD_DISPATCHED_AT] == T0.isoformat()
    rig.clock.sleep(30)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert rig.record[RECORD_RUN_ID] == RUN_ID
    assert rig.record[RECORD_RUN_SUCCEEDED] is True


def test_the_search_never_takes_the_run_the_new_dispatch_replaced(tmp_path: Path) -> None:
    """The failed run before it, created within the 60 seconds' allowance, is not the new one."""
    records = stage_records()
    records["deploy"] = {
        RECORD_RUN_ID: RUN_ID - 1,
        RECORD_RUN_SHA256: instance_sha256(instance()),
        RECORD_RUN_SUCCEEDED: False,
    }
    rig = build(
        tmp_path,
        records=records,
        variable=json.dumps(instance()),
        dispatch_gives_id=False,
        listed_after=1,
    )
    rig.world.runs[RUN_ID - 1] = [("completed", "failure")]
    rig.world.created[RUN_ID - 1] = T0 - timedelta(seconds=30)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    # The first read lists the replaced run alone, within the allowance, and it is passed over.
    assert len(rig.runner.calls_to("gh", "api", "--method", "GET", RUNS_PATH)) == 2  # noqa: PLR2004
    assert rig.record[RECORD_RUN_ID] == RUN_ID
    assert rig.record[RECORD_RUN_SUCCEEDED] is True
    assert "superseded_run_id" not in rig.record


def test_a_recorded_run_github_no_longer_has_is_dispatched_anew(tmp_path: Path) -> None:
    """A 404 for the recorded run clears it and starts a new one, as a 404 for the variable does."""
    records = stage_records()
    records["deploy"] = {
        RECORD_RUN_ID: RUN_ID - 1,
        RECORD_DISPATCHED_AT: (T0 - timedelta(days=1)).isoformat(),
        RECORD_RUN_SHA256: instance_sha256(instance()),
        RECORD_RUN_SUCCEEDED: False,
    }
    rig = build(tmp_path, records=records, variable=json.dumps(instance()), gone={RUN_ID - 1})
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.dispatches()) == 1
    assert rig.record[RECORD_RUN_ID] == RUN_ID
    assert rig.record[RECORD_DISPATCHED_AT] == T0.isoformat()
    assert f"GitHub no longer has the deploy run {RUN_ID - 1}" in rig.output()


def test_a_run_completed_with_no_conclusion_says_so(tmp_path: Path) -> None:
    """GitHub's `conclusion` is null; the words say it ended with none (exit 6)."""
    rig = build(tmp_path, first_run_states=[("completed", None)])
    rig.signed_in()
    with pytest.raises(ProviderRefused) as raised:
        STAGE.run(rig.context)
    assert f"actions/runs/{RUN_ID} ended with no conclusion." in str(raised.value)
    assert "None" not in str(raised.value)


# ---- SES's records ----------------------------------------------------------------------------


def test_a_dmarc_policy_already_in_the_zone_is_left(tmp_path: Path) -> None:
    """D184, 1: one `v=DMARC1` record there, as Clerk's stage may have written, is not touched."""
    rig = build(tmp_path)
    rig.dns.others[f"_dmarc.{DOMAIN}"] = ['"v=DMARC1; p=quarantine"']
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert [write.record_type for write in rig.dns.writes] == ["CNAME", "CNAME", "CNAME"]


def test_a_txt_at_dmarc_that_is_no_policy_waits_on_the_owner(tmp_path: Path) -> None:
    """D184, 1: another TXT record at `_dmarc` stops the run with exit 5, naming it."""
    rig = build(tmp_path)
    rig.dns.others[f"_dmarc.{DOMAIN}"] = ['"some other text"']
    rig.signed_in()
    rig.stack_outputs()
    with pytest.raises(WaitingOnOwner, match="some other text"):
        STAGE.run(rig.context)


def test_dkim_outputs_with_a_final_dot_are_written_without_it(tmp_path: Path) -> None:
    """A name or a target written with DNS's final dot is the same record."""
    rig = build(tmp_path)
    outputs: list[tuple[str, str]] = []
    for number, (name, value) in enumerate(DKIM, start=1):
        outputs += [(f"DkimRecord{number}Name", name + "."), (f"DkimRecord{number}Value", value)]
    rig.signed_in()
    rig.stack_outputs(outputs)
    rig.domain_identity((True, "SUCCESS"))
    STAGE.run(rig.context)
    assert [write.name for write in rig.dns.writes[:3]] == [name for name, _ in DKIM]


def test_a_missing_dkim_output_is_refused_with_its_name(tmp_path: Path) -> None:
    """An app stack with no DKIM output cannot be verified; the output is named (exit 6)."""
    rig = build(tmp_path)
    rig.signed_in()
    rig.stack_outputs([("DkimRecord1Name", DKIM[0][0])])
    with pytest.raises(ProviderRefused, match="DkimRecord1Value"):
        STAGE.run(rig.context)
    assert rig.dns.writes == []


def test_ses_dkim_failed_is_refused_naming_both_causes_and_each_ones_steps(
    tmp_path: Path,
) -> None:
    """D193, 3: a record wrong or proxied, or SES's 72 hours lapsed; exit 6."""
    rig = build(tmp_path)
    rig.signed_in()
    rig.stack_outputs()
    rig.domain_identity((False, "FAILED"))
    with pytest.raises(ProviderRefused, match="FAILED") as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.PROVIDER_REFUSED
    words = str(raised.value)
    assert "wrong or proxied" in words
    assert "72 hours" in words
    assert "DNS only" in words
    assert "restart the domain's DKIM verification from its identity's page in SES's console" in (
        words
    )
    assert words.rstrip().endswith("Then run the command again.")
    assert RECORD_WEB_WORKER_DEPLOYED not in rig.record


def test_ses_not_verified_within_the_limit_waits_with_the_step(tmp_path: Path) -> None:
    """Exit 4 with the step, once the limit has passed, reading every 30 seconds."""
    rig = build(tmp_path)
    rig.signed_in()
    rig.stack_outputs()
    reads = int(SES_LIMIT_SECONDS // 30) + 1
    rig.domain_identity(*[(False, "PENDING")] * reads)
    with pytest.raises(WaitingOnWorld) as raised:
        STAGE.run(rig.context)
    assert raised.value.step == STEP_SES_DOMAIN
    assert "PENDING" in str(raised.value)
    rig.aws.assert_no_pending()


# ---- The API and the web app ------------------------------------------------------------------


def test_the_checks_wait_through_a_name_that_does_not_resolve_yet(tmp_path: Path) -> None:
    """A failure to connect, or another status, is waited through until the wanted one."""
    rig = build(tmp_path)
    rig.web.answers[API_URL] = [httpx.ConnectError, 403, 401]
    rig.web.answers[WEB_URL] = [httpx.ConnectError, 200]
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.web.requests == [API_URL, API_URL, API_URL, WEB_URL, WEB_URL]
    assert rig.record[RECORD_WEB_WORKER_DEPLOYED] is True


def test_an_api_that_never_answers_401_waits_and_records_no_worker(tmp_path: Path) -> None:
    """Exit 4 with the step past the limit; the web app is not read, and nothing is recorded."""
    rig = build(tmp_path)
    rig.web.answers[API_URL] = [httpx.ConnectError]
    rig.the_world_answers()
    with pytest.raises(WaitingOnWorld) as raised:
        STAGE.run(rig.context)
    assert raised.value.step == STEP_API
    assert "ConnectError" in str(raised.value)
    assert WEB_URL not in rig.web.requests
    assert RECORD_WEB_WORKER_DEPLOYED not in rig.record
    assert rig.world.invitation_bodies == []
    assert rig.clock.now >= HTTP_LIMIT_SECONDS


# ---- Clerk's invitation -----------------------------------------------------------------------


@pytest.mark.parametrize("status", ["pending", "accepted"])
def test_an_invitation_already_held_is_not_sent_again(tmp_path: Path, status: str) -> None:
    """One pending or accepted for the address, in any case, is the invitation; it is recorded."""
    held = {
        "object": "invitation",
        "id": "inv_example000000000000000001",
        "email_address": "Admin@Example.com",
        "public_metadata": {"admin": True},
        "status": status,
        "created_at": 1765584000000,
        "updated_at": 1765584000000,
    }
    rig = build(tmp_path, invitations=[held])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert_nothing_private(rig.output())


def test_an_expired_invitation_does_not_count(tmp_path: Path) -> None:
    """An expired one leaves the address with none, so one is sent."""
    expired = {"email_address": ADDRESS, "status": "expired"}
    rig = build(tmp_path, invitations=[expired])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.world.invitation_bodies) == 1


# An email address's `verification` as `GetUserList` gives it: null or an object whose `status` is
# `unverified`, `verified`, `failed`, `expired` or `transferable` (Clerk's Backend API
# specification, the `EmailAddress` schema and its `verification_*` variants, read 2026-12-16:
# https://github.com/clerk/openapi-specs/blob/b6cf4ee/bapi/2026-08-20.yml).
VERIFIED: dict[str, object] = {
    "object": "verification_otp",
    "status": "verified",
    "strategy": "email_code",
    "attempts": None,
    "expire_at": None,
}
# `verification_admin` has the one status, `verified`: an address an admin made verified.
VERIFIED_BY_ADMIN: dict[str, object] = {
    "object": "verification_admin",
    "status": "verified",
    "strategy": "admin",
}
UNVERIFIED: dict[str, object] = {**VERIFIED, "status": "unverified"}
# A `verification` left out of the address, where `None` is Clerk's null.
MISSING = object()


def _address(address: str, verification: object = VERIFIED) -> dict[str, object]:
    # An `EmailAddress` as the users' list holds it; `MISSING` leaves `verification` out.
    entry: dict[str, object] = {"id": "idn_example0000", "email_address": address}
    if verification is not MISSING:
        entry["verification"] = verification
    return entry


def _user(
    metadata: dict[str, object] | None = None,
    *,
    address: str = "ADMIN@example.com",
    user_id: str = USER_ID,
    verification: object = VERIFIED,
) -> dict[str, object]:
    # A user as `GetUserList` lists it, with the admin's address in another case, verified unless
    # `verification` says otherwise (D225).
    return {
        "object": "user",
        "id": user_id,
        "public_metadata": metadata if metadata is not None else {},
        "email_addresses": [_address(address, verification)],
    }


def test_a_user_already_holding_the_address_is_made_an_admin_and_not_invited(
    tmp_path: Path,
) -> None:
    """D191, 1: `{"admin": true}` merged into its metadata, on standard input; no invitation."""
    rig = build(tmp_path, users=[_user({"plan": "example"})])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    (patch,) = rig.runner.calls_to(*USER_PATCH)
    assert patch.stdin is not None
    assert json.loads(patch.stdin) == {"public_metadata": {"admin": True}}
    assert rig.world.users[0]["public_metadata"] == {"plan": "example", "admin": True}
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert RECORD_INVITATION_SENT not in rig.record
    assert "it is now an admin" in rig.output()
    assert "docs/setup.md 5.6" not in rig.output()
    assert "by hand" not in rig.output()
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())


def test_a_user_that_is_an_admin_already_is_left_as_it_is(tmp_path: Path) -> None:
    """D191, 1: nothing is written when its `public_metadata.admin` is already true."""
    rig = build(tmp_path, users=[_user({"admin": True})])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.world.invitation_bodies == []
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert_nothing_private(rig.output())


def test_a_user_with_a_pending_invitation_too_is_made_an_admin_and_not_invited(
    tmp_path: Path,
) -> None:
    """D191, 1: the user decides; a pending invitation is not sent again either."""
    pending = {"email_address": ADDRESS, "status": "pending"}
    rig = build(tmp_path, users=[_user()], invitations=[pending])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.runner.calls_to(*USER_PATCH)) == 1
    assert rig.world.invitation_bodies == []


def test_a_merge_whose_answer_is_no_admin_is_refused(tmp_path: Path) -> None:
    """Clerk's answer is the user; one without the flag did not take, so nothing is recorded."""
    rig = build(tmp_path, users=[_user()])
    rig.runner.answer(list(USER_PATCH), _clerk_ok(_user()))
    rig.the_world_answers()
    with pytest.raises(ProviderRefused, match="admin") as raised:
        STAGE.run(rig.context)
    assert raised.value.step == "deploy-admin"
    assert_nothing_private(str(raised.value))
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record


@pytest.mark.parametrize("user_id", [None, "user_x/../y", "user_x&y"])
def test_a_user_id_missing_or_malformed_is_refused_with_no_merge(
    tmp_path: Path, user_id: str | None
) -> None:
    """The id goes into the metadata's path, so one not of Clerk's form stops it (exit 6)."""
    user = _user()
    if user_id is None:
        del user["id"]
    else:
        user["id"] = user_id
    rig = build(tmp_path, users=[user])
    rig.the_world_answers()
    with pytest.raises(ProviderRefused) as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.PROVIDER_REFUSED
    assert raised.value.step == "deploy-admin"
    assert not any("PATCH" in call.args for call in rig.runner.calls)
    assert rig.world.invitation_bodies == []
    assert_nothing_private(str(raised.value))
    assert_nothing_private(rig.output())
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record


@pytest.mark.parametrize("full", ["invitations", "users"])
def test_a_list_that_comes_back_full_stops_before_any_write(tmp_path: Path, full: str) -> None:
    """D191, 2: 500 entries MAY hide the address; exit 3, and nothing is sent or merged."""
    filler: list[dict[str, object]] = [
        {"email_address": f"someone{number}@example.com", "status": "pending"}
        for number in range(500)
    ]
    invitations = filler if full == "invitations" else []
    rig = build(tmp_path, invitations=invitations, users=filler if full == "users" else [_user()])
    rig.the_world_answers()
    with pytest.raises(CheckRefused, match=f"500 {full} or more") as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.REFUSED
    assert rig.world.invitation_bodies == []
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert RECORD_INVITATION_SENT not in rig.record
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record


def _already_invited() -> dict[str, dict[str, str | int | bool | None]]:
    # The records of an instance whose invitation an earlier run sent.
    return {**stage_records(), "deploy": {RECORD_INVITATION_SENT: True}}


def test_the_sent_line_tells_the_owner_the_fallbacks_come_first(tmp_path: Path) -> None:
    """D204: the fallbacks before accepting, then the password; no line leads to the web app."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    (line,) = [line for line in rig.output().splitlines() if "an invitation, as an admin" in line]
    assert "three redirect fallbacks" in line
    assert "docs/setup.md 4.1" in line
    assert line.index("fallbacks") < line.index("Then accept it, and sign up with a password")
    assert WEB_URL not in line


@pytest.mark.parametrize(
    ("status", "words"),
    [
        ("pending", "that is pending; no other is sent"),
        # D223: an accepted invitation with no user says so, so a deleted admin is not missed.
        ("accepted", "was accepted, and no user holds that address now; no other is sent"),
    ],
)
def test_an_invitation_saved_as_sent_and_still_held_is_not_sent_again(
    tmp_path: Path, status: str, words: str
) -> None:
    """D204: Clerk's list says it stands, so none is sent."""
    held = {"email_address": "Admin@Example.com", "status": status}
    rig = build(tmp_path, records=_already_invited(), invitations=[held])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert words in rig.output()
    assert_nothing_private(rig.output())


@pytest.mark.parametrize(
    "invitations",
    [
        # `ListInvitations` lists no revoked one, so a revoked one is most likely just missing.
        pytest.param([], id="revoked-and-not-listed"),
        pytest.param([{"email_address": ADDRESS, "status": "revoked"}], id="revoked"),
        pytest.param([{"email_address": ADDRESS, "status": "expired"}], id="expired"),
    ],
)
def test_an_invitation_saved_as_sent_but_revoked_or_expired_is_replaced(
    tmp_path: Path, invitations: list[dict[str, object]]
) -> None:
    """D204: the saved flag does not stop a new one."""
    rig = build(tmp_path, records=_already_invited(), invitations=invitations)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    assert rig.record[RECORD_INVITATION_SENT] is True
    for call in rig.runner.calls:
        assert not any(ADDRESS in argument.lower() for argument in call.args), call.args
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())


@pytest.mark.parametrize("admin", [True, False])
def test_an_invitation_saved_as_sent_and_a_user_with_the_address_makes_it_the_admin(
    tmp_path: Path, *, admin: bool
) -> None:
    """D204, D191, 1: the user decides; it is merged into only when it is no admin yet."""
    accepted = {"email_address": ADDRESS, "status": "accepted"}
    user = _user({"admin": True} if admin else None)
    rig = build(tmp_path, records=_already_invited(), invitations=[accepted], users=[user])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert len(rig.runner.calls_to(*USER_PATCH)) == (0 if admin else 1)
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert_nothing_private(rig.output())


@pytest.mark.parametrize("full", ["invitations", "users"])
def test_a_full_list_finishes_once_the_invitation_is_saved_as_sent(
    tmp_path: Path, full: str
) -> None:
    """D204: either list full, whatever the other holds, says it was sent; no exit 3, no write."""
    filler: list[dict[str, object]] = [
        {"email_address": f"someone{number}@example.com", "status": "pending"}
        for number in range(500)
    ]
    world: dict[str, Any] = (
        {"invitations": filler, "users": [_user()]}
        if full == "invitations"
        else {"users": filler, "invitations": [{"email_address": ADDRESS, "status": "expired"}]}
    )
    rig = build(tmp_path, records=_already_invited(), **world)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record
    assert "The first admin's invitation was already sent" in rig.output()
    assert f"500 {full} or more" in rig.output()
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())


def test_the_address_is_never_put_on_the_command_line(tmp_path: Path) -> None:
    """D168, D92: it goes on standard input only, and the lists are matched in the command."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    for call in rig.runner.calls:
        assert not any(ADDRESS in argument.lower() for argument in call.args), call.args
    (post,) = rig.runner.calls_to(*INVITATIONS_POST)
    assert post.stdin is not None
    assert json.loads(post.stdin)["email_address"] == ADDRESS
    assert post.env == {"CLERK_TELEMETRY_DISABLED": "1"}


def test_clerk_not_signed_in_waits_on_the_owner_with_the_pinned_sign_in(tmp_path: Path) -> None:
    """D182, D188: exit 5, naming `npx --yes clerk@4.7.1 auth login`; nothing is recorded."""
    rig = build(tmp_path, signed_in=False)
    rig.the_world_answers()
    with pytest.raises(WaitingOnOwner) as raised:
        STAGE.run(rig.context)
    assert raised.value.code is ExitCode.WAITING_ON_OWNER
    assert CLERK_SIGN_IN in str(raised.value)
    assert_nothing_private(str(raised.value))
    assert RECORD_INVITATION_SENT not in rig.record
    assert rig.record[RECORD_WEB_WORKER_DEPLOYED] is True


def test_clerk_refusing_the_invitation_stops_with_its_words(tmp_path: Path) -> None:
    """D171: Clerk's own words, from its error body on standard output (exit 6)."""
    rig = build(tmp_path)
    body = {"errors": [{"code": "form_param_invalid", "message": "is invalid"}]}
    rig.runner.answer(
        list(INVITATIONS_POST),
        CommandResult(1, json.dumps(body), f"{NPM_NOTICE}\nHTTP 422\n"),
    )
    rig.the_world_answers()
    with pytest.raises(ProviderRefused, match="is invalid") as raised:
        STAGE.run(rig.context)
    assert_nothing_private(str(raised.value))
    assert RECORD_INVITATION_SENT not in rig.record


def test_no_clerk_application_recorded_is_refused(tmp_path: Path) -> None:
    """The invitation needs the `clerk` stage's application."""
    records = stage_records()
    del records["clerk"]["app_id"]
    rig = build(tmp_path, records=records)
    rig.the_world_answers()
    with pytest.raises(CheckRefused, match="setup clerk"):
        STAGE.run(rig.context)


# ---- The first admin, read from Clerk (E0.11-T01-S02, D223) -----------------------------------

# An address given after `ADDRESS` is settled, and the ids of users that are not `USER_ID`.
NEW = "new-admin@example.com"
EARLIER_ID = "user_earlier00000000000000"
NEW_ID = "user_newadmin000000000000000"
CLERK_READS = [INVITATIONS_GET, USERS_GET]
FULL = 500


def _filler(count: int = FULL) -> list[dict[str, object]]:
    return [
        {"email_address": f"someone{number}@example.com", "status": "pending"}
        for number in range(count)
    ]


def _full_users() -> list[dict[str, object]]:
    return [
        _user(address=f"someone{number}@example.com", user_id=f"user_{number}")
        for number in range(FULL)
    ]


def _held(address: str, status: str = "pending") -> dict[str, object]:
    # An invitation as `ListInvitations` lists it (bapi/2026-08-20.yml at b6cf4ee).
    return {"object": "invitation", "email_address": address, "status": status}


def _settled(tmp_path: Path, **world: Any) -> Rig:  # noqa: ANN401 - `DeployWorld`'s fields.
    # A rig after one whole run for `ADDRESS`; `world` is Clerk's state for that run.
    rig = build(tmp_path, **world)
    rig.the_world_answers()
    STAGE.run(rig.context)
    return rig


def _given(rig: Rig, address: str) -> None:
    # `admin_email` changed: the address the command is given now.
    rig.context.values = dataclasses.replace(rig.context.values, admin_email=address)


def _again(rig: Rig) -> None:
    # Queue what a second whole run reads from AWS, and run it.
    rig.signed_in()
    rig.stack_outputs()
    rig.domain_identity((True, "SUCCESS"))
    STAGE.run(rig.context)


def _private(text: str) -> None:
    assert_nothing_private(text)
    assert NEW not in text.lower()


def test_an_address_changed_after_an_admin_user_exists_is_invited_and_the_earlier_one_kept(
    tmp_path: Path,
) -> None:
    """D223: Clerk's lists decide, so the new address is invited; the earlier admin stays one."""
    earlier = _user({"admin": True}, user_id=EARLIER_ID)
    rig = _settled(tmp_path, users=[earlier])
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    _given(rig, NEW)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert rig.world.invitation_bodies == [{**INVITATION_BODY, "email_address": NEW}]
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert earlier["public_metadata"] == {"admin": True}, "Nothing removes the earlier admin"
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record, "The earlier flag does not vouch"
    (line,) = [line for line in rig.output().splitlines() if "admin_email changed" in line]
    assert "keeps its admin rights" in line
    assert "removes none" in line
    assert "Users" in line
    _private(rig.output())
    assert_lines_capitalized(rig.output())


def test_an_address_changed_after_an_invitation_was_sent_is_invited_too(tmp_path: Path) -> None:
    """D223: the earlier invitation is still pending in Clerk, and the line says so."""
    rig = _settled(tmp_path)
    assert rig.record[RECORD_INVITATION_SENT] is True
    _given(rig, NEW)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert rig.world.invitation_bodies == [
        INVITATION_BODY,
        {**INVITATION_BODY, "email_address": NEW},
    ]
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    (line,) = [line for line in rig.output().splitlines() if "admin_email changed" in line]
    assert "keeps its pending invitation" in line
    assert "admin rights" not in line
    _private(rig.output())


def test_a_changed_address_whose_user_exists_is_made_an_admin_and_the_flags_are_written_anew(
    tmp_path: Path,
) -> None:
    """D223: a user for the new address is made an admin; the invitation flag is not carried."""
    rig = _settled(tmp_path)
    rig.world.users.append(_user(address=NEW.upper()))
    _given(rig, NEW)
    _again(rig)
    assert len(rig.world.invitation_bodies) == 1, "Only the first run's invitation"
    assert len(rig.runner.calls_to(*USER_PATCH)) == 1
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert RECORD_INVITATION_SENT not in rig.record
    assert "keeps its pending invitation" in rig.output()
    _private(rig.output())


def test_the_earlier_line_is_said_only_when_the_lists_show_it(tmp_path: Path) -> None:
    """D223: an earlier admin that is gone, or an invitation revoked, leaves nothing to say."""
    rig = _settled(tmp_path)
    rig.world.invitations.clear()
    _given(rig, NEW)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert "admin_email changed" not in rig.output()
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    # The same address again says nothing either.
    _again(rig)
    assert "admin_email changed" not in rig.output()


def test_one_user_that_holds_both_addresses_is_not_called_an_earlier_admin(tmp_path: Path) -> None:
    """The admin added the new address to their own Clerk user: there is no right to take away."""
    both = _user({"admin": True})
    rig = _settled(tmp_path, users=[both])
    entries = both["email_addresses"]
    assert isinstance(entries, list)
    # A user's `email_addresses` is a list (`User`, bapi/2026-08-20.yml at b6cf4ee).
    entries.append(_address(NEW))
    _given(rig, NEW)
    _again(rig)
    assert rig.world.invitation_bodies == []
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    assert "admin_email changed" not in rig.output()


def test_an_earlier_address_that_holds_no_right_now_is_not_said_to_keep_one(tmp_path: Path) -> None:
    """Its user's rights were taken away by hand, and its invitation was accepted: no line."""
    rig = _settled(tmp_path)
    rig.world.invitations[0]["status"] = "accepted"
    rig.world.users.append(_user({"plan": "example"}, user_id=EARLIER_ID))
    _given(rig, NEW)
    _again(rig)
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    assert "admin_email changed" not in rig.output()


@pytest.mark.parametrize("order", [("pending", "accepted"), ("accepted", "pending")])
def test_a_pending_invitation_wins_over_an_accepted_one_whatever_the_order(
    tmp_path: Path, order: tuple[str, str]
) -> None:
    """A deleted admin invited again by hand is invited: for the address, and for an earlier one."""
    rig = _settled(tmp_path, invitations=[_held(ADDRESS, status) for status in order])
    assert rig.world.invitation_bodies == []
    assert "that is pending; no other is sent" in rig.output()
    assert "the invitation is pending" in _status(rig).detail
    _given(rig, NEW)
    _again(rig)
    assert "keeps its pending invitation" in rig.output()


def test_an_admin_set_on_a_user_that_is_gone_is_not_taken_for_done(tmp_path: Path) -> None:
    """D223: the saved flag alone no longer ends the stage; with the user gone, one is invited."""
    rig = _settled(tmp_path, users=[_user({"admin": True})])
    rig.world.users.clear()
    _again(rig)
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record


@pytest.mark.parametrize(
    "after",
    [
        pytest.param(lambda world: world.invitations.clear(), id="revoked"),
        pytest.param(
            lambda world: world.invitations.__setitem__(0, _held(ADDRESS, "expired")), id="expired"
        ),
    ],
)
def test_an_invitation_revoked_or_expired_after_a_run_is_replaced_by_the_next(
    tmp_path: Path, after: Callable[[DeployWorld], object]
) -> None:
    """D204, D223: `ListInvitations` leaves a revoked one out, and an expired one is `expired`."""
    rig = _settled(tmp_path)
    after(rig.world)
    _again(rig)
    assert rig.world.invitation_bodies == [INVITATION_BODY, INVITATION_BODY]
    assert rig.record[RECORD_INVITATION_SENT] is True
    _private(rig.output())


def test_an_accepted_invitation_with_no_user_is_done_and_says_so(tmp_path: Path) -> None:
    """D223: none is sent, but the words say no user holds the address, so a deleted admin shows."""
    rig = _settled(tmp_path)
    rig.world.invitations[0]["status"] = "accepted"
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert len(rig.world.invitation_bodies) == 1
    assert "was accepted, and no user holds that address now" in rig.output()
    assert UNVERIFIED_LINE not in rig.output()
    _private(rig.output())


def test_a_run_reads_both_lists_before_any_write(tmp_path: Path) -> None:
    """D191, 2: the two reads come first, then the one write."""
    rig = _settled(tmp_path, users=[_user({"plan": "example"})])
    clerk = [call.args for call in rig.runner.calls if call.args[:2] == ("npx", "--yes")]
    assert clerk == [INVITATIONS_GET, USERS_GET, USER_PATCH]


# A list that comes back full (D204, D223): the saved flag finishes it only for the recorded
# address, and a record with flags and no address keeps D204's answer.


@pytest.mark.parametrize("full", ["invitations", "users"])
@pytest.mark.parametrize("flag", [RECORD_INVITATION_SENT, RECORD_ADMIN_ON_EXISTING_USER])
@pytest.mark.parametrize("recorded", [ADDRESS, None, "other-admin@example.com"])
def test_a_full_list_finishes_only_for_the_address_a_flag_speaks_for(
    tmp_path: Path, full: str, flag: str, recorded: str | None
) -> None:
    """The flag counts for the recorded address, or for a record with none; else exit 3."""
    deploy: dict[str, str | int | bool | None] = {flag: True}
    if recorded is not None:
        deploy[RECORD_ADMIN_ADDRESS] = recorded
    records = {**stage_records(), "deploy": deploy}
    world: dict[str, Any] = (
        {"invitations": _filler(), "users": [_user()]}
        if full == "invitations"
        else {"users": _full_users(), "invitations": []}
    )
    rig = build(tmp_path, records=records, **world)
    rig.the_world_answers()
    if recorded not in (ADDRESS, None):
        with pytest.raises(CheckRefused, match=f"{FULL} {full} or more") as raised:
            STAGE.run(rig.context)
        assert raised.value.code is ExitCode.REFUSED
        assert rig.record[flag] is True, "A refusal changes nothing it was told"
        assert rig.record.get(RECORD_ADMIN_ADDRESS) == recorded
    else:
        STAGE.run(rig.context)
        said = (
            "invitation was already sent"
            if flag == RECORD_INVITATION_SENT
            else "already made an admin"
        )
        assert said in rig.output()
        assert f"{FULL} {full} or more" in rig.output()
        assert rig.record.get(RECORD_ADMIN_ADDRESS) == recorded, "A full list settles no address"
    assert rig.world.invitation_bodies == []
    assert rig.runner.calls_to(*USER_PATCH) == []
    _private(rig.output())


def test_the_flags_speak_only_for_the_address_they_were_written_for(tmp_path: Path) -> None:
    """D223: A settled as an existing admin, B invited; a full list is done for B and not for A."""
    rig = _settled(tmp_path, users=[_user({"admin": True}, user_id=EARLIER_ID)])
    _given(rig, NEW)
    snapshots: list[dict[str, str | int | bool | None]] = []
    real_save = rig.context.save

    def watching() -> None:
        snapshots.append(dict(rig.record))
        real_save()

    rig.context.save = watching  # type: ignore[method-assign]
    _again(rig)
    # No save ever held the new address beside the earlier address's flag.
    assert snapshots
    for snapshot in snapshots:
        if snapshot.get(RECORD_ADMIN_ADDRESS) == NEW:
            assert RECORD_ADMIN_ON_EXISTING_USER not in snapshot
            assert snapshot[RECORD_INVITATION_SENT] is True
    assert rig.record[RECORD_INVITATION_SENT] is True
    # The users list fills up: the new address is done by its own flag.
    rig.world.users = _full_users()
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert "invitation was already sent" in rig.output()
    assert len(rig.world.invitation_bodies) == 1
    # And the earlier address, given again, is refused: B's record does not speak for it.
    _given(rig, ADDRESS)
    with pytest.raises(CheckRefused, match=f"{FULL} users or more"):
        _again(rig)
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW


def test_an_address_changed_and_changed_back_sends_no_second_invitation(tmp_path: Path) -> None:
    """A, then B, then A again: A's invitation still stands, and B is now the earlier address."""
    rig = _settled(tmp_path)
    _given(rig, NEW)
    _again(rig)
    _given(rig, ADDRESS)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    _again(rig)
    assert rig.world.invitation_bodies == [
        INVITATION_BODY,
        {**INVITATION_BODY, "email_address": NEW},
    ], "One for each address, and no more"
    assert rig.record[RECORD_ADMIN_ADDRESS] == ADDRESS
    assert "keeps its pending invitation" in rig.output()
    _private(rig.output())


def test_a_run_stopped_after_the_invitation_was_sent_sends_no_second_one(tmp_path: Path) -> None:
    """Clerk has the invitation and the saved file does not: the next run finds it in the list."""
    rig = _settled(tmp_path)
    _given(rig, NEW)
    real_save = rig.context.save

    def stopped() -> None:
        if rig.record.get(RECORD_ADMIN_ADDRESS) == NEW:
            raise KeyboardInterrupt
        real_save()

    rig.context.save = stopped  # type: ignore[method-assign]
    with pytest.raises(KeyboardInterrupt):
        _again(rig)
    rig.context.save = real_save  # type: ignore[method-assign]
    loaded = SavedState.load(rig.context.saved_path)
    assert loaded is not None
    assert loaded.stages["deploy"][RECORD_ADMIN_ADDRESS] == ADDRESS, "The save never happened"
    rig.context.saved = loaded
    _again(rig)
    assert rig.world.invitation_bodies == [
        INVITATION_BODY,
        {**INVITATION_BODY, "email_address": NEW},
    ], "One for each address, and no more"
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW


def test_the_address_is_not_recorded_when_the_write_fails(tmp_path: Path) -> None:
    """D223: `admin_address` is written once the address is settled, never before."""
    rig = build(tmp_path)
    body = {"errors": [{"code": "form_param_invalid", "message": "is invalid"}]}
    rig.runner.answer(
        list(INVITATIONS_POST), CommandResult(1, json.dumps(body), f"{NPM_NOTICE}\nHTTP 422\n")
    )
    rig.the_world_answers()
    with pytest.raises(ProviderRefused):
        STAGE.run(rig.context)
    assert RECORD_ADMIN_ADDRESS not in rig.record
    assert RECORD_INVITATION_SENT not in rig.record


# `status` reads, and changes nothing (E0.11-T01-S02).


def _status(rig: Rig) -> StageReport:
    # What `state` says, with proof that it changed nothing: only Clerk's two `GET`s (or none),
    # no GitHub write, no change of the record, and the saved file's bytes the same.
    rig.context.save()
    path = rig.context.saved_path
    before = path.read_bytes()
    stages = copy.deepcopy(rig.context.saved.stages)
    calls = len(rig.runner.calls)
    writes = len(rig.gh_writes())
    dns = len(rig.dns.writes)
    try:
        report = STAGE.state(rig.context)
    finally:
        later = rig.runner.calls[calls:]
        clerk = [call.args for call in later if call.args[:2] == ("npx", "--yes")]
        assert clerk in ([], CLERK_READS), clerk
        assert all(call.stdin is None for call in later if call.args[:2] == ("npx", "--yes"))
        assert len(rig.gh_writes()) == writes
        assert len(rig.dns.writes) == dns
        assert rig.context.saved.stages == stages
        assert path.read_bytes() == before
    return report


def test_status_is_done_for_an_admin_user_and_says_so(tmp_path: Path) -> None:
    """The first admin is an admin: done, with the words."""
    rig = _settled(tmp_path, users=[_user({"admin": True})])
    report = _status(rig)
    assert report.state is StageState.DONE
    assert report.detail == "The first admin is an admin in Clerk."


def test_status_is_done_for_a_pending_invitation_and_says_so(tmp_path: Path) -> None:
    """The first admin is invited, and the invitation is pending."""
    rig = _settled(tmp_path)
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "invited" in report.detail
    assert "pending" in report.detail


def test_status_is_done_for_an_accepted_invitation_and_says_no_user_holds_the_address(
    tmp_path: Path,
) -> None:
    """D223: done, in words that tell a deleted admin from a healthy one."""
    rig = _settled(tmp_path)
    rig.world.invitations[0]["status"] = "accepted"
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "accepted" in report.detail
    assert "no user holds that address now" in report.detail


# What `status` suggests: run again, `status` would change nothing (E0.11-T01-S03).
SETUP_WHOLE = f"uv run itinerarywatch setup --domain {DOMAIN}"


def test_status_is_not_done_for_a_user_that_is_no_admin(tmp_path: Path) -> None:
    """The user decides: not done, and nothing is merged into it."""
    rig = _settled(tmp_path)
    rig.world.users.append(_user({"plan": "example"}))
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "no admin" in report.detail
    assert report.detail.endswith(f"Run `{SETUP_WHOLE}` to make it one.")
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.world.users[0]["public_metadata"] == {"plan": "example"}


@pytest.mark.parametrize(
    "after",
    [
        pytest.param(lambda world: world.invitations.clear(), id="revoked"),
        pytest.param(
            lambda world: world.invitations.__setitem__(0, _held(ADDRESS, "expired")), id="expired"
        ),
        pytest.param(
            lambda world: world.invitations.__setitem__(0, _held(ADDRESS, "revoked")),
            id="revoked-listed",
        ),
    ],
)
def test_status_is_not_done_after_the_invitation_is_revoked_or_expired(
    tmp_path: Path, after: Callable[[DeployWorld], object]
) -> None:
    """The fault: the saved `invitation_sent` said done; Clerk's list says neither."""
    rig = _settled(tmp_path)
    assert rig.record[RECORD_INVITATION_SENT] is True
    after(rig.world)
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "neither an admin nor invited" in report.detail
    assert report.detail.endswith(f"Run `{SETUP_WHOLE}` to invite it.")
    assert rig.world.invitation_bodies == [INVITATION_BODY], "Status sent nothing"


def test_status_is_not_done_after_the_admin_user_is_gone(tmp_path: Path) -> None:
    """`admin_set_on_existing_user` alone no longer says done."""
    rig = _settled(tmp_path, users=[_user({"admin": True})])
    rig.world.users.clear()
    assert _status(rig).state is StageState.NOT_DONE


def test_status_for_a_changed_address_follows_the_address_given_now(tmp_path: Path) -> None:
    """D223: the earlier admin does not make the new address done; its own user or invite does."""
    rig = _settled(tmp_path, users=[_user({"admin": True}, user_id=EARLIER_ID)])
    _given(rig, NEW)
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "neither an admin nor invited" in report.detail
    # The saved file holds the earlier address, which `setup` with `--domain` alone would take.
    words = f"Run `{SETUP_WHOLE}` with --admin-email and the address given now to invite it."
    assert report.detail.endswith(words)
    rig.world.invitations.append(_held(NEW))
    assert _status(rig).state is StageState.DONE
    rig.world.users.append(_user({"admin": True}, address=NEW, user_id=NEW_ID))
    assert _status(rig).detail == "The first admin is an admin in Clerk."
    for text in (report.detail, _status(rig).detail):
        _private(text)


def test_status_reads_clerk_only_once_everything_before_it_is_done(tmp_path: Path) -> None:
    """The web app's check is first: while it fails, Clerk is not asked."""
    rig = _settled(tmp_path)
    rig.web.answers[WEB_URL] = [404]
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "404" in report.detail
    calls = len(rig.runner.calls)
    STAGE.state(rig.context)
    assert not [call for call in rig.runner.calls[calls:] if call.args[:2] == ("npx", "--yes")]


@pytest.mark.parametrize("full", ["invitations", "users"])
@pytest.mark.parametrize("flag", [RECORD_INVITATION_SENT, RECORD_ADMIN_ON_EXISTING_USER])
def test_status_with_a_full_list_rests_on_the_saved_record_and_says_so(
    tmp_path: Path, full: str, flag: str
) -> None:
    """D204, D223: done by the flag, in words that say it could not be checked."""
    rig = _settled(tmp_path)
    rig.record.pop(RECORD_INVITATION_SENT, None)
    rig.record[flag] = True
    if full == "invitations":
        rig.world.invitations = _filler()
    else:
        rig.world.users = _full_users()
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "rests on the saved record" in report.detail
    assert f"{FULL} {full} or more" in report.detail
    _private(report.detail)


def test_status_with_a_full_list_and_another_recorded_address_is_not_done(tmp_path: Path) -> None:
    """The flag speaks for the recorded address only; the words are the refusal's."""
    rig = _settled(tmp_path)
    rig.world.users = _full_users()
    _given(rig, NEW)
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert f"{FULL} users or more" in report.detail
    _private(report.detail)


def test_status_with_a_full_list_and_a_record_with_no_address_keeps_d204(tmp_path: Path) -> None:
    """A saved file from before D223 has flags and no address: its flag still finishes."""
    rig = _settled(tmp_path)
    del rig.record[RECORD_ADMIN_ADDRESS]
    rig.world.users = _full_users()
    assert _status(rig).state is StageState.DONE


def test_status_with_a_full_list_and_no_flag_is_not_done(tmp_path: Path) -> None:
    """Nothing to rest on."""
    rig = _settled(tmp_path)
    del rig.record[RECORD_INVITATION_SENT]
    rig.world.invitations = _filler()
    assert _status(rig).state is StageState.NOT_DONE


def test_status_through_the_runner_prints_a_done_stages_detail(tmp_path: Path) -> None:
    """`run_status` prints the detail of a done stage, and reports an unusable CLI as unknown."""
    rig = _settled(tmp_path)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    (report,) = run_status(rig.context, [STAGE])
    assert report.state is StageState.DONE
    assert "Stage deploy: done. The first admin is invited, and the invitation is pending." in (
        rig.output()
    )
    rig.world.signed_in = False
    (report,) = run_status(rig.context, [STAGE])
    assert report.state is StageState.UNKNOWN
    assert CLERK_SIGN_IN in report.detail


def test_status_with_no_clerk_application_recorded_is_not_done(tmp_path: Path) -> None:
    """The application's id is the first thing the lists need."""
    rig = _settled(tmp_path)
    del rig.context.record("clerk")["app_id"]
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "setup clerk" in report.detail


# A saved file from before E0.11-T01-S02: flags and no `admin_address`.


def test_an_old_saved_record_works_through_run_and_status(tmp_path: Path) -> None:
    """The flags with no address: Clerk's lists decide, and the next settle writes the address."""
    old = stage_records()
    old["deploy"] = {RECORD_ADMIN_ON_EXISTING_USER: True}
    rig = build(tmp_path, records=old, users=[_user({"admin": True})])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.record[RECORD_ADMIN_ADDRESS] == ADDRESS
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert _status(rig).state is StageState.DONE


# ---- An address counts as held only once it is verified (D225) ---------------------------------

UNVERIFIED_LINE = "holds the admin_email address unverified, so that user does not count"
ALREADY_ADMIN = "unverified is already an admin in Clerk"
# Every shape of `verification` that is not a verified one: Clerk's other statuses, null, none and
# what the specification says it never is, which the reader still MUST NOT trust.
NOT_VERIFIED = [
    pytest.param(UNVERIFIED, id="unverified"),
    pytest.param({**VERIFIED, "status": "failed"}, id="failed"),
    pytest.param({**VERIFIED, "status": "expired"}, id="expired"),
    pytest.param(
        {**VERIFIED, "object": "verification_saml", "status": "transferable"}, id="transferable"
    ),
    pytest.param(None, id="null"),
    pytest.param(MISSING, id="missing"),
    pytest.param("verified", id="not-an-object"),
    pytest.param({"object": "verification_otp"}, id="no-status"),
    pytest.param({**VERIFIED, "status": "Verified"}, id="other-case"),
]


def _lines(rig: Rig, words: str) -> list[str]:
    return [line for line in rig.output().splitlines() if words in line]


@pytest.mark.parametrize("verification", [VERIFIED, VERIFIED_BY_ADMIN])
def test_a_user_holding_the_address_verified_is_made_an_admin_with_no_unverified_line(
    tmp_path: Path, verification: dict[str, object]
) -> None:
    """Either verification variant with `verified` counts, and nothing is said of unverified."""
    rig = build(tmp_path, users=[_user(verification=verification)])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.runner.calls_to(*USER_PATCH)) == 1
    assert rig.world.invitation_bodies == []
    assert UNVERIFIED_LINE not in rig.output()


@pytest.mark.parametrize("verification", NOT_VERIFIED)
def test_a_user_holding_the_address_unverified_is_not_made_an_admin_and_the_address_is_invited(
    tmp_path: Path, verification: object
) -> None:
    """D225: no verified user, so the invitation decides, and one line says what was left."""
    rig = build(tmp_path, users=[_user(verification=verification)])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.world.users[0]["public_metadata"] == {}
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert RECORD_ADMIN_ON_EXISTING_USER not in rig.record
    (line,) = _lines(rig, UNVERIFIED_LINE)
    assert line.startswith("A Clerk user holds the admin_email address")
    setup = "`uv run itinerarywatch setup --domain example.com`"
    assert f"verify the address on it, then run {setup}, which" in line
    assert ALREADY_ADMIN not in line
    _private(rig.output())
    assert_lines_capitalized(rig.output())


@pytest.mark.parametrize("status", ["pending", "accepted"])
def test_an_invitation_decides_beside_an_unverified_user_and_the_line_is_said(
    tmp_path: Path, status: str
) -> None:
    """D225: a pending or accepted invitation is the first admin; no invitation is sent."""
    rig = build(
        tmp_path,
        users=[_user(verification=UNVERIFIED)],
        invitations=[_held(ADDRESS, status)],
    )
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.record[RECORD_INVITATION_SENT] is True
    assert len(_lines(rig, UNVERIFIED_LINE)) == 1
    if status == "accepted":
        # "No user holds that address now" would be false beside an unverified holder.
        assert "no user holds that address now" not in rig.output()
        assert "no user holds that address verified now; no other is sent" in rig.output()
    _private(rig.output())


@pytest.mark.parametrize("unverified_first", [True, False])
def test_a_verified_user_decides_beside_an_unverified_one_in_either_order(
    tmp_path: Path, *, unverified_first: bool
) -> None:
    """D225: the user that holds the address verified is made the admin, whatever the order."""
    unverified = _user(user_id=NEW_ID, verification=UNVERIFIED)
    verified = _user()
    rig = build(
        tmp_path, users=[unverified, verified] if unverified_first else [verified, unverified]
    )
    rig.the_world_answers()
    STAGE.run(rig.context)
    (patch,) = rig.runner.calls_to(*USER_PATCH)
    assert patch.args[patch.args.index("api") + 1] == f"/users/{USER_ID}/metadata"
    assert verified["public_metadata"] == {"admin": True}
    assert unverified["public_metadata"] == {}
    assert rig.world.invitation_bodies == []
    assert UNVERIFIED_LINE not in rig.output(), "Said only where no user holds it verified"
    _private(rig.output())


def test_a_user_holding_the_address_unverified_and_another_address_verified_is_no_holder(
    tmp_path: Path,
) -> None:
    """The verification is the address's own: a user's other verified address does not count."""
    user = _user()
    user["email_addresses"] = [
        _address("ADMIN@example.com", UNVERIFIED),
        _address("another@example.com", VERIFIED),
    ]
    rig = build(tmp_path, users=[user])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.runner.calls_to(*USER_PATCH) == []
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    assert len(_lines(rig, UNVERIFIED_LINE)) == 1


def test_the_same_address_unverified_and_verified_on_one_user_is_held(tmp_path: Path) -> None:
    """A user with the address twice holds it where one of them is verified."""
    user = _user()
    user["email_addresses"] = [
        _address("ADMIN@example.com", None),
        _address("ADMIN@example.com", VERIFIED),
    ]
    rig = build(tmp_path, users=[user])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.runner.calls_to(*USER_PATCH)) == 1
    assert UNVERIFIED_LINE not in rig.output()


def test_an_earlier_address_held_only_unverified_is_no_earlier_admin(tmp_path: Path) -> None:
    """D225, D223: no earlier-admin line when the earlier address is not verified on its user."""
    earlier = _user({"admin": True}, user_id=EARLIER_ID)
    rig = _settled(tmp_path, users=[earlier])
    _given(rig, NEW)
    rig.stream.truncate(0)
    rig.stream.seek(0)
    rig.world.invitations.clear()
    earlier["email_addresses"] = [_address("ADMIN@example.com", UNVERIFIED)]
    _again(rig)
    assert "admin_email changed" not in rig.output()
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW


def test_an_unverified_holder_that_verifies_is_made_the_admin_and_the_flags_are_swapped(
    tmp_path: Path,
) -> None:
    """D225, D223: first the invitation is recorded, then the user, each flag for its own run."""
    rig = build(tmp_path, users=[_user(verification=UNVERIFIED)])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.record[RECORD_ADMIN_ADDRESS] == ADDRESS
    assert rig.record[RECORD_INVITATION_SENT] is True
    rig.world.users[0]["email_addresses"] = [_address(ADDRESS)]
    assert _status(rig).state is StageState.NOT_DONE, "The user decides, and is no admin yet"
    _again(rig)
    assert rig.world.users[0]["public_metadata"] == {"admin": True}
    assert rig.world.invitation_bodies == [INVITATION_BODY], "Only the first run's"
    assert rig.record[RECORD_ADMIN_ADDRESS] == ADDRESS
    assert rig.record[RECORD_ADMIN_ON_EXISTING_USER] is True
    assert RECORD_INVITATION_SENT not in rig.record


def test_an_unverified_holder_that_is_an_admin_already_is_said_to_be_one(tmp_path: Path) -> None:
    """One marked before D225 keeps its rights, and the owner is told, by `run` and `status`."""
    marked = _user({"admin": True}, verification=UNVERIFIED)
    rig = build(tmp_path, users=[marked])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert marked["public_metadata"] == {"admin": True}, "The command takes no rights away"
    assert rig.world.invitation_bodies == [INVITATION_BODY]
    (line,) = _lines(rig, ALREADY_ADMIN)
    assert "if it is not yours, take that away in Clerk's dashboard" in line
    _private(rig.output())
    assert ALREADY_ADMIN in _status(rig).detail


@pytest.mark.parametrize("new_is_verified", [False, True])
def test_one_user_with_only_one_of_the_two_addresses_verified(
    tmp_path: Path, *, new_is_verified: bool
) -> None:
    """D225: verified for the earlier address it is the earlier admin; for the new, the first."""
    user = _user({"admin": True})
    rig = _settled(tmp_path, users=[user])
    user["email_addresses"] = [
        _address(ADDRESS, UNVERIFIED if new_is_verified else VERIFIED),
        _address(NEW, VERIFIED if new_is_verified else UNVERIFIED),
    ]
    _given(rig, NEW)
    _again(rig)
    assert rig.record[RECORD_ADMIN_ADDRESS] == NEW
    invited = [{**INVITATION_BODY, "email_address": NEW}]
    assert rig.world.invitation_bodies == ([] if new_is_verified else invited)
    assert ("keeps its admin rights" in rig.output()) is not new_is_verified
    assert (UNVERIFIED_LINE in rig.output()) is not new_is_verified
    _private(rig.output())


def test_a_full_list_changes_nothing_for_an_unverified_holder(tmp_path: Path) -> None:
    """D204: with a list full no address is looked for in it, so no unverified line is said."""
    users = _full_users()
    users[0] = _user(verification=UNVERIFIED)
    rig = build(tmp_path, records=_already_invited(), users=users)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert UNVERIFIED_LINE not in rig.output()
    assert "invitation was already sent" in rig.output()


# `status` says it too, and still reads and changes nothing.


def test_status_says_an_unverified_holder_beside_a_pending_invitation(tmp_path: Path) -> None:
    """Done by the invitation, with the line joined to the state's words."""
    rig = _settled(tmp_path)
    rig.world.users.append(_user(verification=UNVERIFIED))
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "the invitation is pending" in report.detail
    assert UNVERIFIED_LINE in report.detail
    _private(report.detail)


def test_status_says_an_unverified_holder_beside_an_accepted_invitation_truthfully(
    tmp_path: Path,
) -> None:
    """Done, and "no user holds that address now" is replaced by words that are true."""
    rig = _settled(tmp_path)
    rig.world.invitations[0]["status"] = "accepted"
    rig.world.users.append(_user(verification=None))
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "no user holds that address now" not in report.detail
    assert "no user holds that address verified now" in report.detail
    assert UNVERIFIED_LINE in report.detail


def test_status_with_only_an_unverified_holder_is_not_done_and_says_why(tmp_path: Path) -> None:
    """Not done, with the whole `setup` command both times: `status` again changes nothing."""
    rig = _settled(tmp_path)
    rig.world.invitations.clear()
    rig.world.users.append(_user(verification=UNVERIFIED))
    report = _status(rig)
    assert report.state is StageState.NOT_DONE
    assert "neither an admin nor invited" in report.detail
    setup = "`uv run itinerarywatch setup --domain example.com`"
    assert f"Run {setup} to invite it" in report.detail
    assert f"verify the address on it, then run {setup}, which" in report.detail
    assert UNVERIFIED_LINE in report.detail
    _private(report.detail)


def test_status_with_a_verified_holder_beside_an_unverified_one_says_nothing_of_it(
    tmp_path: Path,
) -> None:
    """Said only where no user holds the address verified."""
    rig = _settled(tmp_path)
    rig.world.users.extend(
        [
            _user(user_id=NEW_ID, verification=UNVERIFIED),
            _user({"admin": True}),
        ]
    )
    report = _status(rig)
    assert report.state is StageState.DONE
    assert report.detail == "The first admin is an admin in Clerk."


def test_status_for_a_full_list_says_nothing_of_an_unverified_holder(tmp_path: Path) -> None:
    """A full list rests on the saved record, in the words it had."""
    rig = _settled(tmp_path)
    users = _full_users()
    users[0] = _user(verification=UNVERIFIED)
    rig.world.users = users
    report = _status(rig)
    assert report.state is StageState.DONE
    assert "rests on the saved record" in report.detail
    assert UNVERIFIED_LINE not in report.detail


# ---- The state, the plan and the help ---------------------------------------------------------


def test_the_state_follows_the_record_and_one_read_of_each_check(tmp_path: Path) -> None:
    """Not run, run, and finished; it reads the API and the web once each, and waits on nothing."""
    rig = build(tmp_path)
    assert STAGE.state(rig.context).state is StageState.NOT_DONE
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert STAGE.state(rig.context).state is StageState.DONE
    rig.web.answers[WEB_URL] = [404]
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert "404" in report.detail
    sleeps = len(rig.clock.sleeps)
    STAGE.state(rig.context)
    assert len(rig.clock.sleeps) == sleeps, "The state waits on nothing"


def test_the_state_is_not_done_once_the_derived_variable_differs_from_the_deployed_one(
    tmp_path: Path,
) -> None:
    """Once a stage's record changes, the deployed variable is not the derived one: not done."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert STAGE.state(rig.context).state is StageState.DONE
    rig.context.record("aws")["api_certificate_id"] = "87654321-4321-4321-8321-210987654321"
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert "other values than the ITINERARYWATCH_INSTANCE derived now" in report.detail
    del rig.context.record("aws")["api_certificate_id"]
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert "aws" in report.detail


def test_status_suggests_the_deploy_with_the_value_it_was_given_and_did_not_save(
    tmp_path: Path,
) -> None:
    """`status` saves nothing, so a new `sender_name` is a flag of the command it suggests."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    rig.context.values = dataclasses.replace(rig.context.values, sender_name="digest")
    detail = STAGE.state(rig.context).detail
    command = f"uv run itinerarywatch setup deploy --domain {DOMAIN} --sender-name digest"
    assert detail.endswith(f"Run `{command}` to deploy them.")


def test_the_plan_calls_nothing_and_every_line_starts_with_a_capital(tmp_path: Path) -> None:
    """D176: the plan is words alone."""
    rig = build(tmp_path)
    lines = STAGE.plan(rig.context)
    assert rig.runner.calls == []
    assert rig.web.requests == []
    assert_lines_capitalized("\n".join([*lines, STAGE.summary, STAGE.description]))
    assert not any("redirected" in line for line in lines), "The invitation has no redirect (D204)"
    assert_nothing_private("\n".join(lines))


# ---- The command ------------------------------------------------------------------------------


def test_setup_with_no_stage_finds_all_seven_in_order_and_none_is_a_placeholder() -> None:
    """With S01 merged, every stage is built: `setup` runs the seven, in the epic's order."""
    stages = default_stages()
    assert [stage.name for stage in stages] == list(STAGE_NAMES)
    assert STAGE_NAMES == ("check", "cloudflare", "aws", "github", "clerk", "ses", "deploy")
    assert not any(isinstance(stage, NotBuiltStage) for stage in stages)
    assert stages[-1] is STAGE


def test_setup_with_no_stage_runs_every_stage_in_order(tmp_path: Path) -> None:
    """`setup` runs `check`, then the six, each once, in order, and ends in exit 0."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["setup", *REQUIRED_FLAGS]) == ExitCode.DONE
    assert rig.ran() == list(STAGE_NAMES[1:])
    assert rig.log[0] == ("check", "run")
    saved = rig.saved()
    assert saved is not None
    assert all(saved.stages[name]["finished"] is True for name in STAGE_NAMES[1:])


@pytest.mark.parametrize(
    ("stopper", "error", "code"),
    [
        ("ses", WaitingOnOwner("ses-link", "Click SES's link."), ExitCode.WAITING_ON_OWNER),
        ("aws", WaitingOnWorld("certificate", "Still pending."), ExitCode.WAITING_ON_WORLD),
        ("clerk", CheckRefused("Refused."), ExitCode.REFUSED),
        ("deploy", ProviderRefused("GitHub", "deploy-run", "It failed."), ExitCode(6)),
    ],
)
def test_setup_with_no_stage_stops_at_the_first_that_does_not_finish(
    tmp_path: Path, stopper: str, error: Exception, code: ExitCode
) -> None:
    """The first stage that does not finish ends the run with its own code; none after it runs."""
    rig = make_rig(tmp_path, raises={stopper: error})
    assert invoke(rig, ["setup", *REQUIRED_FLAGS]) == code
    order = list(STAGE_NAMES[1:])
    assert rig.ran() == order[: order.index(stopper) + 1]
    saved = rig.saved()
    assert saved is not None
    assert "finished" not in saved.stages.get(stopper, {})


def test_setup_deploy_through_the_command_finishes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`setup deploy`, its own stage alone (D186), with every provider faked: exit 0, recorded."""
    hide_other_stages(monkeypatch, "deploy")
    rig = make_rig(tmp_path, fake_stages=False)
    deploy_world = DeployWorld(rig.runner)
    deploy_world.install()
    fake_aws = FakeAws()
    web = Web()
    rig.world.aws_session_factory = fake_aws.session_factory
    rig.world.http_transport = httpx.MockTransport(web.handle)
    SavedState(values={}, account_id=ACCOUNT_ID, stages=stage_records()).save(rig.saved_file())
    the_world_answers(fake_aws)
    assert invoke(rig, ["setup", "deploy", *REQUIRED_FLAGS]) == ExitCode.DONE
    saved = rig.saved()
    assert saved is not None
    record = saved.stages["deploy"]
    assert record["finished"] is True
    assert record[RECORD_WEB_WORKER_DEPLOYED] is True
    assert record[RECORD_INVITATION_SENT] is True
    assert deploy_world.invitation_bodies == [INVITATION_BODY]
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())
    fake_aws.assert_no_pending()
