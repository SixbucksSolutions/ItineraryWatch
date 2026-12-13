"""Tests of the setup command's frame: its help, its output, its stages' order and its exit codes.

RFC 2119 keywords; the capitals are load-bearing (D167, D168, E0.10-T01-S01). Every test runs the
command in a `World` of its own: a temporary home, in-memory streams, a runner that runs nothing
and, where a stage's behaviour is the point, stages that only record that they were called. No
test reaches a provider, a network or the owner's home.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import (
    CheckRefused,
    CommandError,
    NotBuilt,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.stages import STAGE_NAMES, TOOLS, StageState, default_stages
from itinerarywatch_setup.values import skeleton
from tests.setup_rig import (
    DOMAIN,
    REQUIRED_FLAGS,
    Rig,
    assert_lines_capitalized,
    hide_built_parts,
    invoke,
    make_rig,
    owner_values,
)

if TYPE_CHECKING:
    from pathlib import Path


@pytest.fixture(autouse=True)
def _frame_only(monkeypatch: pytest.MonkeyPatch) -> None:
    """These are the frame's own tests: a story's stage, step or DNS writer never changes them."""
    hide_built_parts(monkeypatch)


SETUP = ["setup", *REQUIRED_FLAGS]
# The stages `setup` runs after `check`, in order.
AFTER_CHECK = list(STAGE_NAMES[1:])
PROVIDER_WORDS = "the zone is not active (code 1049)"


def _words(text: str) -> str:
    # Help wraps its lines, so a paragraph is compared by its words.
    return " ".join(text.split())


def _help(rig: Rig, capsys: pytest.CaptureFixture[str], argv: list[str]) -> tuple[int, str]:
    code = invoke(rig, argv)
    return code, capsys.readouterr().out + rig.output()


def _list(value: object) -> list[object]:
    assert isinstance(value, list)
    return value


def _nothing_saved(rig: Rig) -> bool:
    return not (rig.home / ".itinerarywatch").exists() or not any(
        (rig.home / ".itinerarywatch").iterdir()
    )


# Help at every level (D167).


@pytest.mark.parametrize(
    ("argv", "words"),
    [
        (["--help"], ["setup", "status", "teardown", "values", "--output", "--dry-run"]),
        (
            ["setup", "--help"],
            [*STAGE_NAMES, "--domain", "--admin-email", "--aws-region", "--values"],
        ),
        (["status", "--help"], ["--domain", "--values"]),
        (["teardown", "--help"], ["--domain", "--values", "--delete-data"]),
        (["values", "--help"], ["--domain", "--values", "--skeleton"]),
    ],
    ids=["top", "setup", "status", "teardown", "values"],
)
def test_help_at_each_level_exits_0_and_says_what_it_takes(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], argv: list[str], words: list[str]
) -> None:
    """D167: `--help` at every level, AWS CLI style: it exits 0 and names the flags and stages."""
    code, text = _help(make_rig(tmp_path), capsys, argv)
    assert code == 0
    for word in words:
        assert word in text


@pytest.mark.parametrize("argv", [["--help"], ["setup", "--help"], ["teardown", "--help"]])
def test_no_help_offers_a_flag_for_a_credential(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], argv: list[str]
) -> None:
    """D168: no flag takes a token or a secret; one lands in the shell's history."""
    _, text = _help(make_rig(tmp_path), capsys, argv)
    assert "--token" not in text
    assert "--secret" not in text
    assert "--password" not in text


@pytest.mark.parametrize("stage", STAGE_NAMES)
def test_each_stage_has_help_of_its_own(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], stage: str
) -> None:
    """D167: `setup <stage> --help` is that stage's own description."""
    expected = next(each for each in default_stages() if each.name == stage)
    code, text = _help(make_rig(tmp_path, fake_stages=False), capsys, ["setup", stage, "--help"])
    assert code == 0
    assert stage in text
    assert _words(expected.description) in _words(text)


# Usage errors exit 2, and in JSON mode still give the one object.

BAD_COMMAND_LINES = [
    ["setup", "--bogus"],
    ["--bogus", "setup"],
    ["status", "--bogus"],
    ["values", "--bogus"],
    ["setup", "nosuchstage"],
    ["nosuchcommand"],
    ["--output", "xml", "setup"],
    ["setup", "--token", "not-a-real-token-0000"],
    ["--token", "not-a-real-token-0000", "setup"],
]


