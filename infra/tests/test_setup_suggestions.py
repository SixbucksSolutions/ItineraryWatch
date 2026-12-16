"""Every command the program suggests is complete, and can be pasted as printed (E0.11-T01-S03).

RFC 2119 keywords; the capitals are load-bearing. The epic's "Every command the program suggests
is complete" (v0.11, D220): `uv run itinerarywatch`, the subcommand, `--domain` with the
instance's domain, and any flag it needs. The rules checked:

- **The finder finds a bad one**: `tests/suggestion_finder.py` is tried on strings planted bad,
  one plain, one split over two literals, one in an f-string and one with `uv run` and no
  `--domain`, and on strings taken from the code as it stood before this story, and it finds
  every one; it passes the good ones. A finder that returns nothing proves nothing until it has
  found something.
- **No string of the package's source suggests an incomplete command**, whether or not any test
  run prints it.
- **A command the helper builds parses**: the real parser takes it, and the values it resolves
  are the ones it was built for, a locked-value refusal's two commands included, run as printed.
- **A teardown says that API Gateway's service-linked role stays**, once, in its plan and in its
  run, and never deletes it (D160).
"""

import ast
import io
import json
import shlex
from pathlib import Path

import pytest

from itinerarywatch_setup import suggest
from itinerarywatch_setup.cli import World, build_parser, main
from itinerarywatch_setup.errors import CheckRefused, UsageError
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stages import default_stages, default_teardown_steps
from itinerarywatch_setup.teardown_data_table import kept_message
from itinerarywatch_setup.teardown_policies import ROLE_STAYS
from itinerarywatch_setup.teardown_policies import STEP as POLICIES
from itinerarywatch_setup.undo import again_command
from itinerarywatch_setup.values import (
    LOCKED_KEYS,
    VALUE_KEYS,
    OwnerValues,
    check_locked,
    read_values_file,
    resolve_values,
    setup_command,
)
from tests.setup_rig import DOMAIN, REQUIRED_FLAGS, hide_other_stages, owner_values
from tests.suggestion_finder import (
    GRAMMAR_EXEMPT,
    SUBCOMMANDS,
    find_in_package,
    find_in_source,
    find_in_text,
    strings,
)
from tests.teardown_world import Instance, whole_instance

PACKAGE = Path(__file__).resolve().parents[1] / "itinerarywatch_setup"
# What the owner types before the arguments, which `main` does not take.
PREFIX = suggest.RUN.split()

# ---- The finder, tried on planted strings -----------------------------------------------------

# Bad: each lacks something. The last five are the code's own, as it stood before this story
# (`infra/itinerarywatch_setup/` at 8bae0d9 and 9599d3d).
BAD_PLANTED = [
    ("Run `itinerarywatch setup aws` again.", "a plain one"),
    ("Run `uv run itinerarywatch setup aws` again.", "with `uv run` and no `--domain`"),
    ("Run `uv run itinerarywatch teardown --delete-data` to delete it.", "no `--domain`"),
    ("Run `setup github` again.", "no program at all"),
    ("Run `itinerarywatch --help`.", "no `uv run`"),
    ("Run `uv run itinerarywatch status`.", "no `--domain`"),
    ("Run `uv run itinerarywatch values`.", "values asks for a domain too"),
    ("Run `uv run itinerarywatch --domain example.com`.", "no subcommand"),
    ("Run `uv run itinerarywatch setup --domain <domain>`.", "a placeholder for the domain"),
    ("Changing it means `teardown` with the old value.", "a bare name, not after Run"),
    ("Delete it, then run setup github again.", "no backticks"),
    ("Fix the fork, then run this stage again.", "this stage, and no command"),
    ("Its values changed; run the stage again to deploy them.", "the stage, and no command"),
    ("Run `itinerarywatch values --skeleton` for a file.", "`uv run` missing from a skeleton"),
    (
        (
            "The aws stage has not recorded the AWS account yet. Run `itinerarywatch setup"
            " aws` first, then run this stage again."
        ),
        "before: stage_aws.py",
    ),
    (
        "Wait for it to finish, then run `itinerarywatch setup aws` again.",
        "before: stage_aws.py",
    ),
    (
        (
            "Changing domain means `itinerarywatch teardown` with the value it was set up with,"
            " then `itinerarywatch setup` with the new one."
        ),
        "before: values.py",
    ),
    (
        "Run `itinerarywatch teardown --delete-data` to delete it and the history with it.",
        "before: teardown_data_table.py",
    ),
    (
        "The deploy ran for other values than the one derived now; run the stage again.",
        "before: stage_deploy.py",
    ),
]
GOOD_PLANTED = [
    "Run `uv run itinerarywatch setup aws --domain example.com` again.",
    "Run `uv run itinerarywatch setup --domain example.com --aws-region eu-west-1` again.",
    "Run `uv run itinerarywatch teardown --domain example.com --delete-data` to delete it.",
    "Run `uv run itinerarywatch values --skeleton` for a file.",
    "Run `uv run itinerarywatch --help` for help.",
    "Run `uv run itinerarywatch <command> --help` for a command's own help.",
    "Run `uv run itinerarywatch setup <stage> --help` for a stage's own help.",
    "Run `uv run itinerarywatch setup aws --domain {domain}` again.",
    # Names that hold the program's own, and a field called `status`, are no commands.
    "The stack itinerarywatch-app, itinerarywatch_infra.config and itinerarywatch example.com.",
    "Its answer for the deploy's run lacks `status`.",
    "The comment is `itinerarywatch <domain>`.",
]


