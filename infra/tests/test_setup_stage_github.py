"""Tests of the `github` stage, with a fake `gh` and a stubbed IAM (E0.10-T02-S03).

RFC 2119 keywords; the capitals are load-bearing. No test reaches GitHub or AWS: `gh` is the
`FakeRunner`, which answers from `GitHubWorld` below, a small stateful stand-in for the fork, and
IAM is botocore's `Stubber`. Each answer is written from the provider's public documentation, cited
beside it. Every value is `example.com`'s or plainly false: `111122223333` is AWS's documentation
example account, and the owner, the ids and the names are made up.
"""

import io
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime
from typing import TYPE_CHECKING, Any
from urllib.parse import quote

import pytest
from botocore.exceptions import EndpointConnectionError

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnOwner
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.fork import Fork
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import Aws, Cdk, Clerk, CommandResult, Gh, Providers
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_github import (
    ACCOUNT_ID_SECRET,
    DEPLOY_ROLE_ARN_SECRET,
    DEPLOY_ROLE_NAME,
    DEPLOY_WORKFLOW_PATH,
    STAGE,
    set_instance_variable,
    token_scopes,
    trust_subject,
)
from itinerarywatch_setup.stages import Context, StageState, load_stage
from tests.setup_fakes import FakeAws, FakeGh, FakeRunner, RecordedCall, with_tools
from tests.setup_rig import assert_lines_capitalized, owner_values

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path

    from itinerarywatch_setup.providers import Cloudflare

# The fork, in GitHub's case, which differs from the case `origin` spells
# (docs/setup-by-hand.md 1.5).
ORIGIN_URL = "https://github.com/example-owner/ItineraryWatch.git"
ORIGIN_PATH = "repos/example-owner/ItineraryWatch"
FULL_NAME = "Example-Owner/ItineraryWatch"
BASE = f"repos/{FULL_NAME}"
OWNER_ID = 1234
REPOSITORY_ID = 56789
PREFIX = f"repo:Example-Owner@{OWNER_ID}/ItineraryWatch@{REPOSITORY_ID}"
SUBJECT = f"{PREFIX}:ref:refs/heads/main"
ACCOUNT_ID = "111122223333"
ROLE_ARN = f"arn:aws:iam::{ACCOUNT_ID}:role/{DEPLOY_ROLE_NAME}"
SECRETS = {ACCOUNT_ID_SECRET: ACCOUNT_ID, DEPLOY_ROLE_ARN_SECRET: ROLE_ARN}
PER_PAGE = 100


def _ok(payload: object = None) -> CommandResult:
    return CommandResult(0, "" if payload is None else json.dumps(payload), "")


def _body(call: RecordedCall) -> object:
    assert call.stdin is not None
    return json.loads(call.stdin)


