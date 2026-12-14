"""`--dry-run` makes no provider call, in any command (D167, D176).

RFC 2119 keywords; the capitals are load-bearing. Every test here runs the command in a world
whose every provider fails the moment it is asked anything: boto3's session, the runner (and so
`gh`, `clerk`, `npx` and `git`), Cloudflare's and the plain HTTP client's transports, the token
prompt, the DNS writer, and the clock. Each attempt is recorded before it fails, so that a call a
stage catches and reports is still seen.

**The stages are the command's own**, the built ones and the frame's placeholders alike, so that
a stage a later story adds is held to the same rule as soon as it is there.
"""

import io
import json
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, NoReturn

import httpx
import pytest

from itinerarywatch_setup.cli import World, main
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stages import CheckStage, StageReport, StageState
from tests.setup_rig import DOMAIN, REQUIRED_FLAGS, assert_lines_capitalized, owner_values

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from pathlib import Path

    from boto3.session import Session

    from itinerarywatch_setup.dns import DnsWriter
    from itinerarywatch_setup.providers import CommandResult
    from itinerarywatch_setup.stages import Context

# A plainly false ARN, standing for a value the saved record holds and a dry run MUST NOT print.
RECORDED_ARN = "arn:aws:acm:eu-west-1:111122223333:certificate/11111111-2222-4333-8444-555555555555"
ACCOUNT = "111122223333"


@dataclass
class Attempts:
    """Every provider call attempted, by what was asked, each of which failed."""

    made: list[str] = field(default_factory=list)

    def fail(self, what: str) -> NoReturn:
        """Record the attempt, then fail it."""
        self.made.append(what)
        message = f"A dry run MUST NOT call a provider: {what}"
        raise AssertionError(message)


@dataclass
class FailingRunner:
    """A `CommandRunner` that runs nothing and finds nothing: every call fails."""

    attempts: Attempts

    def run(
        self,
        args: Sequence[str],
        *,
        stdin: str | None = None,
        env: Mapping[str, str] | None = None,
    ) -> CommandResult:
        """Fail: no command MAY run."""
        del stdin, env
        self.attempts.fail(f"run {list(args)!r}")

    def which(self, name: str) -> str | None:
        """Fail: not even a look for a tool."""
        self.attempts.fail(f"which {name}")


@dataclass
class FailingWorld:
    """A world whose every provider fails, and what the command printed in it."""

    attempts: Attempts
    world: World
    stdout: io.StringIO
    stderr: io.StringIO
    home: Path

    def output(self) -> str:
        """Return everything printed, standard output then standard error."""
        return self.stdout.getvalue() + self.stderr.getvalue()


def failing_world(home: Path, stages: Sequence[object] | None = None) -> FailingWorld:
    """Return a world in `home` whose every provider fails, with the command's own stages."""
    attempts = Attempts()
    stdout = io.StringIO()
    stderr = io.StringIO()

    def session(**kwargs: object) -> Session:
        attempts.fail(f"AWS session {kwargs!r}")

    def transport(request: httpx.Request) -> httpx.Response:
        attempts.fail(f"HTTP {request.method} {request.url}")

    def prompt(text: str) -> str:
        attempts.fail(f"prompt {text!r}")

    def dns_writer(context: Context) -> DnsWriter:
        del context
        attempts.fail("DNS writer")

    def sleep(seconds: float) -> None:
        attempts.fail(f"sleep {seconds}")

    def monotonic() -> float:
        attempts.fail("monotonic")

    world = World(
        home=home,
        environ={},
        stdout=stdout,
        stderr=stderr,
        runner=FailingRunner(attempts),
        stages=stages,  # type: ignore[arg-type]  # The spies are stages by their shape.
        aws_session_factory=session,
        cloudflare_transport=httpx.MockTransport(transport),
        prompt_secret=prompt,
        http_transport=httpx.MockTransport(transport),
        sleep=sleep,
        monotonic=monotonic,
        dns_writer_factory=dns_writer,
    )
    return FailingWorld(attempts, world, stdout, stderr, home)


def save_a_record(home: Path) -> None:
    """Write a saved file whose `aws` record holds a value a dry run MUST NOT print."""
    saved = SavedState(
        values=owner_values().to_json(),
        account_id=ACCOUNT,
        stages={"aws": {"certificate_arn": RECORDED_ARN, "finished": True}},
    )
    saved.save(saved_path(DOMAIN, home))


def nothing_written(home: Path) -> bool:
    """Say whether the command wrote no saved file (it MAY find one a test wrote)."""
    directory = home / ".itinerarywatch"
    return not directory.exists() or not any(directory.iterdir())


