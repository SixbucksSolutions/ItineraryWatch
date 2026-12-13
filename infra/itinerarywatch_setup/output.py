"""What the command prints: lines for a person, or one JSON object for an agent (D167).

RFC 2119 keywords; the capitals are load-bearing.

- **Every line a person reads MUST start with a capital** (AGENTS.md, "Writing").
- **`--output json` MUST print exactly one JSON object on standard output**, whatever the
  outcome, usage errors included; the lines a person would have read are in its `lines`.
- **No secret MAY be printed** (D168). The account's id and the admin's address MAY be, since
  the owner's checks compare them (docs/epics/v0.10.md, "Rules for every story").
"""

import json
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, TextIO

from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.stages import StageState

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import StageReport

_STATE_WORDS = {
    StageState.DONE: "done",
    StageState.NOT_DONE: "not done",
    StageState.UNKNOWN: "unknown",
    StageState.NOT_BUILT: "not built yet",
}
_CODE_WORDS = {
    ExitCode.DONE: "Done",
    ExitCode.FAILED: "Failed",
    ExitCode.USAGE: "The command line or the values are wrong",
    ExitCode.REFUSED: "Refused by a check",
    ExitCode.WAITING_ON_WORLD: "Waiting on the outside world; run the same command again later",
    ExitCode.WAITING_ON_OWNER: "Waiting on you; do what the message says, then run it again",
    ExitCode.PROVIDER_REFUSED: "A provider refused",
}


@dataclass(frozen=True)
class CommandOutcome:
    """How a run ended, for its last word.

    Attributes:
        command: The subcommand, such as `setup`, or `None` when none was parsed.
        exit_code: The code the run exits with.
        message: What happened, starting with a capital; empty when there is nothing to say.
        stage: The stage `setup` was asked for alone, if any.
        step: The step a waiting or refused run stopped at, if any.
        dry_run: Whether `--dry-run` was given.
        values: The values `values` printed, if any.
    """

    command: str | None
    exit_code: ExitCode
    message: str = ""
    stage: str | None = None
    step: str | None = None
    dry_run: bool = False
    values: dict[str, object] | None = None


@dataclass
class Reporter:
    """Prints a run's lines, or collects them for the one JSON object (D167).

    Attributes:
        stream: Standard output.
        json_mode: Whether `--output json` was given.
        error_stream: Where a failure's message goes in text mode; `stream` when `None`.
        lines: The lines collected in JSON mode.
        stages: Each stage's report, in the order given.
    """

    stream: TextIO
    json_mode: bool = False
    error_stream: TextIO | None = None
    lines: list[str] = field(default_factory=list)
    stages: list[StageReport] = field(default_factory=list)

    def line(self, text: str) -> None:
        """Print one line, or collect it in JSON mode."""
        if self.json_mode:
            self.lines.append(text)
        else:
            self.stream.write(text + "\n")
            self.stream.flush()

    def text(self, text: str) -> None:
        """Print or collect `text` line by line, such as a help or a JSON document."""
        for line in text.rstrip("\n").split("\n"):
            self.line(line)

    def stage(self, report: StageReport) -> None:
        """Record a stage's state, and say it in text mode."""
        self.stages.append(report)
        detail = f" {report.detail}" if report.detail else ""
        self.line(f"Stage {report.name}: {_STATE_WORDS[report.state]}.{detail}")

    def finish(self, result: CommandOutcome) -> None:
        """Say how the run ended: one JSON object in JSON mode, else its message, if any."""
        if self.json_mode:
            document = {
                "command": result.command,
                "stage": result.stage,
                "exit_code": int(result.exit_code),
                "outcome": result.exit_code.name.lower(),
                "message": result.message,
                "step": result.step,
                "stages": [
                    {"name": report.name, "state": str(report.state), "detail": report.detail}
                    for report in self.stages
                ],
                "lines": self.lines,
                "dry_run": result.dry_run,
                "values": result.values,
            }
            self.stream.write(json.dumps(document, indent=2) + "\n")
            self.stream.flush()
            return
        if not result.message:
            return
        stream = self.stream
        if result.exit_code != ExitCode.DONE and self.error_stream is not None:
            stream = self.error_stream
        stream.write(result.message + "\n")
        if result.step is not None:
            stream.write(f"Step: {result.step}.\n")
        if result.exit_code != ExitCode.DONE:
            stream.write(f"Exit code {int(result.exit_code)}: {_CODE_WORDS[result.exit_code]}.\n")
        stream.flush()