@dataclass
class GitHubWorld:
    """The fork as GitHub's REST API shows it, answering a `FakeRunner` and keeping its state.

    Each endpoint's shape is from GitHub's REST documentation, cited where it is answered. A
    write changes the state, so that a second run reads what the first made.
    """

    runner: FakeRunner
    actions_enabled: bool = True
    workflows: dict[int, str] = field(default_factory=lambda: {101: "active", 102: "active"})
    deploy_id: int | None = 101
    immutable: bool = True
    use_default: bool = True
    switch_sticks: bool = True
    secrets: set[str] = field(default_factory=set)
    scopes: str | None = "repo"
    admin: bool = True
    is_fork: bool = True

    def install(self) -> None:
        """Register every answer on the runner."""
        runner = self.runner
        runner.answer(["git", "remote", "get-url", "origin"], stdout=ORIGIN_URL + "\n")
        runner.answer(["gh", "auth", "status"], stdout="Logged in to github.com\n")  # `gh`'s own.
        runner.answer(["gh", "api", "--include", "--method", "GET", "user"], self._user)
        # https://docs.github.com/en/rest/repos/repos#get-a-repository: `full_name`, `id`,
        # `owner.id`, `fork` and, for a signed-in caller, `permissions`.
        for path in (ORIGIN_PATH, BASE):
            runner.answer(["gh", "api", "--method", "GET", path], self._repository)
        # https://docs.github.com/en/rest/actions/permissions: GET answers `enabled`; PUT takes
        # `enabled` and answers 204, with no body.
        runner.answer(
            ["gh", "api", "--method", "GET", f"{BASE}/actions/permissions"],
            lambda _call: _ok({"enabled": self.actions_enabled, "allowed_actions": "all"}),
        )
        runner.answer(
            ["gh", "api", "--method", "PUT", f"{BASE}/actions/permissions"], self._put_permissions
        )
        # https://docs.github.com/en/rest/actions/workflows: GET answers `total_count` and
        # `workflows`, each with `id`, `name`, `path` and `state`, 30 a page by default and 100 at
        # most;
        # PUT `.../{workflow_id}/enable` answers 204.
        runner.answer(["gh", "api", "--method", "GET", f"{BASE}/actions/workflows"], self._list)
        for identifier in self.workflows:
            runner.answer(
                ["gh", "api", "--method", "PUT", f"{BASE}/actions/workflows/{identifier}/enable"],
                self._enabler(identifier),
            )
        # https://docs.github.com/en/rest/actions/oidc: GET answers `use_default`,
        # `use_immutable_subject` and `sub_claim_prefix`, which GitHub gives only once the subject
        # is the immutable default one (the page shows no example, so a walk proves that);
        # PUT takes `use_default` and `use_immutable_subject` and answers 201, with no body.
        oidc = f"{BASE}/actions/oidc/customization/sub"
        runner.answer(["gh", "api", "--method", "GET", oidc], self._get_subject)
        runner.answer(["gh", "api", "--method", "PUT", oidc], self._put_subject)
        for name in SECRETS:
            # https://docs.github.com/en/rest/actions/secrets: GET answers `name` and dates. The
            # words for a secret that is not there are `gh api`'s own stderr format, `gh: Not
            # Found (HTTP 404)`, which that page does not give: the walk proves them
            # (E0.10-T04-S01).
            runner.answer(
                ["gh", "api", "--method", "GET", f"{BASE}/actions/secrets/{name}"],
                self._secret_reader(name),
            )
            runner.answer(
                ["gh", "secret", "set", name, "--repo", FULL_NAME], self._secret_setter(name)
            )

    def _user(self, _call: RecordedCall) -> CommandResult:
        # `gh api --include` prints the status line and headers, a blank line, then the body;
        # `X-OAuth-Scopes` lists a classic token's scopes
        # (https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/scopes-for-oauth-apps).
        headers = "HTTP/2.0 200 OK\r\nContent-Type: application/json\r\n"
        if self.scopes is not None:
            headers += f"X-Oauth-Scopes: {self.scopes}\r\n"
        return CommandResult(0, headers + '\r\n{"login": "example-owner"}\n', "")

    def _repository(self, _call: RecordedCall) -> CommandResult:
        return _ok(
            {
                "full_name": FULL_NAME,
                "id": REPOSITORY_ID,
                "owner": {"id": OWNER_ID},
                "fork": self.is_fork,
                "permissions": {"admin": self.admin, "push": True, "pull": True},
            }
        )

    def _put_permissions(self, call: RecordedCall) -> CommandResult:
        body = _body(call)
        assert isinstance(body, dict)
        self.actions_enabled = body["enabled"] is True
        return _ok()

    def _list(self, call: RecordedCall) -> CommandResult:
        fields = [argument for argument in call.args if "=" in argument]
        page = int(next(f for f in fields if f.startswith("page=")).split("=")[1])
        assert "per_page=100" in fields
        items = sorted(self.workflows.items())[(page - 1) * PER_PAGE : page * PER_PAGE]
        return _ok(
            {
                "total_count": len(self.workflows),
                "workflows": [
                    {
                        "id": identifier,
                        "name": f"Workflow {identifier}",
                        "path": self.path_of(identifier),
                        "state": state,
                    }
                    for identifier, state in items
                ],
            }
        )

    def path_of(self, identifier: int) -> str:
        """Return a workflow's path: the deploy's for `deploy_id`, another's for the rest."""
        if identifier == self.deploy_id:
            return DEPLOY_WORKFLOW_PATH
        return f".github/workflows/other-{identifier}.yml"

    def _enabler(self, identifier: int) -> Callable[[RecordedCall], CommandResult]:
        def enable(_call: RecordedCall) -> CommandResult:
            self.workflows[identifier] = "active"
            return _ok()

        return enable

    def _get_subject(self, _call: RecordedCall) -> CommandResult:
        answer: dict[str, object] = {
            "use_default": self.use_default,
            "use_immutable_subject": self.immutable,
        }
        if self.immutable and self.use_default:
            answer["sub_claim_prefix"] = PREFIX
        return _ok(answer)

    def _put_subject(self, call: RecordedCall) -> CommandResult:
        body = _body(call)
        assert body == {"use_default": True, "use_immutable_subject": True}
        if self.switch_sticks:
            self.immutable = True
            self.use_default = True
        return _ok()

    def _secret_reader(self, name: str) -> Callable[[RecordedCall], CommandResult]:
        def read(_call: RecordedCall) -> CommandResult:
            if name in self.secrets:
                return _ok({"name": name, "created_at": "2026-12-13T00:00:00Z"})
            return CommandResult(1, "", "gh: Not Found (HTTP 404)")

        return read

    def _secret_setter(self, name: str) -> Callable[[RecordedCall], CommandResult]:
        def put(_call: RecordedCall) -> CommandResult:
            self.secrets.add(name)
            return _ok()

        return put


@dataclass
class Rig:
    """A context over the fake fork and the stubbed IAM."""

    world: GitHubWorld
    runner: FakeRunner
    gh: FakeGh
    aws: FakeAws
    context: Context
    stream: io.StringIO

    @property
    def record(self) -> dict[str, str | int | bool | None]:
        """The stage's record in the saved state."""
        return self.context.record("github")

    def writes(self) -> list[RecordedCall]:
        """Every call that changes something: a non-GET `gh api`, a secret or a variable."""
        return [
            call
            for call in self.runner.calls
            if (
                call.args[:2] == ("gh", "api")
                and call.args[call.args.index("--method") + 1] != "GET"
            )
            or call.args[:2] in {("gh", "secret"), ("gh", "variable")}
        ]

    def queue_role(
        self,
        subject: object = SUBJECT,
        *,
        times: int = 1,
        condition: dict[str, object] | None = None,
    ) -> None:
        """Queue IAM's answer to `GetRole`: the deploy role, trusting `subject`.

        `condition` replaces the statement's whole `Condition`, such as one with no subject.

        https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetRole.html: `Role` holds
        `Path`, `RoleName`, `RoleId`, `Arn`, `CreateDate` and `AssumeRolePolicyDocument`, which
        AWS sends URL-encoded and botocore decodes to a dict.
        """
        document = {
            "Version": "2012-10-17",
            "Statement": [
                {
                    "Effect": "Allow",
                    "Principal": {
                        "Federated": f"arn:aws:iam::{ACCOUNT_ID}:oidc-provider/"
                        "token.actions.githubusercontent.com"
                    },
                    "Action": "sts:AssumeRoleWithWebIdentity",
                    "Condition": condition
                    if condition is not None
                    else {
                        "StringEquals": {
                            "token.actions.githubusercontent.com:aud": "sts.amazonaws.com",
                            "token.actions.githubusercontent.com:sub": subject,
                        }
                    },
                }
            ],
        }
        for _ in range(times):
            self.aws.stubber("iam").add_response(
                "get_role",
                {
                    "Role": {
                        "Path": "/",
                        "RoleName": DEPLOY_ROLE_NAME,
                        "RoleId": "AROAEXAMPLEEXAMPLE",
                        "Arn": ROLE_ARN,
                        "CreateDate": datetime(2026, 12, 13, tzinfo=UTC),
                        "AssumeRolePolicyDocument": quote(json.dumps(document)),
                    }
                },
                {"RoleName": DEPLOY_ROLE_NAME},
            )

    def saved_record(self) -> dict[str, str | int | bool | None]:
        """The stage's record as the saved file holds it."""
        saved = SavedState.load(self.context.saved_path)
        assert saved is not None
        return saved.stages["github"]