def _findings(source: str) -> list[str]:
    return [offender.problem for offender in find_in_source(source, "planted.py")]


@pytest.mark.parametrize(("message", "why"), BAD_PLANTED, ids=[why for _, why in BAD_PLANTED])
def test_the_finder_finds_a_planted_bad_message(message: str, why: str) -> None:
    """A message that is a plain literal is found, whichever way it is bad."""
    assert find_in_text(message), why
    assert _findings(f"MESSAGE = {message!r}\n"), why


def test_the_finder_finds_a_command_split_over_two_literals() -> None:
    """A command split over two literals, joined by Python or by a plus, is read whole."""
    split = 'MESSAGE = ("Run `itinerarywatch setup" " aws` again.")\n'
    summed = 'MESSAGE = "Run `itinerarywatch setup" + " aws` again."\n'
    over_lines = 'MESSAGE = (\n    "Run `itinerarywatch"\n    " setup aws` again."\n)\n'
    for source in (split, summed, over_lines):
        assert _findings(source) == ["lacks `uv run` and `--domain` with the domain"], source


def test_the_finder_finds_a_command_in_an_f_string() -> None:
    """An f-string is read whole, its fields written as `{source}`."""
    source = 'MESSAGE = f"The {stage} failed. Run `itinerarywatch setup {stage}` again."\n'
    assert _findings(source) == ["lacks `uv run` and `--domain` with the domain"]
    unprefixed = 'MESSAGE = f"Run `uv run itinerarywatch setup {stage}` again."\n'
    assert _findings(unprefixed) == ["lacks `--domain` with the domain"]


@pytest.mark.parametrize(
    "source",
    [
        'MESSAGE = f"Run `{PROGRAM} setup aws` again."\n',
        'MESSAGE = f"Run `{suggest.RUN} setup` again."\n',
        'MESSAGE = "Run `" + PROGRAM + " setup aws` again."\n',
        'MESSAGE = "Run `" + suggest.RUN + " setup " + stage + "` again."\n',
        'MESSAGE = "Run `itinerarywatch {} aws` again.".format(command)\n',
        'MESSAGE = "Run `itinerarywatch setup %s` again." % stage\n',
        'MESSAGE = suggest.command("setup", "aws")\n',
        'MESSAGE = suggest.command("teardown", flags=(DELETE_DATA_FLAG,))\n',
    ],
)
def test_the_finder_finds_a_command_built_from_a_constant_or_by_the_helper(source: str) -> None:
    """The program's name by its constant, a field for a word, and the helper with no domain."""
    assert _findings(source), source


def test_the_finder_finds_a_command_with_uv_run_and_no_domain() -> None:
    """`uv run` alone is not complete: the domain names the saved file."""
    source = 'MESSAGE = "Run `uv run itinerarywatch teardown` again later."\n'
    assert _findings(source) == ["lacks `--domain` with the domain"]


def test_the_finder_finds_a_command_in_a_call_argument() -> None:
    """A message passed to a call, a raise or a dictionary is a string like any other."""
    source = (
        "def f(context):\n"
        "    raise CheckRefused(f'Run `itinerarywatch setup aws` for {context}.')\n"
        "OPTIONS = {'help': 'See `itinerarywatch values --skeleton`.'}\n"
    )
    assert len(_findings(source)) == 2  # noqa: PLR2004


