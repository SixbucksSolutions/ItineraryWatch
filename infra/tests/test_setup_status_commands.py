"""Every command `status` suggests is whole where the saved file does not hold what it was given.

RFC 2119 keywords; the capitals are load-bearing. The epic's "Every command the program suggests
is complete" (v0.11, D220, E0.11-T01-S03) and the saved file's rule (D175): `status` saves
nothing, so before any `setup` there is no saved file, and after one it holds the earlier values.
A `setup` it suggests MUST then carry every value given that the file lacks, and say after the
command that `--admin-email` and the address given now go with it, never the address itself.

- **Run through `main`**, with the real `github` and `deploy` stages over their own fakes, and no
  saved file, or one that holds earlier values, **every command `status` prints is found**.
- **Each parses with the real parser**, and **run with the saved file as it is** (absent, or the
  earlier one), plus `--admin-email` where the words say so, it resolves to the values `status` was
  given: it would not stop with exit 2 for a value the saved file lacks, nor set the instance up
  with another.
- **The words are in the sentence that gives the command**, so that one message's do not stand for
  another's.
- **No address is printed.**
"""

import dataclasses
import io
import re
import shlex
from typing import TYPE_CHECKING, Any

import httpx
import pytest

from itinerarywatch_setup import suggest
from itinerarywatch_setup.cli import build_parser
from itinerarywatch_setup.derive import derive_instance
from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stage_aws import guarded_account
from itinerarywatch_setup.stage_deploy import (
    RECORD_RUN_ID,
    RECORD_RUN_SHA256,
    RECORD_RUN_SUCCEEDED,
    RECORD_WEB_WORKER_DEPLOYED,
    instance_sha256,
)
from itinerarywatch_setup.stages import default_stages, default_teardown_steps
from itinerarywatch_setup.values import VALUE_KEYS, OwnerValues, read_values_file, resolve_values
from tests.setup_fakes import FakeAws, FakeClock, FakeRunner
from tests.setup_rig import DOMAIN, hide_other_stages, invoke, make_rig, owner_values
from tests.test_setup_stage_deploy import FULL_NAME as DEPLOY_FORK
from tests.test_setup_stage_deploy import UNVERIFIED, DeployWorld, Web, derived, stage_records
from tests.test_setup_stage_deploy import _user as clerk_user
from tests.test_setup_stage_github import SUBJECT, build
from tests.test_setup_stage_github import Rig as GithubRig

if TYPE_CHECKING:
    from pathlib import Path

    from tests.setup_rig import Rig

# What the owner gives `status`. The address has capitals, which resolving lower-cases (D164), and
# `--sender-name` is a value a saved file made by an earlier run does not hold.
ADDRESS = "Admin@Example.com"
GIVEN = [
    "--domain",
    DOMAIN,
    "--admin-email",
    ADDRESS,
    "--aws-region",
    "eu-west-1",
    "--sender-name",
    "digest",
]
ADDRESS_WORDS = "with --admin-email and the address given now"
PREFIX = suggest.RUN.split()
COMMAND = re.compile(r"`(uv run itinerarywatch[^`]*)`")


def _world(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    stage: str,
    runner: FakeRunner,
    aws: FakeAws | None = None,
) -> Rig:
    hide_other_stages(monkeypatch, stage)
    rig = make_rig(tmp_path, fake_stages=False)
    aws = aws or FakeAws()
    rig.world = dataclasses.replace(
        rig.world, runner=runner, aws_session_factory=aws.session_factory
    )
    return rig


def _status(rig: Rig) -> str:
    assert invoke(rig, ["status", *GIVEN]) in (0, 3)
    return rig.output()


def _would_run(command: str, saved: dict[str, str | None] | None, *, words: bool) -> OwnerValues:
    # The command as printed, through the real parser, with the address where the words say so,
    # resolved against the saved file as it is: an absent value that is required is exit 2.
    argv = shlex.split(command)[len(PREFIX) :]
    if words:
        argv = [*argv, "--admin-email", ADDRESS]
    parser = build_parser(
        Reporter(stream=io.StringIO()), default_stages(), default_teardown_steps()
    )
    args = parser.parse_args(argv)
    assert args.command == "setup"
    flags = {key: getattr(args, key, None) for key in VALUE_KEYS}
    values_file = getattr(args, "values_file", None)
    file_values = read_values_file(values_file) if values_file is not None else None
    return resolve_values(flags, file_values, saved, {})


def _given(saved: dict[str, str | None] | None) -> OwnerValues:
    parser = build_parser(
        Reporter(stream=io.StringIO()), default_stages(), default_teardown_steps()
    )
    args = parser.parse_args(["status", *GIVEN])
    flags = {key: getattr(args, key, None) for key in VALUE_KEYS}
    return resolve_values(flags, None, saved, {})