def _no_cloudflare() -> Cloudflare:
    message = "The github stage MUST NOT call Cloudflare."
    raise AssertionError(message)


def build(
    tmp_path: Path,
    *,
    account_id: str | None = ACCOUNT_ID,
    role_arn: str | None = ROLE_ARN,
    record: dict[str, str | int | bool | None] | None = None,
    **world: Any,  # noqa: ANN401 - `GitHubWorld`'s fields, each test names its own.
) -> Rig:
    """Build a rig; `world` gives `GitHubWorld`'s fields, and `record` the stage's saved record."""
    runner = with_tools("gh", "git")
    github = GitHubWorld(runner, **world)
    github.install()
    fake_aws = FakeAws()
    aws_record: dict[str, str | int | bool | None] = (
        {} if role_arn is None else {"deploy_role_arn": role_arn}
    )
    # A real run has saved its values before any stage runs (`stages._record_values`).
    saved = SavedState(
        values=owner_values().to_json(), account_id=account_id, stages={"aws": aws_record}
    )
    if record is not None:
        saved.stages["github"] = dict(record)
    stream = io.StringIO()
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
        ),
        dry_run=False,
        out=Reporter(stream),
    )
    return Rig(github, runner, FakeGh(runner), fake_aws, context, stream)


def test_the_stage_is_found_by_the_runner_under_its_name() -> None:
    """`stages.py` finds `stage_github.STAGE` by name, in place of its placeholder."""
    assert load_stage("github", "A summary.", "E0.10-T02-S03") is STAGE
    assert STAGE.name == "github"


def test_a_first_run_makes_everything_right(tmp_path: Path) -> None:
    """Every call of a first run, in order, and the record it saves."""
    rig = build(
        tmp_path,
        actions_enabled=False,
        workflows={101: "disabled_fork", 102: "disabled_fork", 103: "active"},
        immutable=False,
    )
    rig.queue_role()
    STAGE.run(rig.context)
    rig.aws.assert_no_pending()
    world = rig.world
    assert world.actions_enabled is True
    assert set(world.workflows.values()) == {"active"}
    assert world.immutable is True
    assert world.secrets == set(SECRETS)
    gh_calls = [
        call.args[1:] for call in rig.runner.calls if call.args[0] == "gh" and call.args[1:]
    ]
    assert gh_calls[0:3] == [
        ("api", "--method", "GET", ORIGIN_PATH),
        ("api", "--method", "GET", f"{BASE}/actions/permissions"),
        ("api", "--method", "PUT", f"{BASE}/actions/permissions", "--input", "-"),
    ]
    puts = [call.args[4] for call in rig.writes() if call.args[1] == "api"]
    assert puts == [
        f"{BASE}/actions/permissions",
        f"{BASE}/actions/workflows/101/enable",
        f"{BASE}/actions/workflows/102/enable",
        f"{BASE}/actions/oidc/customization/sub",
    ]
    (permissions, *_rest) = rig.writes()
    assert _body(permissions) == {"enabled": True}
    assert rig.record == {
        "github_repository": FULL_NAME,
        "github_owner_id": str(OWNER_ID),
        "github_repository_id": str(REPOSITORY_ID),
        "aws_account_id_set": ACCOUNT_ID,
        "aws_deploy_role_arn_set": ROLE_ARN,
    }
    assert rig.saved_record() == rig.record


def test_every_call_names_the_fork_and_never_the_default_repository(tmp_path: Path) -> None:
    """After a fork `gh`'s default is the upstream, so no call may leave the repository out."""
    rig = build(tmp_path, actions_enabled=False, immutable=False)
    rig.queue_role()
    STAGE.run(rig.context)
    paths = [
        argument
        for call in rig.runner.calls
        for argument in call.args
        if argument.startswith("repos/")
    ]
    assert paths
    assert all(path == ORIGIN_PATH or path.startswith(f"{BASE}/") for path in paths)
    for call in rig.gh.secret_calls():
        assert call.args[-2:] == ("--repo", FULL_NAME)
    assert not any("SixbucksSolutions" in " ".join(call.args) for call in rig.runner.calls)


def test_a_run_again_with_everything_right_writes_nothing(tmp_path: Path) -> None:
    """Idempotence: the second run reads, and calls no PUT and no `secret set`."""
    rig = build(tmp_path, actions_enabled=False, workflows={101: "disabled_fork"}, immutable=False)
    rig.queue_role(times=2)
    STAGE.run(rig.context)
    first = len(rig.runner.calls)
    writes_before = len(rig.writes())
    STAGE.run(rig.context)
    assert len(rig.runner.calls) > first
    assert len(rig.writes()) == writes_before
    assert len(rig.gh.secret_calls()) == len(SECRETS)
    rig.aws.assert_no_pending()


def test_actions_off_are_switched_on_with_a_body_on_standard_input(tmp_path: Path) -> None:
    """GitHub's PUT takes `enabled: true`; nothing else is written."""
    rig = build(tmp_path, actions_enabled=False, secrets=set(SECRETS))
    rig.record.update(aws_account_id_set=ACCOUNT_ID, aws_deploy_role_arn_set=ROLE_ARN)
    rig.queue_role()
    STAGE.run(rig.context)
    (write,) = rig.writes()
    assert write.args == (
        "gh",
        "api",
        "--method",
        "PUT",
        f"{BASE}/actions/permissions",
        "--input",
        "-",
    )
    assert _body(write) == {"enabled": True}
    assert rig.world.actions_enabled is True