@pytest.mark.parametrize("argv", BAD_COMMAND_LINES)
def test_a_usage_error_exits_2_in_text_mode(tmp_path: Path, argv: list[str]) -> None:
    """Argparse's own usage errors exit 2; no flag accepts a token, and `--token` is unknown."""
    rig = make_rig(tmp_path)
    assert invoke(rig, argv) == 2  # noqa: PLR2004 - The usage exit code, D167.
    assert rig.output().strip()
    assert rig.runner.calls == []
    assert _nothing_saved(rig)


@pytest.mark.parametrize(
    "argv",
    [
        ["--output", "json", "setup", "--bogus"],
        ["setup", "--output", "json", "--bogus"],
        ["setup", "--bogus", "--output", "json"],
        ["--output", "json", "status", "--bogus"],
        ["--output", "json", "setup", "nosuchstage"],
        ["--output", "json", "setup", "--token", "not-a-real-token-0000"],
        ["--output", "json", "nosuchcommand"],
    ],
)
def test_a_usage_error_in_json_mode_is_one_json_object(tmp_path: Path, argv: list[str]) -> None:
    """D167: with `--output json` standard output is ONE JSON object, an error included."""
    rig = make_rig(tmp_path)
    assert invoke(rig, argv) == 2  # noqa: PLR2004 - The usage exit code, D167.
    result = rig.result()
    assert result["exit_code"] == 2  # noqa: PLR2004 - The usage exit code, D167.
    assert result["outcome"] == "usage"
    assert isinstance(result["message"], str)
    assert result["message"]


def test_a_missing_required_value_is_a_usage_error_naming_the_flag(tmp_path: Path) -> None:
    """The message names the flag the owner leaves out, and starts with a capital."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["setup", "--domain", DOMAIN, "--aws-region", "eu-west-1"]) == 2  # noqa: PLR2004
    assert "--admin-email" in rig.output()
    assert_lines_capitalized(rig.output())
    assert rig.log == []
    assert _nothing_saved(rig)


def test_a_bad_value_is_a_usage_error_naming_the_key(tmp_path: Path) -> None:
    """The check of a value is named by the owner's key, `check_time`, not the instance's."""
    rig = make_rig(tmp_path)
    assert invoke(rig, [*SETUP, "--check-time", "12:00"]) == 2  # noqa: PLR2004
    assert "check_time" in rig.output()
    assert "checkerScheduleTime" not in rig.output()
    assert_lines_capitalized(rig.output())
    assert rig.log == []


# `values`.


def test_values_skeleton_prints_the_skeleton_as_json(tmp_path: Path) -> None:
    """D167: `values --skeleton` needs no other value, and changes nothing."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["values", "--skeleton"]) == 0
    assert json.loads(rig.stdout.getvalue()) == skeleton()
    assert _nothing_saved(rig)


def test_values_prints_the_resolved_values_and_saves_nothing(tmp_path: Path) -> None:
    """The flags, the defaults and the lower-cased address, as snake-case JSON."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["values", *REQUIRED_FLAGS]) == 0
    assert json.loads(rig.stdout.getvalue()) == owner_values().to_json()
    assert _nothing_saved(rig)
    assert rig.runner.calls == []


def test_values_reads_the_profile_from_the_environment(tmp_path: Path) -> None:
    """`aws_profile`'s default is `AWS_PROFILE`."""
    rig = make_rig(tmp_path, environ={"AWS_PROFILE": "example-profile"})
    assert invoke(rig, ["values", *REQUIRED_FLAGS]) == 0
    assert json.loads(rig.stdout.getvalue())["aws_profile"] == "example-profile"


def test_values_layers_a_flag_over_the_values_file(tmp_path: Path) -> None:
    """D167: `--values <file>` and a flag over it, the flag winning."""
    path = tmp_path / "values.json"
    path.write_text(
        json.dumps(
            {
                "domain": DOMAIN,
                "admin_email": "admin@example.com",
                "aws_region": "eu-west-1",
                "check_time": "08:00",
                "sender_name": "digest",
            }
        ),
        encoding="utf-8",
    )
    rig = make_rig(tmp_path / "home")
    assert invoke(rig, ["values", "--values", str(path), "--check-time", "07:30"]) == 0
    printed = json.loads(rig.stdout.getvalue())
    assert printed["check_time"] == "07:30"
    assert printed["sender_name"] == "digest"
    assert printed["domain"] == DOMAIN


def test_a_values_file_with_an_unknown_key_is_a_usage_error(tmp_path: Path) -> None:
    """A misspelt key is named, and the run stops."""
    path = tmp_path / "values.json"
    path.write_text(
        json.dumps({"domain": DOMAIN, "admin_emial": "a@example.com"}), encoding="utf-8"
    )
    rig = make_rig(tmp_path / "home")
    assert invoke(rig, ["setup", "--values", str(path)]) == 2  # noqa: PLR2004
    assert "admin_emial" in rig.output()
    assert rig.log == []