@pytest.mark.parametrize("message", GOOD_PLANTED)
def test_the_finder_passes_a_complete_message(message: str) -> None:
    """A complete command, the help forms and the names that only hold the program's are passed."""
    assert find_in_text(message) == []
    assert _findings(f"MESSAGE = {message!r}\n") == []


def test_the_finder_leaves_a_docstring_out_and_reads_a_message_in_it_not() -> None:
    """A docstring describes the design and suggests nothing; a message next to it is read."""
    source = (
        '"""Module: `itinerarywatch setup aws` is described here."""\n'
        "def f():\n"
        '    """Run `itinerarywatch teardown` is only described."""\n'
        '    return "Run `itinerarywatch setup aws` again."\n'
    )
    assert [text for _, text in strings(source)] == ["Run `itinerarywatch setup aws` again."]
    assert len(_findings(source)) == 1


def test_the_finder_exempts_only_what_the_list_names() -> None:
    """The grammar's exemption is explicit, by file and by start: `cli.py`'s two `Usage:` lines."""
    grammar = 'USAGE = "itinerarywatch setup [<stage>] [value flags]"\n'
    assert find_in_source(grammar, "cli.py")
    usage = 'USAGE = f"{PROGRAM} {name} {usage}"\n'
    assert find_in_source(usage, "cli.py") == []
    assert find_in_source(usage, "stage_aws.py")
    cli = (PACKAGE / "cli.py").read_text(encoding="utf-8")
    texts = [text for _, text in strings(cli)]
    for exemption in GRAMMAR_EXEMPT:
        assert sum(text.startswith(exemption.starts) for text in texts) == 1, exemption


# ---- The package's source ---------------------------------------------------------------------


def test_no_message_in_the_package_suggests_an_incomplete_command() -> None:
    """Every string of every module, whether or not a test run prints it (the story's item 2)."""
    modules = sorted(PACKAGE.glob("*.py"))
    assert len(modules) > 20  # noqa: PLR2004 - The finder is pointed at the package.
    found = find_in_package(PACKAGE)
    assert found == [], "\n".join(f"{o.file}:{o.line}: {o.command!r} {o.problem}" for o in found)


def test_every_command_the_package_builds_names_a_real_subcommand_and_stage() -> None:
    """A misspelt stage in a call of the helper would be a complete command that does not parse."""
    stages = {stage.name for stage in default_stages()}
    seen = 0
    for path in sorted(PACKAGE.glob("*.py")):
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
            if not isinstance(node, ast.Call):
                continue
            name = ast.unparse(node.func)
            if name in {"setup_command", "values.setup_command"}:
                # `setup_command(values, saved, stage)`: the stage is the third, when it is given.
                stage = node.args[2:3]
                words = [a.value for a in stage if isinstance(a, ast.Constant)]
                assert set(words) <= stages, f"{path.name}:{node.lineno}"
                seen += 1
            elif name in {"command", "suggest.command"}:
                words = [a.value for a in node.args if isinstance(a, ast.Constant)]
                if words:
                    seen += 1
                    assert words[0] in SUBCOMMANDS, f"{path.name}:{node.lineno}"
                    assert set(words[1:]) <= stages, f"{path.name}:{node.lineno}"
    assert seen > 10  # noqa: PLR2004 - It is pointed at the package.


def test_no_stage_builds_a_setup_command_but_through_the_one_helper() -> None:
    """A `setup` built with `suggest.command` outside `values.py` would lack what `status` lacks."""
    own = [
        f"{path.name}:{node.lineno}"
        for path in sorted(PACKAGE.glob("*.py"))
        if path.name not in {"values.py", "suggest.py"}
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8")))
        if isinstance(node, ast.Call) and ast.unparse(node.func) in {"command", "suggest.command"}
        for word in (*node.args[:1], *(k.value for k in node.keywords if k.arg == "subcommand"))
        if isinstance(word, ast.Constant) and word.value == "setup"
    ]
    assert own == []


def test_the_finder_finds_what_the_package_held_before_this_story() -> None:
    """It is pointed at real source it MUST flag: the helper's own module, written out wrongly."""
    wrong = (
        (PACKAGE / "stage_github.py")
        .read_text(encoding="utf-8")
        .replace(
            'setup_command(context.values, context.saved, "github")',
            '"itinerarywatch setup github"',
        )
    )
    assert any(o.command.endswith("setup github") for o in find_in_source(wrong, "stage_github.py"))
    # And the unmodified source holds none.
    assert not find_in_source(
        (PACKAGE / "stage_github.py").read_text(encoding="utf-8"), "stage_github.py"
    )