def _recorded(rig: Rig) -> None:
    rig.record.update(aws_account_id_set=ACCOUNT_ID, aws_deploy_role_arn_set=ROLE_ARN)


def test_a_disabled_fork_workflow_is_enabled(tmp_path: Path) -> None:
    """A fork's workflows are `disabled_fork`: each is enabled, and an `active` one is not."""
    rig = build(tmp_path, workflows={101: "active", 102: "disabled_fork"}, secrets=set(SECRETS))
    _recorded(rig)
    rig.queue_role()
    STAGE.run(rig.context)
    (write,) = rig.writes()
    assert write.args[4] == f"{BASE}/actions/workflows/102/enable"
    assert write.stdin is None
    assert rig.world.workflows == {101: "active", 102: "active"}


@pytest.mark.parametrize("state", ["disabled_fork", "disabled_manually", "disabled_inactivity"])
def test_the_deploy_workflow_is_enabled_from_any_disabled_state(tmp_path: Path, state: str) -> None:
    """`deploy.yml` MUST be active, so every `disabled_*` state of it is enabled."""
    rig = build(tmp_path, workflows={101: state, 102: "active"}, secrets=set(SECRETS))
    _recorded(rig)
    rig.queue_role()
    STAGE.run(rig.context)
    (write,) = rig.writes()
    assert write.args[4] == f"{BASE}/actions/workflows/101/enable"
    assert rig.world.workflows == {101: "active", 102: "active"}


@pytest.mark.parametrize("state", ["disabled_manually", "disabled_inactivity"])
def test_another_workflow_the_owner_switched_off_is_left_alone(tmp_path: Path, state: str) -> None:
    """Only `disabled_fork` is the fork's own doing: any other workflow keeps its state."""
    rig = build(tmp_path, workflows={101: "active", 102: state}, secrets=set(SECRETS))
    _recorded(rig)
    rig.queue_role(times=2)
    STAGE.run(rig.context)
    assert rig.writes() == []
    assert rig.world.workflows == {101: "active", 102: state}
    assert STAGE.state(rig.context).state == StageState.DONE
    assert rig.writes() == []


@pytest.mark.parametrize(
    "workflows",
    [{}, {102: "active", 103: "disabled_fork"}],
    ids=["an-empty-list", "a-list-without-deploy-yml"],
)
def test_no_deploy_workflow_listed_waits_on_the_owner_to_click_the_actions_button(
    tmp_path: Path, workflows: dict[int, str]
) -> None:
    """GitHub lists a fork's workflows once its Actions button is clicked: exit 5, say what."""
    rig = build(tmp_path, workflows=workflows, deploy_id=None)
    with pytest.raises(WaitingOnOwner) as stop:
        STAGE.run(rig.context)
    assert stop.value.code == ExitCode.WAITING_ON_OWNER
    assert stop.value.step == "github-actions"
    text = str(stop.value)
    assert f"https://github.com/{FULL_NAME}/actions" in text
    assert "I understand my workflows, go ahead and enable them" in text
    assert "setup github" in text
    assert rig.writes() == []
    assert rig.gh.secret_calls() == []
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "I understand my workflows" in report.detail
    assert rig.writes() == []


def test_a_deploy_workflow_that_stays_inactive_after_enabling_is_a_provider_refusal(
    tmp_path: Path,
) -> None:
    """The enable is read back: a workflow GitHub still does not show active stops the run."""
    rig = build(tmp_path, workflows={101: "disabled_fork"})
    rig.runner.answer(
        ["gh", "api", "--method", "PUT", f"{BASE}/actions/workflows/101/enable"], stdout=""
    )
    with pytest.raises(ProviderRefused, match=r"is disabled_fork") as stop:
        STAGE.run(rig.context)
    assert stop.value.step == "github-workflows"


def test_workflows_are_read_page_by_page(tmp_path: Path) -> None:
    """A page of 100 means there may be another: the second page's workflow is enabled.

    The deploy workflow, 101, is on the second page too.
    """
    workflows = dict.fromkeys(range(1, 151), "active")
    workflows[120] = "disabled_fork"
    rig = build(tmp_path, workflows=workflows, secrets=set(SECRETS))
    rig.record.update(aws_account_id_set=ACCOUNT_ID, aws_deploy_role_arn_set=ROLE_ARN)
    rig.queue_role()
    STAGE.run(rig.context)
    listings = rig.runner.calls_to("gh", "api", "--method", "GET", f"{BASE}/actions/workflows")
    # Two pages to find the disabled one, and two again to read it back as active.
    assert [("page=1" in call.args, "page=2" in call.args) for call in listings] == [
        (True, False),
        (False, True),
        (True, False),
        (False, True),
    ]
    assert [call.args[4] for call in rig.writes()] == [f"{BASE}/actions/workflows/120/enable"]


def test_a_subject_that_is_not_immutable_is_switched_on(tmp_path: Path) -> None:
    """docs/setup-by-hand.md 3.1: PUT `use_default` and `use_immutable_subject`, then read it."""
    rig = build(tmp_path, immutable=False, secrets=set(SECRETS))
    rig.record.update(aws_account_id_set=ACCOUNT_ID, aws_deploy_role_arn_set=ROLE_ARN)
    rig.queue_role()
    STAGE.run(rig.context)
    (write,) = rig.writes()
    assert write.args[4] == f"{BASE}/actions/oidc/customization/sub"
    assert _body(write) == {"use_default": True, "use_immutable_subject": True}
    gets = rig.runner.calls_to(
        "gh", "api", "--method", "GET", f"{BASE}/actions/oidc/customization/sub"
    )
    assert len(gets) == 2  # noqa: PLR2004 - Before the PUT and after it.


