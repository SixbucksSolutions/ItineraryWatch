"""Finds a suggested command that is not complete, in the text of a Python source (E0.11-T01-S03).

RFC 2119 keywords; the capitals are load-bearing. **Every command the program suggests MUST be
complete** (D220's epic, "Every command the program suggests is complete"): `uv run
itinerarywatch`, the subcommand, `--domain` and any flag it needs, so that the owner can paste it
as printed. This module is the instrument that checks it over the package's source, not over what
a test run happens to print, so that a message on a path no test takes is read too.

- **It reads every string literal of a module's syntax tree**, an implicit concatenation of
  literals, an f-string and a sum of literals each joined into one string, so that a command split
  over two literals is read whole. A module's, class's or function's docstring is left out, since
  it describes the design for a maintainer and suggests nothing to the owner.
- **A suggested command is found in two ways**: a mention of `itinerarywatch` followed by a
  subcommand, a flag or a placeholder (`itinerarywatch setup aws`), and a backticked span that
  starts with a subcommand's name (`setup aws`, or `teardown` after "Run"), which names a command
  without its program. A subcommand's name alone elsewhere, such as `status` of a run's JSON, is a
  field's name and no command.
- **A mention is complete when** it starts with `uv run `; and, unless it is only help (`--help`),
  or `values --skeleton`, which no domain is known for, it holds `--domain` with the domain's
  value after it.
- **The grammar is exempt by an explicit, narrow list**, `GRAMMAR_EXEMPT`: a string that is a line
  of `Usage:` is a grammar of the command line, which the owner reads and never pastes.

The finder is itself tested on planted bad strings and good ones (`test_setup_suggestions.py`),
since a finder that returns nothing is no proof that nothing is there.
"""

import ast
import re
from dataclasses import dataclass
from pathlib import Path  # noqa: TC003 - Used at run time, by `glob`.

SUBCOMMANDS = ("setup", "teardown", "status", "values")
# A word that stands for another in a help text, not a value to paste. `<domain>`, as in the DNS
# records' comment `itinerarywatch <domain>`, is no command's.
PLACEHOLDER = re.compile(r"<(?:command|stage)>")
# The program's name as a word of its own: not `itinerarywatch-app`, `itinerarywatch_infra` or
# `itinerarywatch.example`, and not `{itinerarywatch...` of a format field. What follows it, up to
# a backtick or the end of the line, is the command's arguments.
_MENTION = re.compile(r"(?<![\w./{-])(?P<uv>uv run )?itinerarywatch(?![\w.-])(?P<rest>[^`\n]*)")
# A backticked span.
_SPAN = re.compile(r"`([^`\n]*)`")
# "Run " or "run " just before a span: the span is then a command to run.
_RUN = re.compile(r"\b[Rr]un $")
# `--domain` followed by its value: a word or an f-string's `{...}` field.
_DOMAIN_FLAG = re.compile(r"(?:^|\s)--domain(?:\s+|=)\S")


@dataclass(frozen=True)
class Exemption:
    """One string the finder does not read, by the file it is in and the text it starts with.

    Attributes:
        file: The module's file name.
        starts: What the string starts with.
        why: Why it is a grammar and no suggestion.
    """

    file: str
    starts: str
    why: str


# The command line's grammar, which no one pastes (docs/setup.md's `Usage:` lines are the same).
# Empty while `cli.py` builds every `Usage:` line from its `PROGRAM`, which no literal holds.
GRAMMAR_EXEMPT: tuple[Exemption, ...] = ()


@dataclass(frozen=True)
class Offender:
    """A suggested command that is not complete.

    Attributes:
        file: The module's file name.
        line: The line the string starts on.
        command: The command as the string gives it.
        problem: What it lacks.
    """

    file: str
    line: int
    command: str
    problem: str


def _field(expression: ast.expr) -> str:
    return "{" + ast.unparse(expression) + "}"