# ---- The helper's commands ---------------------------------------------------------------------


def _parse(command: str) -> tuple[list[str], object]:
    # A command as printed, through the real parser; `uv run itinerarywatch` is not `main`'s.
    words = shlex.split(command)
    assert words[: len(PREFIX)] == PREFIX
    argv = words[len(PREFIX) :]
    parser = build_parser(
        Reporter(stream=io.StringIO()), default_stages(), default_teardown_steps()
    )
    return argv, parser.parse_args(argv)


def _resolved(args: object, saved_values: dict[str, str | None] | None = None) -> OwnerValues:
    flags = {key: getattr(args, key, None) for key in VALUE_KEYS}
    file_values = None
    values_file = getattr(args, "values_file", None)
    if values_file is not None:
        file_values = read_values_file(values_file)
    return resolve_values(flags, file_values, saved_values, {})


def _saved_values() -> dict[str, str | None]:
    return owner_values().to_json()


@pytest.mark.parametrize(
    ("subcommand", "stage"),
    [("setup", None), ("setup", "aws"), ("setup", "github"), ("setup", "clerk"), ("status", None)],
)
def test_a_built_command_parses_and_resolves_its_domain(subcommand: str, stage: str | None) -> None:
    """The domain given comes back from the parser, with the rest from the saved file."""
    command = suggest.command(subcommand, stage, domain=DOMAIN)
    argv, args = _parse(command)
    assert argv[0] == subcommand
    assert getattr(args, "stage", None) == stage
    assert _resolved(args, _saved_values()).domain == DOMAIN


def test_a_teardown_with_the_delete_data_flag_parses() -> None:
    """The data table's refusal gives a teardown that deletes the table."""
    argv, args = _parse(
        suggest.command("teardown", domain=DOMAIN, flags=(suggest.DELETE_DATA_FLAG,))
    )
    assert argv[0] == "teardown"
    assert args.delete_data is True  # type: ignore[attr-defined]
    assert _resolved(args, _saved_values()).domain == DOMAIN


def test_the_help_and_skeleton_commands_are_complete_without_a_domain() -> None:
    """No domain is known for help or the skeleton, and each parses as printed."""
    assert (
        suggest.command("values", flags=("--skeleton",))
        == "uv run itinerarywatch values --skeleton"
    )
    assert suggest.command(flags=("--help",)) == "uv run itinerarywatch --help"
    assert (
        suggest.command("<command>", flags=("--help",)) == "uv run itinerarywatch <command> --help"
    )
    _, args = _parse(suggest.command("values", flags=("--skeleton",)))
    assert args.skeleton is True  # type: ignore[attr-defined]


def test_a_value_a_shell_would_split_is_quoted_and_comes_back_whole() -> None:
    """Single quotes, which PowerShell and bash both read as they are."""
    odd = "my profile $x"
    command = suggest.command("setup", domain=DOMAIN, values={"aws_profile": odd})
    assert command == f"uv run itinerarywatch setup --domain {DOMAIN} --aws-profile '{odd}'"
    assert shlex.split(command)[-1] == odd
    # PowerShell reads a bare comma as a list and a bare `@` as a splat, where bash reads neither.
    for word in ("one,two", "@name"):
        assert suggest.quoted(word) == f"'{word}'"
    assert "'" not in suggest.command("setup", domain=DOMAIN)


@pytest.mark.parametrize(
    "profile", ["-work", "--domain", "-1", "- a b", "my profile", "o'neil", "a=b", "one,two", "$x"]
)
@pytest.mark.parametrize("saved", [{}, {"aws_profile": "earlier", "sender_name": "digest"}])
def test_a_setup_gives_back_every_value_whatever_the_profile_is_called(
    profile: str, saved: dict[str, str | None]
) -> None:
    """Parsed and resolved, it is what was given: a value that looks like a flag, and a default."""
    given = owner_values(aws_profile=profile, sender_name="summaries")
    command = setup_command(given, SavedState(values=saved), "aws")
    _, args = _parse(f"{command} --admin-email {given.admin_email}")
    assert _resolved(args, saved) == given
    # A default is a flag only where the saved file holds another value.
    assert ("--sender-name summaries" in command) is ("sender_name" in saved)
    assert "--check-time" not in command