def test_a_subject_that_is_immutable_but_not_the_default_is_switched_on(tmp_path: Path) -> None:
    """`use_immutable_subject` alone is not enough: `use_default` MUST be true too."""
    rig = build(tmp_path, immutable=True, use_default=False, secrets=set(SECRETS))
    _recorded(rig)
    rig.queue_role()
    STAGE.run(rig.context)
    (write,) = rig.writes()
    assert _body(write) == {"use_default": True, "use_immutable_subject": True}
    assert rig.world.use_default is True


def test_a_right_subject_without_a_prefix_is_a_provider_refusal(tmp_path: Path) -> None:
    """Once the subject is right, an answer with no `sub_claim_prefix` is GitHub's fault (6)."""
    rig = build(tmp_path)
    rig.gh.api(
        f"{BASE}/actions/oidc/customization/sub",
        {"use_default": True, "use_immutable_subject": True},
    )
    with pytest.raises(ProviderRefused, match=r"lacks `sub_claim_prefix`") as stop:
        STAGE.run(rig.context)
    assert stop.value.step == "github-oidc-subject"
    assert rig.gh.secret_calls() == []


def test_a_prefix_missing_after_the_put_is_a_provider_refusal(tmp_path: Path) -> None:
    """The same, after the PUT: the re-read says right and gives no prefix."""
    rig = build(tmp_path, immutable=False)
    rig.gh.api(
        f"{BASE}/actions/oidc/customization/sub",
        {"use_default": False, "use_immutable_subject": False},
    )

    def after_put(_call: RecordedCall) -> CommandResult:
        rig.gh.api(
            f"{BASE}/actions/oidc/customization/sub",
            {"use_default": True, "use_immutable_subject": True},
        )
        return _ok()

    rig.runner.answer(
        ["gh", "api", "--method", "PUT", f"{BASE}/actions/oidc/customization/sub"], after_put
    )
    with pytest.raises(ProviderRefused, match=r"lacks `sub_claim_prefix`"):
        STAGE.run(rig.context)


def test_a_subject_still_not_immutable_after_the_put_is_a_provider_refusal(
    tmp_path: Path,
) -> None:
    """The PUT is not believed: GitHub is read again, and a `false` stops the command (exit 6)."""
    rig = build(tmp_path, immutable=False, switch_sticks=False)
    with pytest.raises(ProviderRefused) as stop:
        STAGE.run(rig.context)
    assert stop.value.code == ExitCode.PROVIDER_REFUSED
    assert stop.value.step == "github-oidc-subject"
    assert "still not the immutable one" in str(stop.value)
    assert rig.gh.secret_calls() == []


def test_the_subjects_must_equal_case_for_case(tmp_path: Path) -> None:
    """Equal subjects pass, and the role is asked for by its name."""
    rig = build(tmp_path)
    rig.queue_role(SUBJECT)
    STAGE.run(rig.context)
    rig.aws.assert_no_pending()
    assert rig.world.secrets == set(SECRETS)


def test_subjects_that_differ_only_in_case_say_so_and_exit_3(tmp_path: Path) -> None:
    """The role trusts another case of the fork's name: `setup aws` redeploys it."""
    rig = build(tmp_path)
    rig.queue_role(SUBJECT.lower())
    with pytest.raises(CheckRefused) as stop:
        STAGE.run(rig.context)
    assert stop.value.code == ExitCode.REFUSED
    text = str(stop.value)
    assert "another case" in text
    assert SUBJECT in text
    assert SUBJECT.lower() in text
    assert "setup aws" in text
    assert rig.gh.secret_calls() == []


def test_subjects_that_differ_otherwise_name_both_and_exit_3(tmp_path: Path) -> None:
    """A role made for another repository id is refused, naming both subjects."""
    other = f"repo:Example-Owner@{OWNER_ID}/ItineraryWatch@1:ref:refs/heads/main"
    rig = build(tmp_path)
    rig.queue_role(other)
    with pytest.raises(CheckRefused) as stop:
        STAGE.run(rig.context)
    assert stop.value.code == ExitCode.REFUSED
    text = str(stop.value)
    assert other in text
    assert SUBJECT in text
    assert "another case" not in text


# The two commands a missing part of the `aws` stage's is answered with (E0.11-T01-S03).
AWS_THEN_GITHUB = (
    "Run `uv run itinerarywatch setup aws --domain example.com` first, then"
    " `uv run itinerarywatch setup github --domain example.com`."
)


def test_a_missing_role_says_to_run_setup_aws_first(tmp_path: Path) -> None:
    """IAM's `NoSuchEntity` is a check's refusal (exit 3), and the fork's keys are kept."""
    rig = build(tmp_path)
    # https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetRole.html: the error codes
    # include `NoSuchEntity`, with HTTP status 404.
    rig.aws.stubber("iam").add_client_error(
        "get_role",
        service_error_code="NoSuchEntity",
        service_message=f"The role with name {DEPLOY_ROLE_NAME} cannot be found.",
        http_status_code=404,
    )
    with pytest.raises(CheckRefused, match=r"setup aws") as stop:
        STAGE.run(rig.context)
    assert str(stop.value).endswith(AWS_THEN_GITHUB)
    assert rig.saved_record()["github_repository"] == FULL_NAME
    assert rig.gh.secret_calls() == []


def test_another_aws_refusal_is_a_provider_refusal(tmp_path: Path) -> None:
    """Anything but a missing role stops the command with AWS's words (exit 6)."""
    rig = build(tmp_path)
    rig.aws.stubber("iam").add_client_error(
        "get_role",
        service_error_code="AccessDenied",
        service_message="User is not authorized to perform: iam:GetRole",
        http_status_code=403,
    )
    with pytest.raises(ProviderRefused, match=r"not authorized to perform: iam:GetRole") as stop:
        STAGE.run(rig.context)
    assert stop.value.provider == "AWS"