def _check(output: str, saved: dict[str, str | None] | None, *, at_least: int = 1) -> list[str]:
    """Find every command in `output` and make each one run as printed against the saved file."""
    commands = COMMAND.findall(output)
    assert len(commands) >= at_least, output
    assert ADDRESS.lower() not in output.lower()
    expected = _given(saved).to_json()
    # The words belong to the sentence that gives the command: another message's do not count.
    for sentence in re.split(r"(?<=\.)\s", output):
        for command in COMMAND.findall(sentence):
            words = ADDRESS_WORDS in sentence
            assert words, f"No address's words beside: {sentence}"
            resolved = _would_run(command, saved, words=words).to_json()
            assert resolved == expected, command
    return commands


def _earlier(**changes: str | None) -> dict[str, str | None]:
    # What an earlier `setup` saved: other optional values and another address.
    return owner_values(
        admin_email="earlier@example.com", sender_name="summaries", **changes
    ).to_json()


def _github_world(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, *, no_workflow: bool = False
) -> tuple[Rig, GithubRig]:
    world: dict[str, Any] = {"workflows": {}, "deploy_id": None} if no_workflow else {}
    github = build(tmp_path / "github", **world)
    return _world(tmp_path / "home", monkeypatch, "github", github.runner, github.aws), github


def test_status_with_no_saved_file_says_the_workflow_is_not_listed_with_a_whole_setup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """GitHub lists no deploy workflow: the setup carries the region and the sender's name."""
    rig, _github = _github_world(tmp_path, monkeypatch, no_workflow=True)
    output = _status(rig)
    assert rig.saved() is None
    (command,) = _check(output, None)
    assert "--aws-region eu-west-1" in command
    assert "--sender-name digest" in command


def test_status_with_no_saved_file_says_the_role_is_missing_with_two_whole_setups(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Two commands in one sentence: each is whole, and the address's words follow both."""
    rig, github = _github_world(tmp_path, monkeypatch)
    github.aws.stubber("iam").add_client_error(
        "get_role",
        service_error_code="NoSuchEntity",
        service_message="No role.",
        http_status_code=404,
    )
    output = _status(rig)
    commands = _check(output, None, at_least=2)
    assert [shlex.split(command)[3:5] for command in commands] == [
        ["setup", "aws"],
        ["setup", "github"],
    ]
    assert f", each {ADDRESS_WORDS}." in output
    assert output.count(ADDRESS_WORDS) == 1


@pytest.mark.parametrize(
    "role",
    [
        (SUBJECT, {}),
        (SUBJECT.upper(), None),
        ("repo:Another@1/Fork@2:ref:refs/heads/main", None),
    ],
    ids=["no-subject", "another-case", "another-subject"],
)
def test_status_with_no_saved_file_says_the_roles_trust_is_wrong_with_a_whole_setup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, role: tuple[str, dict[str, object] | None]
) -> None:
    """The role's subject is missing or not GitHub's: `setup aws` again, with the values given."""
    rig, github = _github_world(tmp_path, monkeypatch)
    github.queue_role(role[0], condition=role[1])
    output = _status(rig)
    (command,) = _check(output, None)
    assert shlex.split(command)[3:5] == ["setup", "aws"]
    assert f"again {ADDRESS_WORDS}, which redeploys" in output


def _deploy_world(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    stages: dict[str, dict[str, str | int | bool | None]],
) -> tuple[Rig, dict[str, str | None]]:
    # A saved file of an earlier `setup`: its values, the account, and these stages' records.
    earlier = _earlier()
    home = tmp_path / "home"
    runner = FakeRunner()
    DeployWorld(runner, FakeClock()).install()
    rig = _world(home, monkeypatch, "deploy", runner)
    SavedState(values=earlier, account_id="111122223333", stages=stages).save(
        saved_path(DOMAIN, home)
    )
    return rig, earlier


def _ran(**record: str | int | bool | None) -> dict[str, str | int | bool | None]:
    return {RECORD_RUN_ID: 9001, RECORD_RUN_SUCCEEDED: True, **record}


def test_status_after_an_earlier_setup_says_the_stages_not_recorded_with_a_whole_setup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The saved file lacks `sender_name` as given and the address: the setup says so."""
    rig, earlier = _deploy_world(tmp_path, monkeypatch, {"deploy": _ran()})
    output = _status(rig)
    (command,) = _check(output, earlier)
    assert shlex.split(command)[3:] == [
        "setup",
        "--domain",
        DOMAIN,
        "--sender-name",
        "digest",
    ]
    assert f"`{command}` {ADDRESS_WORDS}, which runs every stage in order" in output


def test_status_after_an_earlier_setup_says_the_clone_is_another_fork_with_two_whole_setups(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The recorded fork is not the clone's: `setup github`, then `setup deploy`, each whole."""
    records = stage_records()
    records["github"] = {**records["github"], "github_repository": "Other-Owner/Fork"}
    rig, earlier = _deploy_world(tmp_path, monkeypatch, {**records, "deploy": _ran()})
    output = _status(rig)
    commands = _check(output, earlier, at_least=2)
    assert [shlex.split(command)[3:5] for command in commands] == [
        ["setup", "github"],
        ["setup", "deploy"],
    ]
    assert DEPLOY_FORK in output
    assert output.count(ADDRESS_WORDS) == 1


