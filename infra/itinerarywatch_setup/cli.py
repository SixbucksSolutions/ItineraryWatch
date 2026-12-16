"""The command line: `itinerarywatch setup|status|teardown|values`, with help at every level (D167).

RFC 2119 keywords; the capitals are load-bearing. The shape is AWS's CLI's, as Terry chose it
(D167):

```text
itinerarywatch [--output {text,json}] [--dry-run] <command>
itinerarywatch setup [<stage>] [value flags] [--values FILE]
itinerarywatch status [value flags] [--values FILE]
itinerarywatch teardown [value flags] [--values FILE] [--delete-data]
itinerarywatch values [value flags] [--values FILE] [--skeleton]
```

- **No flag MAY take a credential** (D168): there is no `--token`.
- **`--output` and `--dry-run` are taken before or after the subcommand.**
- **`setup` and `teardown` save the resolved values; `status` and `values` save nothing.**
- **The exit code is the error's** (`exit_codes`), and `--output json` prints one JSON object,
  whatever happens.
- **It runs on the owner's computer only**, with the owner's own sign-ins (D116, D167); no agent
  MAY run it against anything real.
"""

import argparse
import getpass
import json
import os
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING, NoReturn, TextIO, override

from boto3.session import Session

from itinerarywatch_setup import suggest
from itinerarywatch_setup.errors import CommandError, UsageError
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.output import CommandOutcome, Reporter
from itinerarywatch_setup.providers import (
    Aws,
    Cdk,
    Clerk,
    CommandRunner,
    Gh,
    Providers,
    SubprocessRunner,
    cloudflare_factory,
    http_client,
)
from itinerarywatch_setup.saved import SavedState, saved_domains, saved_path
from itinerarywatch_setup.stages import (
    Context,
    Stage,
    TeardownStep,
    default_stages,
    default_teardown_steps,
    run_setup,
    run_status,
    run_teardown,
)
from itinerarywatch_setup.values import (
    REQUIRED_MARK,
    VALUE_KEYS,
    flag_name,
    read_values_file,
    resolve_values,
    skeleton,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable, Mapping, Sequence

    import httpx

    from itinerarywatch_setup.dns import DnsWriterFactory

PROGRAM = suggest.PROGRAM


def _help_of(*words: str) -> str:
    # The command that prints a command's help, whole, for a message to suggest.
    return suggest.command(*words, flags=(suggest.HELP_FLAG,))


_SKELETON_COMMAND = suggest.command("values", flags=("--skeleton",))
_OUTPUT_CHOICES = ("text", "json")

# Each value's flag's help, by its snake-case key (docs/epics/v0.10.md, "The owner's values").
_VALUE_HELP = {
    "domain": "The instance's domain, where the web app is served. Required.",
    "admin_email": "The first admin's address; it is lower-cased. Required.",
    "aws_region": "The AWS Region the instance runs in. Required; it has no default.",
    "api_subdomain": "The API's subdomain of the domain. Default: api.",
    "sender_name": "The local part of the address summaries come from. Default: summaries.",
    "check_time": "The daily check's time, HH:MM in UTC, 11:45 at the latest. Default: 09:00.",
    "bootstrap_qualifier": "The CDK bootstrap's qualifier. Default: iwatch.",
    "web_worker_name": "The web app's Cloudflare Worker's name. Default: itinerarywatch-web.",
    "aws_profile": "The AWS profile the command uses. Default: AWS_PROFILE, else boto3's own.",
}


@dataclass
class World:
    """Everything outside the process the command touches; the tests give their own.

    Attributes:
        home: The owner's home, under which the saved files are.
        environ: The process's environment.
        stdout: Standard output.
        stderr: Standard error.
        runner: What runs `gh`, `clerk`, `npx` and looks for the tools.
        stages: The stages, or `None` for `default_stages()`.
        teardown_steps: The teardown's steps, or `None` for `default_teardown_steps()`.
        aws_session_factory: What makes boto3's session, or `None` for boto3's own.
        cloudflare_transport: Cloudflare's HTTP transport, or `None` for the network.
        prompt_secret: What asks for the Cloudflare token when the environment has none.
        http_transport: The plain HTTP client's transport (`Providers.http`), or `None` for the
            network.
        sleep: How a stage waits, in seconds.
        monotonic: The clock a stage measures its waits by, in seconds.
        dns_writer_factory: What makes the DNS writer, or `None` for `dns_writer`'s (`lookup.py`).
    """

    home: Path
    # Not in the repr: it MAY hold the Cloudflare token (D168).
    environ: Mapping[str, str] = field(repr=False)
    stdout: TextIO
    stderr: TextIO
    runner: CommandRunner
    stages: Sequence[Stage] | None = None
    teardown_steps: Sequence[TeardownStep] | None = None
    aws_session_factory: Callable[..., Session] | None = None
    cloudflare_transport: httpx.BaseTransport | None = None
    prompt_secret: Callable[[str], str] = getpass.getpass
    http_transport: httpx.BaseTransport | None = None
    sleep: Callable[[float], None] = time.sleep
    monotonic: Callable[[], float] = time.monotonic
    dns_writer_factory: DnsWriterFactory | None = None

    @classmethod
    def real(cls) -> World:
        """Return the owner's own world: their home, environment, terminal and commands."""
        return cls(
            home=Path.home(),
            environ=os.environ,
            stdout=sys.stdout,
            stderr=sys.stderr,
            runner=SubprocessRunner(),
        )


class _HelpShown(Exception):  # noqa: N818 - It is a signal, not an error.
    """argparse printed a help and would exit; the run ends with `DONE`."""


class _Formatter(argparse.RawTextHelpFormatter):
    """argparse's help, with every line a person reads starting with a capital.

    The help is not wrapped, since a wrapped line would start mid-sentence: each description is
    written one sentence a line, and each flag's help is one line. `Usage:` has its capital, and
    a list of subcommands shows each one with no line of their names before them.
    """

    @override
    def add_usage(
        self,
        usage: str | None,
        actions: Iterable[argparse.Action],
        groups: Iterable[argparse._MutuallyExclusiveGroup],
        prefix: str | None = None,
    ) -> None:
        super().add_usage(usage, actions, groups, "Usage: " if prefix is None else prefix)

    @override
    def _format_action(self, action: argparse.Action) -> str:
        if isinstance(action, argparse._SubParsersAction):  # noqa: SLF001 - argparse's own class.
            subactions = action._get_subactions()  # noqa: SLF001 - argparse's own list of them.
            return "".join(self._format_action(subaction) for subaction in subactions)
        return super()._format_action(action)


class _Parser(argparse.ArgumentParser):
    """A parser that raises `UsageError` and writes its help to the run's reporter."""

    reporter: Reporter

    @override
    def error(self, message: str) -> NoReturn:
        text = message[:1].upper() + message[1:]
        words = self.prog.split()[1:]
        usage = f"{text}. Run `{_help_of(*words)}` for help."
        raise UsageError(usage)

    @override
    def exit(self, status: int = 0, message: str | None = None) -> NoReturn:
        if message:
            self.reporter.text(message)
        raise _HelpShown

    @override
    def _print_message(
        self,
        message: str,
        file: object = None,
    ) -> None:
        if message:
            self.reporter.text(message)


def _parser_class(reporter: Reporter) -> type[_Parser]:
    class _ReporterParser(_Parser):
        pass

    _ReporterParser.reporter = reporter
    return _ReporterParser


def _lines(*sentences: str) -> str:
    # A description, one sentence a line, since the help is not wrapped.
    return "\n".join(sentences)


def _add_common(parser: _Parser, *, top: bool = False) -> None:
    options = parser.add_argument_group("Options")
    options.add_argument(
        "-h", "--help", action="help", default=argparse.SUPPRESS, help="Show this help and exit."
    )
    # On the top parser the defaults are real; under a subcommand they are suppressed, so that
    # a flag given before the subcommand is not undone by one not given after it.
    options.add_argument(
        "--output",
        choices=_OUTPUT_CHOICES,
        default="text" if top else argparse.SUPPRESS,
        help="Print text for a person, or one JSON object for an agent. Default: text.",
    )
    options.add_argument(
        "--dry-run",
        action="store_true",
        default=False if top else argparse.SUPPRESS,
        help="Print what would be done, and change and save nothing.",
    )


def _path(text: str) -> Path:
    # A path the owner typed, `~` included.
    return Path(text).expanduser()


def _add_values(parser: _Parser, *, skeleton_flag: bool = False) -> None:
    group = parser.add_argument_group(
        "Values",
        _lines(
            "Each value MAY also be given in the --values file, by its key in snake case.",
            "A flag overrides the file, the file the saved file, and the saved file the default.",
        ),
    )
    for key in VALUE_KEYS:
        group.add_argument(
            flag_name(key),
            dest=key,
            metavar=key.upper(),
            default=argparse.SUPPRESS,
            help=_VALUE_HELP[key],
        )
    group.add_argument(
        "--values",
        dest="values_file",
        metavar="FILE",
        type=_path,
        default=argparse.SUPPRESS,
        help=f"A JSON file of values, as `{_SKELETON_COMMAND}` prints one.",
    )
    if skeleton_flag:
        group.add_argument(
            "--skeleton",
            action="store_true",
            default=argparse.SUPPRESS,
            help="Print a values file to fill in, with every key and the defaults, and stop.",
        )


_VALUE_FLAGS = "[value flags] [--values FILE]"
_COMMON_FLAGS = "[--output {text,json}] [--dry-run]"


def build_parser(
    reporter: Reporter, stages: Sequence[Stage], steps: Sequence[TeardownStep]
) -> argparse.ArgumentParser:
    """Build the command line's parser, whose help and errors go to `reporter`."""
    parser_class = _parser_class(reporter)
    top = parser_class(
        prog=PROGRAM,
        usage=f"{PROGRAM} [--output {{text,json}}] [--dry-run] <command> ...",
        description=_lines(
            "Set up, check and tear down an ItineraryWatch instance, from a few values.",
            "It runs on your own computer, with your own sign-ins, from infra/ of your fork's"
            " clone.",
            f"Run `{_help_of('<command>')}` for a command's own help.",
        ),
        formatter_class=_Formatter,
        add_help=False,
        allow_abbrev=False,
        color=False,
    )
    _add_common(top, top=True)
    commands = top.add_subparsers(
        title="Commands", dest="command", metavar="<command>", parser_class=parser_class
    )

    def subcommand(name: str, usage: str, summary: str, description: str) -> _Parser:
        parser = commands.add_parser(
            name,
            usage=f"{PROGRAM} {name} {usage}",
            help=summary,
            description=description,
            formatter_class=_Formatter,
            add_help=False,
            allow_abbrev=False,
            color=False,
        )
        _add_common(parser)
        return parser

    setup = subcommand(
        "setup",
        f"[<stage>] {_COMMON_FLAGS} {_VALUE_FLAGS}",
        "Set the instance up: every stage in order, or one stage.",
        _lines(
            "Run check, then every stage in order, or check and the one stage named.",
            "Each stage is idempotent: run again, it changes nothing that is right, and finishes"
            " what a stopped run left.",
            f"Run `{_help_of('setup', '<stage>')}` for a stage's own help.",
        ),
    )
    _add_values(setup)
    stage_parsers = setup.add_subparsers(
        title="Stages", dest="stage", metavar="<stage>", parser_class=parser_class
    )
    for stage in stages:
        stage_parser = stage_parsers.add_parser(
            stage.name,
            usage=f"{PROGRAM} setup {stage.name} {_COMMON_FLAGS} {_VALUE_FLAGS}",
            help=stage.summary,
            description=stage.description,
            formatter_class=_Formatter,
            add_help=False,
            allow_abbrev=False,
            color=False,
        )
        _add_common(stage_parser)
        _add_values(stage_parser)

    status = subcommand(
        "status",
        f"{_COMMON_FLAGS} {_VALUE_FLAGS}",
        "Say which stages are done, changing nothing.",
        _lines(
            "Run check, then read every stage's state.",
            "It changes and saves nothing.",
            "With --dry-run, it reads no provider and no stage's state: it says what each stage's"
            " saved record holds, by its keys only.",
        ),
    )
    _add_values(status)

    teardown = subcommand(
        "teardown",
        f"{_COMMON_FLAGS} {_VALUE_FLAGS} [--delete-data]",
        "Remove what setup made, but the fork and the AWS account.",
        _lines(
            "Undo setup, one step at a time, in this order, each idempotent:",
            *(f"  {step.summary} ({step.name})" for step in steps),
        ),
    )
    _add_values(teardown)
    teardown.add_argument_group("Teardown").add_argument(
        "--delete-data",
        action="store_true",
        default=argparse.SUPPRESS,
        help="Delete the data table even when it holds items. Its history is lost.",
    )

    values = subcommand(
        "values",
        f"{_COMMON_FLAGS} {_VALUE_FLAGS} [--skeleton]",
        "Print the resolved values as JSON, or a skeleton to fill in.",
        _lines(
            "Print the values every source gives, resolved and checked, as JSON.",
            "It changes and saves nothing.",
        ),
    )
    _add_values(values, skeleton_flag=True)
    return top


def _json_requested(argv: Sequence[str]) -> bool:
    # Read before parsing, so that a usage error still answers in JSON. The last one wins, as
    # argparse has it.
    wanted = False
    for index, argument in enumerate(argv):
        if argument == "--output" and index + 1 < len(argv):
            wanted = argv[index + 1] == "json"
        elif argument.startswith("--output="):
            wanted = argument.removeprefix("--output=") == "json"
    return wanted


def _flags(args: argparse.Namespace) -> dict[str, str | None]:
    return {key: getattr(args, key, None) for key in VALUE_KEYS}


def _domain_given(flags: Mapping[str, str | None], file_values: Mapping[str, object] | None) -> str:
    # The domain names the saved file, so it MUST come from a flag or the values file (D175). The
    # skeleton's mark is no value.
    given: object = flags.get("domain")
    if given is None and file_values is not None:
        given = file_values.get("domain")
    if given is None or given == REQUIRED_MARK:
        return ""
    if not isinstance(given, str):
        message = (
            f"The value --domain (domain in the values file) is not valid: {given!r} is not a"
            " string."
        )
        raise UsageError(message)
    return given


def _no_domain(home: Path) -> UsageError:
    domains = saved_domains(home)
    found = (
        f"The saved files under {home / '.itinerarywatch'} are for: {', '.join(domains)}."
        if domains
        else f"There is no saved file under {home / '.itinerarywatch'}."
    )
    return UsageError(
        "The value --domain (domain in the values file) is required, from a flag or the values"
        f" file; it names the saved file, which cannot give it. {found}"
    )


def _context(
    world: World, args: argparse.Namespace, reporter: Reporter, *, dry_run: bool
) -> Context:
    flags = _flags(args)
    values_file: Path | None = getattr(args, "values_file", None)
    file_values = read_values_file(values_file) if values_file is not None else None
    domain = _domain_given(flags, file_values)
    if not domain:
        raise _no_domain(world.home)
    path = saved_path(domain, world.home)
    saved = SavedState.load(path)
    values = resolve_values(
        flags, file_values, saved.values if saved is not None else None, world.environ
    )
    if saved is None:
        # No saved file: it holds no value, which `setup` and `teardown` record before any stage
        # runs. A run that saves nothing, `status`, then suggests commands that carry the values
        # it was given (`values.unsaved_values`).
        saved = SavedState(values={})
    providers = Providers(
        aws=Aws(values.aws_profile, values.aws_region, world.aws_session_factory or Session),
        gh=Gh(world.runner),
        clerk=Clerk(world.runner),
        cdk=Cdk(world.runner),
        cloudflare=cloudflare_factory(
            world.environ, world.prompt_secret, world.cloudflare_transport
        ),
        http=http_client(world.http_transport),
    )
    return Context(
        values=values,
        saved=saved,
        saved_path=path,
        providers=providers,
        dry_run=dry_run,
        out=reporter,
        sleep=world.sleep,
        monotonic=world.monotonic,
        dns_writer_factory=world.dns_writer_factory,
    )


@dataclass(frozen=True)
class _Parts:
    """The stages and the teardown's steps of a run, found once."""

    stages: list[Stage]
    steps: list[TeardownStep]


def _run(
    world: World, args: argparse.Namespace, reporter: Reporter, parts: _Parts, *, dry_run: bool
) -> CommandOutcome:
    command: str = args.command
    stages, steps = parts.stages, parts.steps
    if command == "values" and getattr(args, "skeleton", False):
        document = skeleton()
        if not reporter.json_mode:
            reporter.text(json.dumps(document, indent=2))
        return CommandOutcome(command, ExitCode.DONE, dry_run=dry_run, values=document)
    context = _context(world, args, reporter, dry_run=dry_run)
    if command == "values":
        resolved: dict[str, object] = dict(context.values.to_json())
        if not reporter.json_mode:
            reporter.text(json.dumps(resolved, indent=2))
        return CommandOutcome(command, ExitCode.DONE, dry_run=dry_run, values=resolved)
    if command == "status":
        run_status(context, stages)
        return CommandOutcome(command, ExitCode.DONE, dry_run=dry_run)
    if command == "teardown":
        last = run_teardown(context, steps, delete_data=bool(getattr(args, "delete_data", False)))
        message = "" if dry_run else f"Teardown is done. {last}"
        return CommandOutcome(command, ExitCode.DONE, message, dry_run=dry_run)
    only: str | None = getattr(args, "stage", None)
    run_setup(context, stages, only)
    message = "" if dry_run else f"Setup{f' of {only}' if only else ''} is done."
    return CommandOutcome(command, ExitCode.DONE, message, stage=only, dry_run=dry_run)


def main(argv: Sequence[str] | None = None, *, world: World | None = None) -> int:
    """Run the command and return its exit code (`exit_codes.ExitCode`).

    Args:
        argv: The arguments after the program's name; `None` for the process's own.
        world: Everything outside the process; `None` for the owner's own.

    Returns:
        The exit code: 0 when done, else the error's.
    """
    world = world if world is not None else World.real()
    arguments = list(sys.argv[1:] if argv is None else argv)
    reporter = Reporter(
        world.stdout, json_mode=_json_requested(arguments), error_stream=world.stderr
    )
    command: str | None = None
    stage: str | None = None
    dry_run = False
    try:
        parts = _Parts(
            stages=list(world.stages) if world.stages is not None else default_stages(),
            steps=(
                list(world.teardown_steps)
                if world.teardown_steps is not None
                else default_teardown_steps()
            ),
        )
        parser = build_parser(reporter, parts.stages, parts.steps)
        try:
            args = parser.parse_args(arguments)
        except _HelpShown:
            outcome = CommandOutcome(None, ExitCode.DONE)
        else:
            command = args.command
            stage = getattr(args, "stage", None)
            dry_run = bool(args.dry_run)
            if command is None:
                parser.print_help()
                outcome = CommandOutcome(
                    None,
                    ExitCode.USAGE,
                    f"No command was given. Run `{_help_of()}`.",
                )
            else:
                outcome = _run(world, args, reporter, parts, dry_run=dry_run)
    except CommandError as error:
        outcome = CommandOutcome(
            command,
            error.code,
            str(error),
            stage=stage,
            step=getattr(error, "step", None),
            dry_run=dry_run,
        )
    except Exception as error:  # noqa: BLE001 - Any other failure still ends in one outcome.
        message = f"Unexpected failure: {type(error).__name__}: {error}"
        outcome = CommandOutcome(command, ExitCode.FAILED, message, stage=stage, dry_run=dry_run)
    reporter.finish(outcome)
    return int(outcome.exit_code)