def test_the_data_tables_refusal_and_the_waits_carry_the_domain_and_the_flag() -> None:
    """A teardown's words suggest the teardown with `--domain`, and `--delete-data` when given."""
    assert f"`uv run itinerarywatch teardown --domain {DOMAIN} --delete-data`" in kept_message(
        DOMAIN
    )
    instance = whole_instance()
    plain = instance.context(Path("unused"))
    assert again_command(plain) == f"uv run itinerarywatch teardown --domain {DOMAIN}"
    asked = instance.context(Path("unused"), delete_data=True)
    assert again_command(asked) == f"uv run itinerarywatch teardown --domain {DOMAIN} --delete-data"


# ---- The locked-value refusal's two commands --------------------------------------------------


def _saved_with_a_finished_stage() -> SavedState:
    return SavedState(
        values=owner_values().to_json(),
        account_id="000000000000",
        stages={"aws": {"finished": True}},
    )


def _commands_in(message: str) -> list[str]:
    parts = message.split("`")
    return parts[1::2]


@pytest.mark.parametrize("key", LOCKED_KEYS)
def test_the_locked_refusal_gives_a_teardown_with_the_old_value_and_a_setup_with_the_new(
    key: str,
) -> None:
    """Each command parses, and resolves the value it is for, against what a teardown leaves."""
    other = {
        "domain": "example.org",
        "aws_region": "eu-west-2",
        "bootstrap_qualifier": "other",
        "api_subdomain": "gateway",
        "web_worker_name": "another-worker",
    }[key]
    saved = _saved_with_a_finished_stage()
    with pytest.raises(CheckRefused) as stop:
        check_locked(owner_values(**{key: other}), saved)
    teardown, setup = _commands_in(str(stop.value))
    assert not find_in_text(f"`{teardown}` `{setup}`")
    old = saved.values[key]
    # The teardown, with a `--values` file that holds the new value, still resolves the old one:
    # the flag beats the file. The rest is the saved file's.
    teardown_argv, teardown_args = _parse(teardown)
    assert teardown_argv[0] == "teardown"
    torn = _resolved(teardown_args, saved.values)
    assert getattr(torn, key) == old
    assert key == "domain" or torn.domain == DOMAIN
    # What a teardown leaves saved is the values it ran with: the old ones. The setup's flag is
    # the new value over them, and the rest is still the instance's.
    left = torn.to_json()
    setup_argv, setup_args = _parse(setup)
    assert setup_argv[0] == "setup"
    new = _resolved(setup_args, left)
    assert getattr(new, key) == other
    for kept in set(VALUE_KEYS) - {key, "domain"}:
        assert getattr(new, kept) == saved.values[kept]


def test_the_locked_refusal_names_every_locked_value_that_changed() -> None:
    """Two changed: one teardown with both old values and one setup with both new."""
    saved = _saved_with_a_finished_stage()
    with pytest.raises(CheckRefused) as stop:
        check_locked(owner_values(aws_region="eu-west-2", bootstrap_qualifier="other"), saved)
    message = str(stop.value)
    assert "Changing aws_region and bootstrap_qualifier means" in message
    teardown, setup = _commands_in(message)
    torn = _resolved(_parse(teardown)[1], saved.values)
    assert (torn.aws_region, torn.bootstrap_qualifier) == ("eu-west-1", "iwatch")
    new = _resolved(_parse(setup)[1], torn.to_json())
    assert (new.aws_region, new.bootstrap_qualifier) == ("eu-west-2", "other")


def test_the_locked_refusals_setup_carries_what_the_refused_run_did_not_save() -> None:
    """A value that is not locked, given with it, is in the setup; a new address is only named."""
    saved = _saved_with_a_finished_stage()
    given = owner_values(
        aws_region="eu-west-2", sender_name="digest", admin_email="new-admin@example.com"
    )
    with pytest.raises(CheckRefused) as stop:
        check_locked(given, saved)
    message = str(stop.value)
    teardown, setup = _commands_in(message)
    assert "--sender-name" not in teardown
    assert _resolved(_parse(setup)[1], saved.values).sender_name == "digest"
    assert message.endswith(" with --admin-email and the address given now.")
    assert "new-admin@example.com" not in message