def test_status_after_an_earlier_setup_says_the_deploy_ran_for_other_values_with_a_whole_setup(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The deploy's record is for another variable: `setup deploy`, with the values given."""
    records = {**stage_records(), "deploy": _ran(**{RECORD_RUN_SHA256: "0" * 64})}
    rig, earlier = _deploy_world(tmp_path, monkeypatch, records)
    output = _status(rig)
    (command,) = _check(output, earlier)
    assert shlex.split(command)[3:5] == ["setup", "deploy"]
    assert f"`{command}` {ADDRESS_WORDS} to deploy them." in output


def _clerk_world(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    users: list[dict[str, object]],
    *,
    app_recorded: bool = True,
) -> tuple[Rig, dict[str, str | None]]:
    # Everything before the first admin is done for the values given, so `status` asks Clerk.
    records = stage_records()
    if not app_recorded:
        del records["clerk"]["app_id"]
    done = _ran()
    done[RECORD_RUN_SHA256] = instance_sha256(derive_instance(_given(_earlier()), derived()))
    done[RECORD_WEB_WORKER_DEPLOYED] = True
    rig, earlier = _deploy_world(tmp_path, monkeypatch, {**records, "deploy": done})
    runner = FakeRunner()
    DeployWorld(runner, FakeClock(), users=users).install()
    rig.world = dataclasses.replace(
        rig.world, runner=runner, http_transport=httpx.MockTransport(Web().handle)
    )
    return rig, earlier


def test_status_after_an_earlier_setup_says_clerks_application_is_not_recorded(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`setup clerk`, then `setup deploy`: each whole, and the words follow both."""
    rig, earlier = _clerk_world(tmp_path, monkeypatch, [], app_recorded=False)
    output = _status(rig)
    commands = _check(output, earlier, at_least=2)
    assert [shlex.split(command)[3:5] for command in commands] == [
        ["setup", "clerk"],
        ["setup", "deploy"],
    ]
    assert f", each {ADDRESS_WORDS}." in output


@pytest.mark.parametrize(
    ("users", "ends"),
    [
        ([], ["to invite it."]),
        ([clerk_user()], ["to make it one."]),
        (
            [clerk_user(verification=UNVERIFIED)],
            ["to invite it.", "which makes it the first admin."],
        ),
    ],
    ids=["neither", "user", "unverified"],
)
def test_status_after_an_earlier_setup_says_the_admin_is_not_settled_with_a_whole_setup(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    users: list[dict[str, object]],
    ends: list[str],
) -> None:
    """No admin, a user that is none, and an unverified holder (D225): each `setup` is whole."""
    rig, earlier = _clerk_world(tmp_path, monkeypatch, users)
    output = _status(rig)
    commands = _check(output, earlier, at_least=len(ends))
    assert len(commands) == len(ends)
    for end in ends:
        assert end in output


def test_where_the_saved_file_holds_every_value_given_no_command_changes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The commands are the short ones, with `--domain` alone, and no words follow them."""
    rig, _earlier_values = _deploy_world(tmp_path, monkeypatch, {"deploy": _ran()})
    SavedState(
        values=_given(None).to_json(), account_id="111122223333", stages={"deploy": _ran()}
    ).save(saved_path(DOMAIN, tmp_path / "home"))
    output = _status(rig)
    assert f"`uv run itinerarywatch setup --domain {DOMAIN}`, which runs every stage" in output
    assert ADDRESS_WORDS not in output


def test_the_aws_guards_refusal_with_no_saved_file_gives_a_whole_setup(tmp_path: Path) -> None:
    """`guarded_account`, which `status` of a later stage and `setup` use, before any record.

    The context is the one `main` makes with no saved file: its saved state holds no value. The
    stage's other messages, which wait on AWS, are said by `setup` only, after it has saved.
    """
    rig = build(tmp_path, account_id=None)
    rig.context.saved.values = {}
    rig.context.values = _given(None)
    with pytest.raises(CheckRefused) as stop:
        guarded_account(rig.context)
    message = str(stop.value)
    (command,) = _check(message, None)
    assert shlex.split(command)[3:5] == ["setup", "aws"]
    assert f"`{command}` first {ADDRESS_WORDS}, then run the command again." in message