# `--output` and `--dry-run` in both positions.

PLAN_LINES = [f"Would run the {name} stage." for name in STAGE_NAMES]


def test_dry_run_changes_nothing_and_lists_every_stages_plan(tmp_path: Path) -> None:
    """D167: `--dry-run` prints the plan and changes nothing: no run, no save, no provider call."""
    rig = make_rig(tmp_path)
    assert invoke(rig, [*SETUP, "--dry-run"]) == 0
    assert [kind for _, kind in rig.log if kind == "run"] == []
    assert rig.runner.calls == []
    assert _nothing_saved(rig)
    for line in PLAN_LINES:
        assert line in rig.stdout.getvalue()
    assert_lines_capitalized(rig.output())


def test_dry_run_with_the_default_stages_says_what_is_not_built(tmp_path: Path) -> None:
    """The frame's placeholders plan "Not built yet" and call no provider."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, ["--dry-run", *SETUP]) == 0
    assert rig.stdout.getvalue().count("Not built yet") >= len(AFTER_CHECK)
    assert rig.runner.calls == []
    assert _nothing_saved(rig)
    assert_lines_capitalized(rig.output())


@pytest.mark.parametrize(
    "argv",
    [
        ["--output", "json", "--dry-run", *SETUP],
        ["--dry-run", "--output", "json", *SETUP],
        [*SETUP, "--output", "json", "--dry-run"],
        ["--output", "json", *SETUP, "--dry-run"],
        ["--dry-run", *SETUP, "--output", "json"],
    ],
    ids=["both-before", "swapped-before", "both-after", "output-first", "dry-run-first"],
)
def test_output_and_dry_run_are_accepted_before_and_after_the_subcommand(
    tmp_path: Path, argv: list[str]
) -> None:
    """D167: both flags in either position give the same one JSON object."""
    rig = make_rig(tmp_path)
    assert invoke(rig, argv) == 0
    result = rig.result()
    assert result["command"] == "setup"
    assert result["exit_code"] == 0
    assert result["outcome"] == "done"
    assert result["dry_run"] is True
    assert result["step"] is None
    lines = [str(line).strip() for line in _list(result["lines"])]
    for line in PLAN_LINES:
        assert line in lines
    assert [kind for _, kind in rig.log if kind == "run"] == []
    assert _nothing_saved(rig)


# `setup`.


def test_setup_runs_check_then_stops_at_the_first_stage_not_built(tmp_path: Path) -> None:
    """The frame's default stages: `check` passes, the next is not built, exit 1, values saved."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, SETUP) == 1
    assert "not built" in rig.output().lower()
    assert_lines_capitalized(rig.output())
    saved = rig.saved()
    assert saved is not None
    assert saved.values == owner_values().to_json()
    assert saved.values["admin_email"] == "admin@example.com"


def test_setup_in_json_mode_reports_the_failure_as_one_object(tmp_path: Path) -> None:
    """Exit 1 is `failed`; the object names the command and says what was not built."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, ["--output", "json", *SETUP]) == 1
    result = rig.result()
    assert result["command"] == "setup"
    assert result["exit_code"] == 1
    assert result["outcome"] == "failed"
    assert "not built" in str(result["message"]).lower()
    assert result["dry_run"] is False
    assert isinstance(result["stages"], list)
    assert isinstance(result["lines"], list)


def test_setup_check_alone_passes_when_every_tool_is_there(tmp_path: Path) -> None:
    """`check` changes nothing and, with the four tools found, is done."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, ["setup", "check", *REQUIRED_FLAGS]) == 0
    assert_lines_capitalized(rig.output())


@pytest.mark.parametrize("tool", TOOLS)
def test_setup_check_with_a_tool_missing_is_refused_naming_it(tmp_path: Path, tool: str) -> None:
    """Exit 3, and the owner is told which tool to install."""
    rig = make_rig(tmp_path, fake_stages=False, tools=[each for each in TOOLS if each != tool])
    assert invoke(rig, ["setup", "check", *REQUIRED_FLAGS]) == 3  # noqa: PLR2004
    assert tool in rig.output()
    assert_lines_capitalized(rig.output())
    json_rig = make_rig(
        tmp_path / "json", fake_stages=False, tools=[each for each in TOOLS if each != tool]
    )
    assert invoke(json_rig, ["--output", "json", "setup", "check", *REQUIRED_FLAGS]) == 3  # noqa: PLR2004
    result = json_rig.result()
    assert result["outcome"] == "refused"
    assert tool in str(result["message"])