def joined(node: ast.expr) -> str | None:
    """Return the one string a literal, an f-string or a sum of them gives, else `None`.

    An f-string's fields are written as `{source}`, so that `--domain {domain}` reads as a flag
    with a value.
    """
    if isinstance(node, ast.Constant):
        return node.value if isinstance(node.value, str) else None
    if isinstance(node, ast.JoinedStr):
        parts: list[str] = []
        for value in node.values:
            if isinstance(value, ast.Constant) and isinstance(value.value, str):
                parts.append(value.value)
            elif isinstance(value, ast.FormattedValue):
                parts.append(_field(value.value))
        return "".join(parts)
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Add):
        left, right = joined(node.left), joined(node.right)
        if left is not None and right is not None:
            return left + right
    return None


def _docstrings(tree: ast.Module) -> set[int]:
    # The ids of the nodes that are docstrings: a bare string statement is a docstring, or is
    # no message at all.
    found: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant):
            found.add(id(node.value))
    return found


def strings(source: str) -> list[tuple[int, str]]:
    """Return each message string of a source: its line, and its text joined whole.

    A sum of literals, and a literal inside an f-string, are read once, as the whole, and not
    again as their parts.
    """
    tree = ast.parse(source)
    skip = _docstrings(tree)
    parts: set[int] = set()
    found: list[tuple[int, str]] = []
    # Outermost first: `ast.walk` is breadth first, so a sum or an f-string comes before its parts.
    for node in ast.walk(tree):
        if id(node) in skip or id(node) in parts:
            continue
        if isinstance(node, ast.JoinedStr | ast.BinOp | ast.Constant):
            text = joined(node)
            if text is None:
                continue
            for inner in ast.walk(node):
                if inner is not node:
                    parts.add(id(inner))
            found.append((node.lineno, text))
    return sorted(found)


def _problem(words: list[str], rest: str, *, with_uv: bool) -> str | None:
    first = words[0] if words else ""
    looks_like_command = (
        first in SUBCOMMANDS or first.startswith("--") or bool(PLACEHOLDER.fullmatch(first))
    )
    if not looks_like_command:
        return None  # Not a command: `itinerarywatch example.com`, the DNS comment's marker.
    lacks: list[str] = []
    if not with_uv:
        lacks.append("`uv run`")
    if "--help" in words:
        pass  # Help needs no subcommand's flag, and no domain.
    elif first in SUBCOMMANDS:
        skeleton = first == "values" and "--skeleton" in words
        if not skeleton and not _DOMAIN_FLAG.search(rest):
            lacks.append("`--domain` with the domain")
    else:
        lacks.append("a subcommand")
    if not lacks:
        return None
    return "lacks " + " and ".join(lacks)


def find_in_text(text: str) -> list[tuple[str, str]]:
    """Return each incomplete command a string suggests, as its text and what it lacks."""
    found: list[tuple[str, str]] = []
    for mention in _MENTION.finditer(text):
        rest = mention["rest"]
        problem = _problem(rest.split(), rest, with_uv=mention["uv"] is not None)
        if problem is not None:
            found.append((mention.group(0).strip(), problem))
    for span in _SPAN.finditer(text):
        words = span[1].split()
        # A span that starts with the program's own name or `uv` was read above. A subcommand's
        # name alone is a command only after "Run": `status` of a run's JSON is a field's name.
        before = text[: span.start()]
        if words and words[0] in SUBCOMMANDS and (len(words) > 1 or _RUN.search(before)):
            found.append((span[1], "names a subcommand without `uv run itinerarywatch`"))
    return found


def find_in_source(source: str, file: str) -> list[Offender]:
    """Return every incomplete suggested command in a module's source, but the exempt grammar."""
    offenders: list[Offender] = []
    for line, text in strings(source):
        if any(e.file == file and text.startswith(e.starts) for e in GRAMMAR_EXEMPT):
            continue
        offenders.extend(Offender(file, line, command, why) for command, why in find_in_text(text))
    return offenders


def find_in_package(directory: Path) -> list[Offender]:
    """Return every incomplete suggested command in the modules of a package's directory."""
    offenders: list[Offender] = []
    for path in sorted(directory.glob("*.py")):
        offenders.extend(find_in_source(path.read_text(encoding="utf-8"), path.name))
    return offenders