def test_the_locked_refusal_commands_run_as_printed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A region changed: the printed teardown tears the instance down, and the printed setup parses.

    Through `main`, with the teardown's fakes: the setup is refused with exit 3, its message's
    teardown is run as printed and finishes with exit 0, and the saved file then lets the printed
    setup's region through the locked check.
    """
    hide_other_stages(monkeypatch)
    instance = whole_instance()
    instance.saved.save(saved_path(DOMAIN, tmp_path))
    values_file = tmp_path / "values.json"
    new_values = {**owner_values().to_json(), "aws_region": "eu-west-2"}
    values_file.write_text(json.dumps(new_values), encoding="utf-8")
    refused = _run(tmp_path, instance, ["setup", "--values", str(values_file)])
    assert refused["exit_code"] == 3  # noqa: PLR2004
    teardown, setup = _commands_in(str(refused["message"]))
    # Pasted as printed, plus the owner's `--values` file, which holds the new region.
    ran = _run(
        tmp_path, instance, [*shlex.split(teardown)[len(PREFIX) :], "--values", str(values_file)]
    )
    assert ran["exit_code"] == 0, ran
    after = SavedState.load(saved_path(DOMAIN, tmp_path))
    assert after is not None
    assert after.stages == {}
    assert after.values["aws_region"] == "eu-west-1"
    _, args = _parse(setup)
    flags = {key: getattr(args, key, None) for key in VALUE_KEYS}
    resolved = resolve_values(flags, None, after.values, {})
    assert resolved.aws_region == "eu-west-2"
    check_locked(resolved, after)


def _run(home: Path, instance: Instance, argv: list[str]) -> dict[str, object]:
    stdout = io.StringIO()
    world = World(
        home=home,
        environ={"ITINERARYWATCH_CLOUDFLARE_TOKEN": instance.cloudflare.owner_token},
        stdout=stdout,
        stderr=io.StringIO(),
        runner=instance.runner,
        prompt_secret=_no_prompt,
        aws_session_factory=instance.aws.session_factory,
        cloudflare_transport=instance.cloudflare.fake.transport,
        http_transport=None,
        sleep=instance.clock.sleep,
        monotonic=instance.clock.monotonic,
    )
    code = main(["--output", "json", *argv], world=world)
    result = json.loads(stdout.getvalue())
    assert isinstance(result, dict)
    result["exit_code"] = code
    return result


def _no_prompt(prompt: str) -> str:
    message = f"A test MUST NOT be asked for a secret: {prompt}"
    raise AssertionError(message)


def test_a_usage_error_names_the_help_command_whole() -> None:
    """The parser's error says `uv run itinerarywatch <command> --help`, for the command asked."""
    parser = build_parser(
        Reporter(stream=io.StringIO()), default_stages(), default_teardown_steps()
    )
    with pytest.raises(UsageError) as stop:
        parser.parse_args(["setup", "nosuchstage"])
    assert "`uv run itinerarywatch setup --help`" in str(stop.value)
    with pytest.raises(UsageError) as stop:
        parser.parse_args(["--nonsense"])
    assert "`uv run itinerarywatch --help`" in str(stop.value)


def test_the_required_flags_still_name_the_domain_first() -> None:
    """The rig's flags, which the other tests paste, start with `--domain`."""
    assert REQUIRED_FLAGS[0] == "--domain"


# ---- API Gateway's service-linked role (D160) -------------------------------------------------


def test_the_policies_step_says_in_its_plan_and_its_run_that_the_role_stays(tmp_path: Path) -> None:
    """One line, in the plan and in the run, naming the role and why; the role is never deleted."""
    instance = whole_instance()
    context = instance.context(tmp_path)
    assert POLICIES.plan(context).count(ROLE_STAYS) == 1
    POLICIES.run(context)
    out = context.out.stream.getvalue()  # type: ignore[attr-defined]
    assert out.count(ROLE_STAYS) == 1
    assert "AWSServiceRoleForAPIGateway" in ROLE_STAYS
    for why in ("is free", "another API in the account MAY use it", "closing the account ends it"):
        assert why in ROLE_STAYS
    assert "DeleteServiceLinkedRole" not in instance.aws.operations()
    assert "DeleteRole" not in instance.aws.operations()


def test_a_whole_teardown_says_it_once(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Through the command, the line is in the run's lines once, and in no other step's."""
    hide_other_stages(monkeypatch)
    instance = whole_instance()
    instance.saved.save(saved_path(DOMAIN, tmp_path))
    result = _run(tmp_path, instance, ["teardown", *REQUIRED_FLAGS])
    assert result["exit_code"] == 0, result
    lines = result["lines"]
    assert isinstance(lines, list)
    assert lines.count(ROLE_STAYS) == 1
