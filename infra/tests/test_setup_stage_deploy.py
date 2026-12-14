"""Tests of the `deploy` stage, and of `setup` running every stage in order (E0.10-T03-S01).

RFC 2119 keywords; the capitals are load-bearing. No test reaches GitHub, AWS, Cloudflare, Clerk or
the network: `gh`, `git` and Clerk's pinned CLI are the `FakeRunner`, answered by `DeployWorld`
below, a small stateful stand-in for the fork and the Clerk instance; STS, CloudFormation and SES
are botocore's `Stubber`; the DNS writer is `FakeDnsWriter`; and the plain HTTP client has a mock
transport. Each answer is written from the provider's public documentation, cited beside it. Every
value is `example.com`'s or plainly false: `111122223333` is AWS's documentation example account.
"""

import io
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime
from typing import TYPE_CHECKING, Any

import httpx
import pytest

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
    DMARC_POLICY,
    HTTP_LIMIT_SECONDS,
    RECORD_ADMIN_USER_EXISTED,
    RECORD_INVITATION_SENT,
    RECORD_RUN_ID,
    RECORD_RUN_SHA256,
    RECORD_RUN_SUCCEEDED,
    RECORD_VARIABLE_SHA256,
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
    StageState,
    default_stages,
    load_stage,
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
    from collections.abc import Callable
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
API_URL = f"https://api.{DOMAIN}/watches"
WEB_URL = f"https://{DOMAIN}"
DKIM = [
    (f"examplekey{number}._domainkey.{DOMAIN}", f"examplekey{number}.dkim.amazonses.com")
    for number in (1, 2, 3)
]
PINNED = ("npx", "--yes", f"clerk@{CLERK_CLI_VERSION}", "--mode", "agent")
PROD = ("--app", APP_ID, "--instance", "prod")
INVITATIONS_GET = (*PINNED, "api", "/invitations", *PROD, "--include")
USERS_GET = (*PINNED, "api", "/users?limit=500", *PROD, "--include")
INVITATIONS_POST = (*PINNED, "api", "/invitations", *PROD, "-X", "POST", "--yes", "--include")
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
    """

    runner: FakeRunner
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
        self._answer_runs()
        # Clerk's Backend API through `clerk api` (bapi/2026-08-20.yml at b6cf4ee):
        # `ListInvitations` and `GetUserList` answer plain lists; `CreateInvitation` an
        # `Invitation`.
        runner.answer(list(INVITATIONS_GET), self._clerk(lambda: _clerk_ok(self.invitations)))
        runner.answer(list(USERS_GET), self._clerk(lambda: _clerk_ok(self.users)))
        runner.answer(list(INVITATIONS_POST), self._invite)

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
        run_id = self.next_run
        self.next_run += 1
        self.runs[run_id] = list(self.first_run_states)
        return _ok(
            {
                "workflow_run_id": run_id,
                "run_url": f"https://api.github.com/{BASE}/actions/runs/{run_id}",
                "html_url": f"https://github.com/{FULL_NAME}/actions/runs/{run_id}",
            }
        )

    def _run_reader(self, run_id: int) -> Callable[[RecordedCall], CommandResult]:
        def read(_call: RecordedCall) -> CommandResult:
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
        def call(_call: RecordedCall) -> CommandResult:
            if not self.signed_in:
                # The CLI's error in agent mode when it is not signed in (clerk/cli at 6bb1add,
                # `src/lib/errors.ts`, `AUTH_REQUIRED`; `cli-program.ts`, `outputJsonError`).
                error = {"error": {"code": "auth_required", "message": "Not authenticated."}}
                return CommandResult(1, "", f"{NPM_NOTICE}\n{json.dumps(error)}\n")
            return answer()

        return call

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
    deploy_world = DeployWorld(runner, **world)
    deploy_world.install()
    fake_aws = FakeAws()
    dns = FakeDnsWriter()
    web = Web()
    clock = FakeClock()
    stream = io.StringIO()
    saved = SavedState(
        values={}, account_id=account_id, stages=records if records is not None else stage_records()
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
    # Clerk's invitation: the address, the admin's metadata and the web app as the redirect.
    assert rig.world.invitation_bodies == [
        {"email_address": ADDRESS, "public_metadata": {"admin": True}, "redirect_url": WEB_URL}
    ]
    record = rig.record
    assert record[RECORD_RUN_ID] == RUN_ID
    assert record[RECORD_RUN_SUCCEEDED] is True
    assert record[RECORD_WEB_WORKER_DEPLOYED] is True
    assert record[RECORD_INVITATION_SENT] is True
    assert record[RECORD_VARIABLE_SHA256] == record[RECORD_RUN_SHA256]
    rig.aws.assert_no_pending()
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())


def test_the_saved_record_holds_no_address_and_no_clerk_id(tmp_path: Path) -> None:
    """D92, D167: the record holds ids, hashes and flags only."""
    rig = build(tmp_path)
    rig.the_world_answers()
    STAGE.run(rig.context)
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    text = json.dumps(saved.stages["deploy"])
    assert ADDRESS not in text
    assert APP_ID not in text
    assert set(saved.stages["deploy"]) == {
        RECORD_VARIABLE_SHA256,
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
    assert not any(call.args[:2] == ("npx", "--yes") for call in later), "Clerk is not asked"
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


def test_a_variable_holding_other_values_is_set(tmp_path: Path) -> None:
    """A variable whose JSON differs, or is not JSON, is replaced by the derived one."""
    rig = build(tmp_path, variable="{not json")
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert len(rig.runner.calls_to("gh", "variable", "set")) == 1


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
    with pytest.raises(CheckRefused, match=FULL_NAME):
        STAGE.run(rig.context)
    assert rig.gh_writes() == []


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


def test_a_dispatch_answer_without_a_run_id_is_refused(tmp_path: Path) -> None:
    """The dispatch's page promises `workflow_run_id`; without it, nothing can be watched."""
    rig = build(tmp_path)
    rig.runner.answer(["gh", "api", "--method", "POST", DISPATCH_PATH], stdout="")
    rig.signed_in()
    with pytest.raises(ProviderRefused, match="workflow_run_id"):
        STAGE.run(rig.context)
    assert RECORD_RUN_ID not in rig.record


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


