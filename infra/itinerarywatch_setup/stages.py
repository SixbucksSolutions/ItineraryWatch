"""The stages of `setup`, the steps of `teardown`, and the runner that drives them (D167).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The stages") is the
design this follows:

- **The stages run in `STAGE_NAMES`' order**, each runnable alone with `setup <stage>`, and
  **every one MUST be idempotent** (D167): run again, it changes nothing that is already right,
  and finishes what a stopped run left.
- **`check` changes nothing**, and runs before every other stage.
- **The first error stops the run**, with its exit code; a stage that waits on the world or on
  the owner raises the error that says so, and the next run takes up from there.
- **`--dry-run` calls no stage's `run` and no provider, in any command** (D167, D176): `setup`
  and `teardown` print each stage's or step's plan, and `status` calls no stage's `state`, but
  says what each stage's saved record holds, by its keys only. Nothing is saved.
- **A stage is recorded as finished once its `run` returns**, as `finished` in its part of the
  saved file, and the saved file is written after each stage, and also when a stage stops the
  run, so that the ids it stored before it stopped are kept (D175).
- **A locked value MUST NOT change once a stage has finished** (`values.check_locked`, D175).

This story (E0.10-T01-S01) builds the frame and `check`'s look for the tools. **Each other stage
and each teardown step is found by its module's name** (`lookup.py`): the stage `aws` is
`itinerarywatch_setup.stage_aws`'s `STAGE`, and the teardown step `app-stack` is
`itinerarywatch_setup.teardown_app_stack`'s `STEP`. Until its story adds that module, the frame's
placeholder stands in, so that no story of E0.10-T02 or E0.10-T03 has to edit this file or
`cli.py`.
"""

import enum
import time
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Protocol, cast

from itinerarywatch_setup.dns import load_dns_writer_factory
from itinerarywatch_setup.errors import CheckRefused, CommandError, NotBuilt, UsageError
from itinerarywatch_setup.lookup import attribute, module_name, optional_module
from itinerarywatch_setup.values import check_locked

if TYPE_CHECKING:
    from collections.abc import Callable, Sequence
    from pathlib import Path

    from itinerarywatch_setup.dns import DnsWriter, DnsWriterFactory
    from itinerarywatch_setup.output import Reporter
    from itinerarywatch_setup.providers import Providers
    from itinerarywatch_setup.saved import SavedState
    from itinerarywatch_setup.values import OwnerValues

STAGE_NAMES = ("check", "cloudflare", "aws", "github", "clerk", "ses", "deploy")
CHECK_STAGE_NAME = "check"
# The record's key that says a stage's `run` returned (D175).
FINISHED = "finished"
# The tools `check` looks for on the `PATH` (docs/epics/v0.10.md, "The stages", 1). `npx`, which
# runs the pinned CDK CLI and the pinned Clerk CLI (D182), comes with `node`, so `clerk` is not
# looked for.
TOOLS = ("aws", "gh", "node")


class StageState(enum.StrEnum):
    """What `status` says of a stage."""

    DONE = "done"
    NOT_DONE = "not_done"
    UNKNOWN = "unknown"
    NOT_BUILT = "not_built"


@dataclass(frozen=True)
class StageReport:
    """A stage's state, with a detail for the owner, starting with a capital."""

    name: str
    state: StageState
    detail: str = ""