def test_setup_with_a_tool_missing_stops_before_any_stage(tmp_path: Path) -> None:
    """The whole run stops at `check`, with exit 3; no provider's stage is reached."""
    rig = make_rig(tmp_path, fake_stages=False, tools=["aws", "gh", "node"])
    assert invoke(rig, SETUP) == 3  # noqa: PLR2004
    assert "clerk" in rig.output()
    assert "not built" not in rig.output().lower()


def test_setup_runs_every_stage_in_order_after_check(tmp_path: Path) -> None:
    """`check` first, then the six stages in `STAGE_NAMES` order, and each is recorded finished."""
    rig = make_rig(tmp_path)
    assert invoke(rig, SETUP) == 0
    assert rig.log[0][0] == "check"
    assert rig.ran() == AFTER_CHECK
    saved = rig.saved()
    assert saved is not None
    for name in AFTER_CHECK:
        assert saved.stages[name]["finished"] is True
    assert_lines_capitalized(rig.output())


def test_setup_in_json_mode_lists_the_stages_in_order(tmp_path: Path) -> None:
    """The object's `stages` has each stage once, in order, with its state."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["--output", "json", *SETUP]) == 0
    result = rig.result()
    assert result["exit_code"] == 0
    assert result["outcome"] == "done"
    names = [str(stage["name"]) for stage in _list(result["stages"]) if isinstance(stage, dict)]
    assert names == list(STAGE_NAMES)


def test_setup_with_one_stage_runs_check_first_and_that_stage_alone(tmp_path: Path) -> None:
    """D167: each stage is runnable alone with `setup <stage>`, and `check` runs first."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["setup", "aws", *REQUIRED_FLAGS]) == 0
    assert rig.log[0][0] == "check"
    assert rig.ran() == ["aws"]


def test_setup_check_runs_check_alone(tmp_path: Path) -> None:
    """`setup check` runs no other stage."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["setup", "check", *REQUIRED_FLAGS]) == 0
    assert rig.ran() == []


# Each error is its exit code, and the first one stops the run.

ERRORS: list[tuple[str, CommandError | RuntimeError, int, str, str | None, str | None]] = [
    # Stage, error, exit code, outcome, step, words the owner MUST read.
    (
        "cloudflare",
        WaitingOnWorld("zone-wait", "The zone is not active yet."),
        4,
        "waiting_on_world",
        "zone-wait",
        "The zone is not active yet.",
    ),
    (
        "clerk",
        WaitingOnOwner("clerk-login", "Run `clerk auth login`, then run this command again."),
        5,
        "waiting_on_owner",
        "clerk-login",
        "Run `clerk auth login`, then run this command again.",
    ),
    (
        "aws",
        # Cloudflare's API answers with an `errors` list of codes and messages, which the command
        # shows as they are: https://developers.cloudflare.com/fundamentals/api/get-started/
        ProviderRefused("Cloudflare", "zone lookup", PROVIDER_WORDS),
        6,
        "provider_refused",
        "zone lookup",
        PROVIDER_WORDS,
    ),
    (
        "github",
        CheckRefused("The clone's origin is the upstream and not a fork."),
        3,
        "refused",
        None,
        "The clone's origin is the upstream and not a fork.",
    ),
    ("ses", NotBuilt("Not built yet (E0.10-T03-S01)."), 1, "failed", None, "Not built yet"),
    ("deploy", RuntimeError("An unexpected failure."), 1, "failed", None, None),
]


@pytest.mark.parametrize(
    ("stage", "error", "code", "outcome", "step", "shown"),
    ERRORS,
    ids=[outcome + "-" + stage for stage, _, _, outcome, _, _ in ERRORS],
)
def test_a_stages_error_is_its_exit_code_and_stops_the_run(  # noqa: PLR0913, PLR0917
    tmp_path: Path,
    stage: str,
    error: Exception,
    code: int,
    outcome: str,
    step: str | None,
    shown: str | None,
) -> None:
    """Each error maps to its code; the stages before it ran, the stage after it did not."""
    rig = make_rig(tmp_path / "text", raises={stage: error})
    assert invoke(rig, SETUP) == code
    assert rig.ran() == AFTER_CHECK[: AFTER_CHECK.index(stage) + 1]
    if shown is not None:
        assert shown in rig.output()
        assert_lines_capitalized(rig.output())

    json_rig = make_rig(tmp_path / "json", raises={stage: error})
    assert invoke(json_rig, ["--output", "json", *SETUP]) == code
    result = json_rig.result()
    assert result["exit_code"] == code
    assert result["outcome"] == outcome
    if step is not None:
        assert result["step"] == step
    if shown is not None:
        assert shown in str(result["message"])


def test_a_stopped_run_saves_what_finished_and_not_what_stopped(tmp_path: Path) -> None:
    """D167: the next run takes up from there, so the save follows each finished stage."""
    rig = make_rig(tmp_path, raises={"aws": WaitingOnWorld("certificate", "Waiting on ACM.")})
    assert invoke(rig, SETUP) == 4  # noqa: PLR2004
    saved = rig.saved()
    assert saved is not None
    assert saved.stages["cloudflare"]["finished"] is True
    assert saved.stages.get("aws", {}).get("finished") is not True
    assert "github" not in saved.stages


def test_a_provider_refusal_is_shown_in_the_providers_own_words(tmp_path: Path) -> None:
    """D171: a provider's refusal stops the command with the provider's words and the step."""
    error = ProviderRefused("Cloudflare", "zone lookup", PROVIDER_WORDS)
    rig = make_rig(tmp_path, raises={"cloudflare": error})
    assert invoke(rig, SETUP) == 6  # noqa: PLR2004
    assert PROVIDER_WORDS in rig.output()
    assert "zone lookup" in rig.output()
    assert "Cloudflare" in rig.output()


# `status`.


def test_status_reports_every_stage_and_saves_nothing(tmp_path: Path) -> None:
    """docs/epics/v0.10.md: `status` reads every stage's state and changes nothing."""
    states = {
        "cloudflare": StageState.NOT_DONE,
        "aws": StageState.UNKNOWN,
        "ses": StageState.NOT_BUILT,
    }
    rig = make_rig(tmp_path, states=states)
    assert invoke(rig, ["status", *REQUIRED_FLAGS]) == 0
    assert rig.ran() == []
    for name in STAGE_NAMES:
        assert name in rig.output()
    assert _nothing_saved(rig)
    assert rig.runner.calls == []
    assert_lines_capitalized(rig.output())