DRY_RUNS = [
    ["--dry-run", "status", *REQUIRED_FLAGS],
    ["status", *REQUIRED_FLAGS, "--dry-run"],
    ["--output", "json", "--dry-run", "status", *REQUIRED_FLAGS],
    ["--dry-run", "setup", *REQUIRED_FLAGS],
    ["--output", "json", "--dry-run", "setup", *REQUIRED_FLAGS],
    ["--dry-run", "setup", "aws", *REQUIRED_FLAGS],
    ["--dry-run", "setup", "check", *REQUIRED_FLAGS],
    ["--dry-run", "teardown", *REQUIRED_FLAGS],
    ["--output", "json", "--dry-run", "teardown", *REQUIRED_FLAGS, "--delete-data"],
]
DRY_RUN_IDS = [
    "status",
    "status-flag-after",
    "status-json",
    "setup",
    "setup-json",
    "setup-aws",
    "setup-check",
    "teardown",
    "teardown-json",
]


@pytest.mark.parametrize("argv", DRY_RUNS, ids=DRY_RUN_IDS)
@pytest.mark.parametrize("saved", [False, True], ids=["first-run", "saved-file"])
def test_a_dry_run_calls_no_provider(argv: list[str], tmp_path: Path, *, saved: bool) -> None:
    """Every command's dry run passes with every provider failing, and none is even asked."""
    if saved:
        save_a_record(tmp_path)
    failing = failing_world(tmp_path)
    assert main(argv, world=failing.world) == 0, failing.output()
    assert failing.attempts.made == []
    if not saved:
        assert nothing_written(tmp_path)
    if "json" in argv:
        result = json.loads(failing.stdout.getvalue())
        assert result["dry_run"] is True
        assert result["exit_code"] == 0
        assert_lines_capitalized("\n".join(str(line) for line in result["lines"]))
    else:
        assert "Dry run: nothing was changed or saved." in failing.output()
        assert_lines_capitalized(failing.output())


def test_a_dry_run_leaves_a_saved_file_as_it_was(tmp_path: Path) -> None:
    """`status --dry-run` and the others save nothing, even over a saved file."""
    save_a_record(tmp_path)
    path = saved_path(DOMAIN, tmp_path)
    before = path.read_bytes()
    for argv in DRY_RUNS:
        assert main(argv, world=failing_world(tmp_path).world) == 0
    assert path.read_bytes() == before


def test_status_dry_run_names_each_records_keys_and_no_value(tmp_path: Path) -> None:
    """D176: each stage's saved record by its keys; no ARN and no account id is printed."""
    save_a_record(tmp_path)
    failing = failing_world(tmp_path)
    argv = ["--output", "json", "--dry-run", "status", *REQUIRED_FLAGS]
    assert main(argv, world=failing.world) == 0
    result = json.loads(failing.stdout.getvalue())
    reports = {report["name"]: report for report in result["stages"]}
    assert reports["aws"]["state"] == "unknown"
    assert "certificate_arn, finished" in reports["aws"]["detail"]
    assert "holds no record" in reports["cloudflare"]["detail"]
    text = failing.stdout.getvalue()
    assert RECORDED_ARN not in text
    assert ACCOUNT not in text
    assert "records an AWS account" in text
    assert result["lines"][-1] == "Dry run: nothing was changed or saved."


class SpyStage:
    """A stage that records every call, so that a test can say which were made."""

    def __init__(self, name: str, calls: list[str]) -> None:
        """Hold the name and the shared list of calls."""
        self.name = name
        self.summary = f"Does the {name} step."
        self.description = f"The {name} stage's own help."
        self._calls = calls

    def check(self, context: Context) -> None:
        """Record the check."""
        del context
        self._calls.append(f"{self.name}.check")

    def plan(self, context: Context) -> list[str]:
        """Record the plan and return one line."""
        del context
        self._calls.append(f"{self.name}.plan")
        return [f"Would run the {self.name} stage."]

    def run(self, context: Context) -> None:
        """Record the run."""
        del context
        self._calls.append(f"{self.name}.run")

    def state(self, context: Context) -> StageReport:
        """Record the state, which a dry run MUST NOT ask for."""
        del context
        self._calls.append(f"{self.name}.state")
        return StageReport(self.name, StageState.DONE)


def test_status_dry_run_calls_no_stages_state_and_status_without_it_does(tmp_path: Path) -> None:
    """`status --dry-run` asks no stage for its state; `status` alone is unchanged."""
    calls: list[str] = []
    spies = [SpyStage("one", calls), SpyStage("two", calls)]
    stages = [CheckStage(spies, tools=()), *spies]
    failing = failing_world(tmp_path, stages)
    assert main(["--dry-run", "status", *REQUIRED_FLAGS], world=failing.world) == 0
    assert calls == []
    assert failing.attempts.made == []
    output = failing.stdout.getvalue()
    assert "Stage one: unknown. Dry run: its state was not read" in output
    failing = failing_world(tmp_path, stages)
    assert main(["status", *REQUIRED_FLAGS], world=failing.world) == 0
    # `check`'s state runs every other stage's check, then each stage's own state.
    assert calls == ["one.check", "two.check", "one.state", "two.state"]


def test_the_failing_world_sees_a_provider_call_when_one_is_made(tmp_path: Path) -> None:
    """The instrument can find something: `status` without `--dry-run` asks the providers."""
    save_a_record(tmp_path)
    failing = failing_world(tmp_path)
    main(["status", *REQUIRED_FLAGS], world=failing.world)
    assert failing.attempts.made != []