@dataclass
class Context:
    """What a stage works with: the values, the saved state, the providers and the output.

    Attributes:
        values: The owner's values, checked.
        saved: The saved state, which a stage MAY add its ids to (never a secret).
        saved_path: Where the saved state is written.
        providers: The providers a stage calls.
        dry_run: Whether `--dry-run` was given; nothing is changed or saved when it is.
        out: Where a stage's lines go.
        delete_data: Whether `teardown --delete-data` was given.
        sleep: How a stage waits, in seconds; the tests' clock takes its place.
        monotonic: The clock a stage measures its waits by, in seconds.
        dns_writer_factory: What makes the DNS writer, or `None` for `dns_writer`'s, by
            `lookup.py`'s convention.
        deferred: The refusals a teardown step leaves for the end of the run, so that the steps
            after it still run (D190): `run_teardown` raises the first once every step has run.
        data_table_kept: Whether the `data-table` step left the table as it is, for the items it
            holds, in this run. The `tokens` step says so in its last word: the `--delete-data`
            run to come needs the owner's Cloudflare token again.
    """

    values: OwnerValues
    saved: SavedState
    saved_path: Path
    providers: Providers
    dry_run: bool
    out: Reporter
    delete_data: bool = False
    sleep: Callable[[float], None] = time.sleep
    monotonic: Callable[[], float] = time.monotonic
    dns_writer_factory: DnsWriterFactory | None = None
    deferred: list[CommandError] = field(default_factory=list)
    data_table_kept: bool = False
    _dns_writer: DnsWriter | None = field(default=None, init=False, repr=False)

    def save(self) -> None:
        """Write the saved state, unless this is a dry run."""
        if not self.dry_run:
            self.saved.save(self.saved_path)

    def dns(self) -> DnsWriter:
        """Return the DNS writer, made at first use, since it needs the Cloudflare token."""
        if self._dns_writer is None:
            factory = self.dns_writer_factory or load_dns_writer_factory()
            self._dns_writer = factory(self)
        return self._dns_writer

    def record(self, stage: str) -> dict[str, str | int | bool | None]:
        """Return the stage's record in the saved state, made empty when there is none."""
        return self.saved.stages.setdefault(stage, {})


class Stage(Protocol):
    """One stage of `setup` (D167); E0.10-T02 and E0.10-T03 fill each in.

    Attributes:
        name: The stage's name, as `setup <name>` takes it.
        summary: One line for `setup --help`, starting with a capital.
        description: A paragraph for `setup <name> --help`, starting with a capital.
    """

    name: str
    summary: str
    description: str

    def check(self, context: Context) -> None:
        """Check what the stage needs, changing nothing; raise `CheckRefused` and the like.

        `check` runs every stage's check before any stage runs, on a first run too, so a
        stage's check MUST pass when the stages before it have not run yet. It checks only what
        is already wrong, such as a sign-in that fails or a resource that is another
        instance's, and MUST NOT depend on another stage's record in the saved file.
        """
        ...

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        ...

    def run(self, context: Context) -> None:
        """Do the stage, idempotently; raise an error of `errors` to stop.

        Ids it makes go in `context.record(name)`; the runner saves them even when it stops.
        """
        ...

    def state(self, context: Context) -> StageReport:
        """Say whether the stage is done, changing nothing."""
        ...


class TeardownStep(Protocol):
    """One step of `teardown` (docs/epics/v0.10.md, "`teardown`"); E0.10-T03-S02 fills them in.

    Attributes:
        name: The step's name.
        summary: One line for `teardown --help`, starting with a capital.
    """

    name: str
    summary: str

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        ...

    def run(self, context: Context) -> None:
        """Undo what the step names, idempotently."""
        ...

    def state(self, context: Context) -> StageReport:
        """Say whether what the step undoes is still there, changing nothing."""
        ...


@dataclass
class NotBuiltStage:
    """A stage a later story builds: its check passes, and its `run` stops the command.

    Attributes:
        name: The stage's name.
        summary: One line for help.
        story: The story that builds it, such as `E0.10-T02-S01`.
        description: A paragraph for its own help.
    """

    name: str
    summary: str
    story: str
    description: str = ""

    def __post_init__(self) -> None:
        """Give the description the summary and the story when none is given."""
        if not self.description:
            self.description = f"{self.summary}\nNot built yet: {self.story} builds it."

    def check(self, context: Context) -> None:
        """Pass: there is nothing to check yet."""

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say that the stage is not built yet."""
        return [f"Not built yet ({self.story})."]

    def run(self, context: Context) -> None:  # noqa: ARG002 - The interface has it.
        """Stop the command: the stage is not built yet.

        Raises:
            NotBuilt: Always.
        """
        message = f"The {self.name} stage is not built yet ({self.story})."
        raise NotBuilt(message)

    def state(self, context: Context) -> StageReport:  # noqa: ARG002 - The interface has it.
        """Say that the stage is not built yet."""
        return StageReport(self.name, StageState.NOT_BUILT, f"{self.story} builds it.")


@dataclass
class NotBuiltTeardownStep:
    """A teardown step E0.10-T03-S02 builds: its `run` stops the command."""

    name: str
    summary: str
    story: str = "E0.10-T03-S02"

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say that the step is not built yet."""
        return [f"Not built yet ({self.story})."]

    def run(self, context: Context) -> None:  # noqa: ARG002 - The interface has it.
        """Stop the command: the step is not built yet.

        Raises:
            NotBuilt: Always.
        """
        message = f"The teardown step {self.name} is not built yet ({self.story})."
        raise NotBuilt(message)

    def state(self, context: Context) -> StageReport:  # noqa: ARG002 - The interface has it.
        """Say that the step is not built yet."""
        return StageReport(self.name, StageState.NOT_BUILT, f"{self.story} builds it.")