def test_status_in_json_mode_gives_each_stages_state(tmp_path: Path) -> None:
    """The object's `stages` holds each stage in order with the state it reported."""
    states = {
        "cloudflare": StageState.NOT_DONE,
        "aws": StageState.UNKNOWN,
        "ses": StageState.NOT_BUILT,
    }
    rig = make_rig(tmp_path, states=states)
    assert invoke(rig, ["--output", "json", "status", *REQUIRED_FLAGS]) == 0
    result = rig.result()
    assert result["command"] == "status"
    reports = [stage for stage in _list(result["stages"]) if isinstance(stage, dict)]
    assert [report["name"] for report in reports] == list(STAGE_NAMES)
    assert {report["name"]: report["state"] for report in reports} == {
        "check": "done",
        "cloudflare": "not_done",
        "aws": "unknown",
        "github": "done",
        "clerk": "done",
        "ses": "not_built",
        "deploy": "done",
    }
    assert _nothing_saved(rig)


def test_status_with_the_default_stages_says_each_is_not_built(tmp_path: Path) -> None:
    """The frame's placeholders report `not_built`, and `check` is done."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, ["--output", "json", "status", *REQUIRED_FLAGS]) == 0
    reports = [stage for stage in _list(rig.result()["stages"]) if isinstance(stage, dict)]
    assert {report["name"]: report["state"] for report in reports} == {
        "check": "done",
        **dict.fromkeys(AFTER_CHECK, "not_built"),
    }
    assert _nothing_saved(rig)


# `teardown`.


def test_teardown_runs_its_steps_and_saves_the_values(tmp_path: Path) -> None:
    """`teardown` is saved like `setup` (D167), and each step runs once, in the order given."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["teardown", *REQUIRED_FLAGS]) == 0
    assert rig.steps_run() == ["fake-one", "fake-two"]
    assert rig.ran() == []
    assert rig.saved() is not None


def test_teardown_with_the_default_steps_says_it_is_not_built(tmp_path: Path) -> None:
    """The frame holds placeholders only for the teardown (E0.10-T03-S02): exit 1."""
    rig = make_rig(tmp_path, fake_stages=False)
    assert invoke(rig, ["teardown", *REQUIRED_FLAGS]) == 1
    assert "not built" in rig.output().lower()
    assert_lines_capitalized(rig.output())


def test_teardown_dry_run_changes_nothing(tmp_path: Path) -> None:
    """`--dry-run` runs no step and saves nothing."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["teardown", "--dry-run", *REQUIRED_FLAGS]) == 0
    assert rig.steps_run() == []
    assert _nothing_saved(rig)