def test_the_two_secrets_go_on_standard_input_and_never_in_the_arguments(tmp_path: Path) -> None:
    """D168 and D92: each value is on standard input; no `--body`; no value in any argument."""
    rig = build(tmp_path)
    rig.queue_role()
    STAGE.run(rig.context)
    calls = rig.gh.secret_calls()
    assert [(call.args[3], call.stdin) for call in calls] == list(SECRETS.items())
    for call in calls:
        assert "--body" not in call.args
        assert not any(value in " ".join(call.args) for value in SECRETS.values())
    assert not any(value in rig.stream.getvalue() for value in SECRETS.values())


def test_a_secret_the_record_says_was_set_but_github_lacks_is_set_again(tmp_path: Path) -> None:
    """The record is not believed alone: GitHub's `404` for the secret sets it again."""
    rig = build(
        tmp_path,
        secrets={ACCOUNT_ID_SECRET},
        record={"aws_account_id_set": ACCOUNT_ID, "aws_deploy_role_arn_set": ROLE_ARN},
    )
    rig.queue_role()
    STAGE.run(rig.context)
    assert [call.args[3] for call in rig.gh.secret_calls()] == [DEPLOY_ROLE_ARN_SECRET]
    reads = rig.runner.calls_to(
        "gh", "api", "--method", "GET", f"{BASE}/actions/secrets/{DEPLOY_ROLE_ARN_SECRET}"
    )
    assert len(reads) == 1


def test_a_secret_the_record_says_was_set_to_another_value_is_set_again(tmp_path: Path) -> None:
    """A value that has changed since the record is set again, though GitHub has the secret."""
    rig = build(
        tmp_path,
        secrets=set(SECRETS),
        record={"aws_account_id_set": "999999999999", "aws_deploy_role_arn_set": ROLE_ARN},
    )
    rig.queue_role()
    STAGE.run(rig.context)
    assert [call.args[3] for call in rig.gh.secret_calls()] == [ACCOUNT_ID_SECRET]
    assert rig.record["aws_account_id_set"] == ACCOUNT_ID


def test_a_secret_github_has_but_the_record_does_not_say_is_set(tmp_path: Path) -> None:
    """With no record of it, the command sets the secret: it cannot know the value is right."""
    rig = build(tmp_path, secrets=set(SECRETS))
    rig.queue_role()
    STAGE.run(rig.context)
    assert len(rig.gh.secret_calls()) == len(SECRETS)


@pytest.mark.parametrize(
    ("account_id", "role_arn", "needle"),
    [(None, ROLE_ARN, "account"), (ACCOUNT_ID, None, "deploy role's ARN")],
)
def test_a_missing_aws_record_says_to_run_setup_aws_first(
    tmp_path: Path, account_id: str | None, role_arn: str | None, needle: str
) -> None:
    """Either value missing is a refusal (exit 3) that sets no secret."""
    rig = build(
        tmp_path, account_id=account_id, role_arn=role_arn, actions_enabled=False, immutable=False
    )
    with pytest.raises(CheckRefused, match=r"setup aws") as stop:
        STAGE.run(rig.context)
    assert needle in str(stop.value)
    assert str(stop.value).endswith(AWS_THEN_GITHUB)
    # The prerequisites are read first, so that nothing was called, written or saved.
    assert rig.runner.calls == []
    assert rig.world.actions_enabled is False
    assert not rig.context.saved_path.exists()


def test_a_refusal_that_is_not_a_missing_secret_stops_the_command(tmp_path: Path) -> None:
    """Only `HTTP 404` means absent: a `403` for the secret is GitHub's refusal (exit 6)."""
    rig = build(tmp_path)
    rig.gh.refuse(
        ["api", "--method", "GET", f"{BASE}/actions/secrets/{ACCOUNT_ID_SECRET}"],
        "gh: Resource not accessible by personal access token (HTTP 403)",
    )
    rig.queue_role()  # `state` reads the role before the secrets.
    with pytest.raises(ProviderRefused, match=r"HTTP 403") as stop:
        STAGE.state(rig.context)
    assert stop.value.code == ExitCode.PROVIDER_REFUSED


def test_check_refuses_a_gh_that_is_not_signed_in(tmp_path: Path) -> None:
    """`gh auth status` failing is a refusal (exit 3) that says to run `gh auth login`."""
    rig = build(tmp_path)
    rig.gh.refuse(
        ["auth", "status"], "You are not logged into any GitHub hosts. Run gh auth login."
    )
    with pytest.raises(CheckRefused, match=r"gh auth login") as stop:
        STAGE.check(rig.context)
    assert "not logged into any GitHub hosts" in str(stop.value)
    assert rig.runner.calls_to("gh", "api") == []
    (call,) = rig.runner.calls_to("gh", "auth", "status")
    assert call.args == ("gh", "auth", "status", "--hostname", "github.com", "--active")


@pytest.mark.parametrize("scopes", ["workflow", "read:org", ""])
def test_check_refuses_a_token_without_the_repo_scope(tmp_path: Path, scopes: str) -> None:
    """`repo` covers every endpoint the stage calls, so it is the one scope required."""
    rig = build(tmp_path, scopes=scopes)
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(rig.context)
    text = str(stop.value)
    assert "lacks the repo scope." in text
    assert "gh auth refresh --scopes repo`" in text
    assert "workflow" not in text


def test_check_does_not_need_the_workflow_scope(tmp_path: Path) -> None:
    """No endpoint of this stage needs `workflow`: `repo` alone passes."""
    rig = build(tmp_path, scopes="repo")
    STAGE.check(rig.context)