@dataclass
class CheckStage:
    """`check`: the tools, then every other stage's check (D167). It changes nothing.

    Attributes:
        others: The stages whose checks it runs, in order.
        tools: The commands it looks for.
    """

    others: Sequence[Stage] = field(default_factory=list)
    tools: Sequence[str] = TOOLS
    name: str = CHECK_STAGE_NAME
    summary: str = "Check the tools, the sign-ins and the accounts, changing nothing."
    description: str = (
        "Check that the tools are installed: aws, gh and node, whose npx runs the pinned CDK and"
        " Clerk CLIs.\n"
        "Then run every other stage's own checks: the sign-ins, the Cloudflare token, the AWS"
        " account and what it holds.\n"
        "It changes nothing, and every other stage runs it first."
    )

    def check(self, context: Context) -> None:
        """Look for each tool, then run every other stage's check.

        Raises:
            CheckRefused: A tool is missing; the message names every one.
        """
        runner = context.providers.runner
        missing = [tool for tool in self.tools if runner.which(tool) is None]
        if missing:
            message = (
                f"These tools are not installed, or not on the PATH: {', '.join(missing)}."
                " Install them, then run the command again."
            )
            raise CheckRefused(message)
        for stage in self.others:
            stage.check(context)

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what the check looks at."""
        names = ", ".join(stage.name for stage in self.others) or "no other stage"
        return [
            f"Look for the tools: {', '.join(self.tools)}.",
            f"Run the checks of: {names}.",
        ]

    def run(self, context: Context) -> None:
        """Run the check; it changes nothing."""
        self.check(context)

    def state(self, context: Context) -> StageReport:
        """Say whether the check passes now."""
        try:
            self.check(context)
        except CommandError as error:
            return StageReport(self.name, StageState.NOT_DONE, str(error))
        return StageReport(self.name, StageState.DONE)


# Each stage but `check`, in `STAGE_NAMES`' order: its summary and the story that builds it.
_STAGE_PLACEHOLDERS = (
    (
        "cloudflare",
        "Find the zone, mint the tokens and put the deploy's two into the fork's secrets.",
        "E0.10-T02-S02",
    ),
    (
        "aws",
        "Make the policies, the bootstrap, the deploy role and the API's certificate.",
        "E0.10-T02-S01",
    ),
    (
        "github",
        "Check the fork, switch Actions on, and set the deploy's AWS secrets.",
        "E0.10-T02-S03",
    ),
    (
        "clerk",
        "Make the Clerk application and its production instance, and configure it.",
        "E0.10-T02-S04",
    ),
    ("ses", "Make the admin's address an SES identity, for the owner to verify.", "E0.10-T03-S01"),
    (
        "deploy",
        "Set the instance's variable, run the deploy, and invite the first admin.",
        "E0.10-T03-S01",
    ),
)
# Each teardown step, with its summary: `check` first (D223, 4), then v0.9's section 9 order
# (docs/epics/v0.10.md). The teardown's `check` is a step, not `setup`'s `check` stage.
_TEARDOWN_PLACEHOLDERS = (
    ("check", "Check the AWS account and the Cloudflare token; change nothing."),
    ("actions", "Switch Actions off on the fork."),
    ("app-stack", "Delete the application stack."),
    ("data-table", "Delete the data table, only when empty or with --delete-data."),
    ("certificate-and-address", "Delete the API's certificate and the verified address."),
    ("deploy-role-stack", "Delete the deploy-role stack."),
    ("bootstrap", "Delete the CDK bootstrap, its bucket emptied."),
    ("policies", "Delete the scoped policies."),
    ("dns-and-worker", "Delete the DNS records the command wrote, and the Worker."),
    ("tokens", "Delete the Cloudflare tokens the command minted."),
    ("clerk-application", "Delete the Clerk application."),
)
STAGE_MODULE_PREFIX = "stage_"
STAGE_ATTRIBUTE = "STAGE"
TEARDOWN_MODULE_PREFIX = "teardown_"
TEARDOWN_ATTRIBUTE = "STEP"


def load_stage(name: str, summary: str, story: str) -> Stage:
    """Return `stage_<name>`'s `STAGE`, or the placeholder when that module is not there yet.

    Raises:
        CommandError: The module is there and does not expose `STAGE` named `name`.
    """
    module = optional_module(module_name(STAGE_MODULE_PREFIX, name))
    if module is None:
        return NotBuiltStage(name, summary, story)
    stage = cast("Stage", attribute(module, STAGE_ATTRIBUTE))
    if getattr(stage, "name", None) != name:
        message = f"The module {module.__name__}'s STAGE is not named {name}."
        raise CommandError(message)
    return stage


def load_teardown_step(name: str, summary: str) -> TeardownStep:
    """Return `teardown_<name>`'s `STEP` (hyphens as `_`), or the placeholder until it is there.

    Raises:
        CommandError: The module is there and does not expose `STEP` named `name`.
    """
    module = optional_module(module_name(TEARDOWN_MODULE_PREFIX, name))
    if module is None:
        return NotBuiltTeardownStep(name, summary)
    step = cast("TeardownStep", attribute(module, TEARDOWN_ATTRIBUTE))
    if getattr(step, "name", None) != name:
        message = f"The module {module.__name__}'s STEP is not named {name}."
        raise CommandError(message)
    return step


def default_stages() -> list[Stage]:
    """Return `check` and the six other stages, in `STAGE_NAMES`' order, each found by name."""
    others = [load_stage(name, summary, story) for name, summary, story in _STAGE_PLACEHOLDERS]
    return [CheckStage(others), *others]