def test_ses_dkim_failed_is_refused(tmp_path: Path) -> None:
    """docs/setup.md 6.2: `FAILED` means a record is wrong or proxied (exit 6)."""
    rig = build(tmp_path)
    rig.signed_in()
    rig.stack_outputs()
    rig.domain_identity((False, "FAILED"))
    with pytest.raises(ProviderRefused, match="FAILED"):
        STAGE.run(rig.context)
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


def test_a_user_already_holding_the_address_is_not_invited(tmp_path: Path) -> None:
    """Clerk refuses an invitation to a user's address (`CreateInvitation`); none is sent."""
    user = {
        "object": "user",
        "id": "user_example000000000000000000",
        "email_addresses": [{"id": "idn_example0000", "email_address": "ADMIN@example.com"}],
    }
    rig = build(tmp_path, users=[user])
    rig.the_world_answers()
    STAGE.run(rig.context)
    assert rig.world.invitation_bodies == []
    assert rig.record[RECORD_ADMIN_USER_EXISTED] is True
    assert RECORD_INVITATION_SENT not in rig.record
    assert "docs/setup.md 5.6" in rig.output()
    assert_nothing_private(rig.output())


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


def test_the_plan_calls_nothing_and_every_line_starts_with_a_capital(tmp_path: Path) -> None:
    """D176: the plan is words alone."""
    rig = build(tmp_path)
    lines = STAGE.plan(rig.context)
    assert rig.runner.calls == []
    assert rig.web.requests == []
    assert_lines_capitalized("\n".join([*lines, STAGE.summary, STAGE.description]))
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
    assert deploy_world.invitation_bodies[0] == {
        "email_address": ADDRESS,
        "public_metadata": {"admin": True},
        "redirect_url": WEB_URL,
    }
    assert_nothing_private(rig.output())
    assert_lines_capitalized(rig.output())
    fake_aws.assert_no_pending()