def test_check_passes_a_token_that_has_no_scopes_header(tmp_path: Path) -> None:
    """A token that is not OAuth's has no header; a later refusal is GitHub's own (D171)."""
    rig = build(tmp_path, scopes=None)
    STAGE.check(rig.context)
    assert rig.writes() == []


def test_check_passes_with_the_scopes_and_the_admin_right(tmp_path: Path) -> None:
    """A signed-in `gh` with both scopes, administering a fork, passes without writing."""
    rig = build(tmp_path, actions_enabled=False, immutable=False)
    STAGE.check(rig.context)
    assert rig.writes() == []
    assert rig.runner.calls_to("gh", "auth", "status")
    assert rig.runner.calls_to("gh", "api", "--method", "GET", BASE)


def test_check_refuses_a_gh_that_does_not_administer_the_fork(tmp_path: Path) -> None:
    """Setting secrets and Actions needs admin on the fork (exit 3)."""
    rig = build(tmp_path, admin=False)
    with pytest.raises(CheckRefused, match=r"not an administrator of Example-Owner/") as stop:
        STAGE.check(rig.context)
    assert stop.value.code == ExitCode.REFUSED


def test_a_clone_that_is_not_a_fork_is_refused_by_check_and_run(tmp_path: Path) -> None:
    """`read_fork` refuses a repository that is not a fork (exit 3)."""
    rig = build(tmp_path, is_fork=False)
    with pytest.raises(CheckRefused, match=r"is not a fork"):
        STAGE.check(rig.context)
    with pytest.raises(CheckRefused, match=r"is not a fork"):
        STAGE.run(rig.context)
    assert rig.writes() == []


def test_the_upstream_is_refused_by_check_and_run(tmp_path: Path) -> None:
    """`read_fork` refuses `SixbucksSolutions/ItineraryWatch`, and nothing is written to it."""
    rig = build(tmp_path)
    rig.runner.answer(
        ["git", "remote", "get-url", "origin"],
        stdout="https://github.com/SixbucksSolutions/ItineraryWatch.git\n",
    )
    rig.gh.api(
        "repos/SixbucksSolutions/ItineraryWatch",
        {
            "full_name": "SixbucksSolutions/ItineraryWatch",
            "id": 1,
            "owner": {"id": 2},
            "fork": False,
            "permissions": {"admin": True},
        },
    )
    with pytest.raises(CheckRefused, match=r"the upstream"):
        STAGE.check(rig.context)
    with pytest.raises(CheckRefused, match=r"the upstream"):
        STAGE.run(rig.context)
    assert rig.writes() == []
    assert "github" not in rig.context.saved.stages


def test_check_and_state_make_no_write_on_a_fork_that_needs_everything(tmp_path: Path) -> None:
    """Neither calls a PUT, a `secret set` or a variable, however much is wrong."""
    rig = build(tmp_path, actions_enabled=False, workflows={101: "disabled_fork"}, immutable=False)
    STAGE.check(rig.context)
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert rig.writes() == []
    assert not rig.context.saved_path.exists()


def test_plan_calls_no_provider(tmp_path: Path) -> None:
    """`plan` is lines only: no `gh`, no `git`, no AWS."""
    rig = build(tmp_path)
    lines = STAGE.plan(rig.context)
    assert lines
    assert rig.runner.calls == []
    assert rig.aws.stubbers == {}
    assert_lines_capitalized("\n".join(lines))


def test_state_is_done_when_everything_is_right(tmp_path: Path) -> None:
    """The fork reads, Actions are on, no workflow is disabled, the subjects equal, both secrets."""
    rig = build(tmp_path, secrets=set(SECRETS))
    rig.queue_role()
    report = STAGE.state(rig.context)
    assert report.state == StageState.DONE
    assert rig.writes() == []


@pytest.mark.parametrize(
    ("changes", "queue", "needle"),
    [
        ({"is_fork": False}, False, "is not a fork"),
        ({"actions_enabled": False}, False, "Actions are off"),
        ({"workflows": {101: "active", 102: "disabled_fork"}}, False, "Workflow 102"),
        ({"immutable": False}, False, "not the immutable one"),
        ({"secrets": {DEPLOY_ROLE_ARN_SECRET}}, True, f"secret {ACCOUNT_ID_SECRET} is not set"),
        ({"secrets": {ACCOUNT_ID_SECRET}}, True, f"secret {DEPLOY_ROLE_ARN_SECRET} is not set"),
    ],
)
def test_state_names_the_first_thing_that_is_not_done(
    tmp_path: Path, changes: dict[str, Any], *, queue: bool, needle: str
) -> None:
    """`NOT_DONE`, with the first failing thing named, and no write."""
    rig = build(tmp_path, **{"secrets": set(SECRETS), **changes})
    if queue:
        rig.queue_role()
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert needle in report.detail
    assert rig.writes() == []


def test_state_says_not_done_for_a_role_that_trusts_another_subject(tmp_path: Path) -> None:
    """A role whose subject differs, or is missing, is `NOT_DONE` with the refusal's words."""
    rig = build(tmp_path, secrets=set(SECRETS))
    rig.queue_role(SUBJECT.lower())
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "another case" in report.detail
    rig = build(tmp_path, secrets=set(SECRETS))
    rig.aws.stubber("iam").add_client_error(
        "get_role", service_error_code="NoSuchEntity", http_status_code=404
    )
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "setup aws" in report.detail