def default_teardown_steps() -> list[TeardownStep]:
    """Return the teardown's eleven steps, `check` and then v0.9's section 9 order, by name."""
    return [load_teardown_step(name, summary) for name, summary in _TEARDOWN_PLACEHOLDERS]


def _check_stage(stages: Sequence[Stage]) -> tuple[Stage, list[Stage]]:
    checks = [stage for stage in stages if stage.name == CHECK_STAGE_NAME]
    if len(checks) != 1:
        message = f"The stages hold {len(checks)} named {CHECK_STAGE_NAME}, not exactly one."
        raise CommandError(message)
    return checks[0], [stage for stage in stages if stage.name != CHECK_STAGE_NAME]


def _record_values(context: Context) -> None:
    # The resolved values are saved by every setup and teardown (D167), once the locked values'
    # check has passed, so that a refused run leaves the file as it was.
    context.saved.values = context.values.to_json()
    context.save()


def run_setup(context: Context, stages: Sequence[Stage], only: str | None) -> None:
    """Run `setup`: `check`, then every stage in order, or `check` and the one stage named.

    Args:
        context: The run's context.
        stages: `check` and the other stages, in order.
        only: `None` for every stage, `check` for the check alone, or one stage's name.

    Raises:
        UsageError: `only` names no stage.
        CheckRefused: A locked value changed (D175), or a check refused.
        CommandError: The first error of a stage, which stops the run.
    """
    check, others = _check_stage(stages)
    if only is not None and only not in {stage.name for stage in stages}:
        message = (
            f"There is no stage {only!r}. The stages are: {', '.join(s.name for s in stages)}."
        )
        raise UsageError(message)
    check_locked(context.values, context.saved)
    if only is None:
        chosen = others
    elif only == CHECK_STAGE_NAME:
        chosen = []
    else:
        chosen = [stage for stage in others if stage.name == only]
    if context.dry_run:
        for stage in [check, *chosen]:
            context.out.line(f"Plan for {stage.name}:")
            for line in stage.plan(context):
                context.out.line(f"  {line}")
        context.out.line("Dry run: nothing was changed or saved.")
        return
    _record_values(context)
    check.run(context)
    context.out.stage(StageReport(check.name, StageState.DONE))
    try:
        for stage in chosen:
            stage.run(context)
            context.record(stage.name)[FINISHED] = True
            context.save()
            context.out.stage(StageReport(stage.name, StageState.DONE))
    finally:
        # A stage that stopped the run MAY have stored ids first; they are kept for the next.
        context.save()


def _saved_record_report(context: Context, stage: Stage) -> StageReport:
    # Under `--dry-run`, a stage's state is not read (D176): its saved record is named by its
    # keys, and none of its values is printed.
    record = context.saved.stages.get(stage.name)
    if not record:
        detail = "Dry run: its state was not read, and the saved file holds no record of it."
    else:
        detail = (
            "Dry run: its state was not read. Its saved record holds the keys:"
            f" {', '.join(sorted(record))}."
        )
    return StageReport(stage.name, StageState.UNKNOWN, detail)


def run_status(context: Context, stages: Sequence[Stage]) -> list[StageReport]:
    """Run `status`: `check`'s state, then every stage's, changing nothing (D167).

    A stage whose `state` raises is reported `UNKNOWN`, with the error's message, and the
    others are still read. **Under `--dry-run` no stage's `state` is called and no provider is
    reached** (D176): each stage is reported `UNKNOWN`, with what its saved record holds, by its
    keys only, and the run ends with the dry run's line.

    Raises:
        CheckRefused: A locked value differs from the saved file's (D175).
    """
    check_locked(context.values, context.saved)
    reports: list[StageReport] = []
    if context.dry_run:
        recorded = "records an" if context.saved.account_id is not None else "records no"
        context.out.line(f"Dry run: the saved file {recorded} AWS account; no provider is read.")
        for stage in stages:
            report = _saved_record_report(context, stage)
            reports.append(report)
            context.out.stage(report)
        context.out.line("Dry run: nothing was changed or saved.")
        return reports
    for stage in stages:
        try:
            report = stage.state(context)
        except CommandError as error:
            report = StageReport(stage.name, StageState.UNKNOWN, str(error))
        except Exception as error:  # noqa: BLE001 - One stage's failure MUST NOT hide the rest.
            detail = f"Unexpected failure: {type(error).__name__}: {error}"
            report = StageReport(stage.name, StageState.UNKNOWN, detail)
        reports.append(report)
        context.out.stage(report)
    return reports


def kept_account_line(context: Context) -> str:
    """Return the teardown's last line: the saved file keeps the account's id (D190, 2)."""
    return (
        f"The saved file {context.saved_path} keeps the AWS account's id, so the teardown can run"
        f" again; {context.values.domain} can be set up again only in that account. To set it up"
        " in another account, move that file aside first."
    )


def run_teardown(context: Context, steps: Sequence[TeardownStep], *, delete_data: bool) -> str:
    """Run `teardown`: each step in order, each idempotent (docs/epics/v0.10.md, "`teardown`").

    The account guard and each step are E0.10-T03-S02's; this frame runs the steps it is given.
    **Each step removes a stage's record once that stage is undone** (D176, `undo.forget_stage`),
    so that the locked values (D175) are free again once the instance is gone. **A refusal a step
    defers** (`Context.deferred`, D190) reports that step not done, with the refusal's words, and
    is raised once every step has run and the saved file is saved.

    Args:
        context: The run's context.
        steps: The steps, in order.
        delete_data: Whether the data table MAY be deleted while it holds items.

    Returns:
        The run's last line, `kept_account_line`'s (D190, 2); empty for a dry run.

    Raises:
        CheckRefused: A locked value changed (D175).
        CommandError: The first error of a step, which stops the run; else the first refusal a
            step deferred, once every step has run.
    """
    context.delete_data = delete_data
    check_locked(context.values, context.saved)
    if context.dry_run:
        for step in steps:
            context.out.line(f"Plan for {step.name}:")
            for line in step.plan(context):
                context.out.line(f"  {line}")
        context.out.line("Dry run: nothing was changed or saved.")
        return ""
    _record_values(context)
    try:
        for step in steps:
            deferred = len(context.deferred)
            step.run(context)
            if len(context.deferred) > deferred:
                # It left something on purpose: not done, with the refusal it deferred (D190).
                left = str(context.deferred[-1])
                context.out.stage(StageReport(step.name, StageState.NOT_DONE, left))
            else:
                context.out.stage(StageReport(step.name, StageState.DONE))
    finally:
        context.save()
    if context.deferred:
        # A step that left something on purpose, such as the data table without --delete-data,
        # ends the run with its refusal once every later step has run (D190).
        raise context.deferred[0]
    return kept_account_line(context)