def test_set_instance_variable_gives_the_json_on_standard_input(tmp_path: Path) -> None:
    """`gh variable set NAME --repo R`, the file's text on standard input, no `--body`."""
    rig = build(tmp_path)
    rig.gh.succeed(["variable", "set"])
    instance = {"domain": "example.com", "awsRegion": "eu-west-1", "apiCertificateId": None}
    fork = Fork(FULL_NAME, str(OWNER_ID), str(REPOSITORY_ID))
    set_instance_variable(rig.context, fork, instance)
    (call,) = rig.runner.calls_to("gh", "variable", "set")
    assert call.args == ("gh", "variable", "set", "ITINERARYWATCH_INSTANCE", "--repo", FULL_NAME)
    assert "--body" not in call.args
    assert call.stdin == json.dumps(instance, indent=2) + "\n"
    assert call.stdin.endswith("}\n")
    assert "example.com" not in rig.stream.getvalue()
    assert "ITINERARYWATCH_INSTANCE" in rig.stream.getvalue()


def test_set_instance_variable_passes_a_refusal_on(tmp_path: Path) -> None:
    """`gh`'s refusal stops the command with its words (exit 6)."""
    rig = build(tmp_path)
    rig.gh.refuse(["variable", "set"], "gh: Resource not accessible (HTTP 403)")
    fork = Fork(FULL_NAME, str(OWNER_ID), str(REPOSITORY_ID))
    with pytest.raises(ProviderRefused, match=r"HTTP 403") as stop:
        set_instance_variable(rig.context, fork, {"domain": "example.com"})
    assert stop.value.step == "github-variable"


def test_token_scopes_reads_the_header_in_any_case_and_only_in_the_headers() -> None:
    """`X-OAuth-Scopes` is found whatever its case, and not in the body."""
    headers = "HTTP/2.0 200 OK\r\nx-oauth-scopes: repo, workflow, read:org\r\n\r\n{}"
    assert token_scopes(headers) == ["repo", "workflow", "read:org"]
    assert token_scopes("HTTP/2.0 200 OK\nX-OAUTH-SCOPES:\n\n{}") == []
    assert token_scopes("HTTP/2.0 200 OK\r\nContent-Type: x\r\n\r\nX-OAuth-Scopes: repo") is None


def test_trust_subject_reads_a_dict_a_url_encoded_string_and_a_list_of_statements() -> None:
    """The role's subject is found in each form GetRole's document comes in."""
    document = {
        "Statement": [
            {"Effect": "Deny"},
            {"Condition": {"StringEquals": {"token.actions.githubusercontent.com:sub": SUBJECT}}},
        ]
    }
    assert trust_subject(document) == SUBJECT
    assert trust_subject(quote(json.dumps(document))) == SUBJECT
    assert trust_subject({"Statement": document["Statement"][1]}) == SUBJECT
    assert trust_subject({"Statement": [{"Effect": "Allow"}]}) is None
    assert trust_subject("not json %7B") is None
    assert trust_subject(None) is None


def test_an_answer_that_is_not_an_object_is_a_provider_refusal(tmp_path: Path) -> None:
    """A JSON list where GitHub documents an object stops the command (exit 6)."""
    rig = build(tmp_path)
    rig.gh.api(f"{BASE}/actions/permissions", [])
    with pytest.raises(ProviderRefused, match=r"not a JSON object") as stop:
        STAGE.run(rig.context)
    assert stop.value.step == "github-actions"


def test_a_permissions_answer_without_enabled_is_a_provider_refusal(tmp_path: Path) -> None:
    """https://docs.github.com/en/rest/actions/permissions says `enabled` is always there."""
    rig = build(tmp_path)
    rig.gh.api(f"{BASE}/actions/permissions", {"allowed_actions": "all"})
    with pytest.raises(ProviderRefused, match=r"lacks `enabled`"):
        STAGE.run(rig.context)
    assert rig.writes() == []


@pytest.mark.parametrize(
    "item",
    [
        {"name": "A", "path": DEPLOY_WORKFLOW_PATH, "state": "active"},
        {"id": 1, "name": "A", "path": DEPLOY_WORKFLOW_PATH},
        {"id": 1, "name": "A", "state": "active"},
        "not an object",
    ],
    ids=["no-id", "no-state", "no-path", "not-an-object"],
)
def test_a_workflow_without_an_id_a_state_or_a_path_is_a_provider_refusal(
    tmp_path: Path, item: object
) -> None:
    """https://docs.github.com/en/rest/actions/workflows: each workflow has all three."""
    rig = build(tmp_path)
    rig.gh.api(f"{BASE}/actions/workflows", {"total_count": 1, "workflows": [item]})
    with pytest.raises(ProviderRefused, match=r"lacks an `id`, a `state` or a `path`") as stop:
        STAGE.run(rig.context)
    assert stop.value.step == "github-workflows"
    rig.gh.api(f"{BASE}/actions/workflows", {"total_count": 0})
    with pytest.raises(ProviderRefused, match=r"lacks `workflows`"):
        STAGE.run(rig.context)


def test_a_role_whose_trust_names_no_subject_is_refused_with_exit_3(tmp_path: Path) -> None:
    """A trust policy with no `...:sub` condition: `setup aws` redeploys the role."""
    rig = build(tmp_path)
    rig.queue_role(condition={"StringEquals": {"token.actions.githubusercontent.com:aud": "x"}})
    with pytest.raises(CheckRefused, match=r"names no subject") as stop:
        STAGE.run(rig.context)
    assert stop.value.code == ExitCode.REFUSED
    assert "setup aws" in str(stop.value)
    assert rig.gh.secret_calls() == []


def test_a_botocore_failure_is_a_provider_refusal(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An AWS call that fails before an answer, such as no route to IAM, stops with exit 6."""
    rig = build(tmp_path)

    class _Unreachable:
        def get_role(self, **_arguments: object) -> object:
            raise EndpointConnectionError(endpoint_url="https://iam.amazonaws.com")

    monkeypatch.setattr(rig.context.providers.aws, "iam", _Unreachable)
    with pytest.raises(ProviderRefused, match=r"Could not connect to the endpoint URL") as stop:
        STAGE.run(rig.context)
    assert stop.value.provider == "AWS"
    assert stop.value.code == ExitCode.PROVIDER_REFUSED
