"""The commands the program suggests to its owner, each complete (E0.11-T01-S03).

RFC 2119 keywords; the capitals are load-bearing. **Every command a message suggests MUST be
complete, so that the owner can paste it as printed**: `uv run itinerarywatch`, the subcommand,
`--domain` with the instance's domain, and any flag it needs (the epic's "Every command the
program suggests is complete", D220).

- **Every message that suggests a command MUST build it here**, never write it out. A test reads
  every string of the package's source and fails on a command written out that is not complete
  (`tests/test_setup_suggestions.py`).
- **The other values come from the saved file**, which every `setup` and `teardown` writes before
  its first stage runs (D175), so a command needs `--domain`, which names that file, and a value
  only where the saved file does not hold what the command needs: after a run that saved nothing,
  which is `status` (whose saved file MAY be absent, and then holds none) and one a locked value
  refused, `values.unsaved_values` gives them. **A stage suggests a `setup` only through
  `values.setup_command`**, which adds them, and says `values.unsaved_address`'s words after it.
- **No domain is known** for `values --skeleton` and for help, so those are complete without one.
- **A value is quoted when a shell MAY split or expand it**, with single quotes, which PowerShell
  and bash both read as they are: a comma or a leading `@` too, which bash passes and PowerShell
  does not. A single quote inside a value is escaped as bash reads it, not PowerShell; only an AWS
  profile's name could hold one.
- **A value that starts with a dash is joined to its flag with an equals sign**: after a space, the
  parser reads it as a flag of its own.
- **The grammar's words are not quoted**: a subcommand, a stage and a placeholder such as
  `<command>` are the program's own, and a placeholder is written as it is for the owner to
  replace.
"""

import re
import shlex
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

# What the owner types to run the command, from `infra/` of the clone (docs/setup.md 2.2).
PROGRAM = "itinerarywatch"
RUN = f"uv run {PROGRAM}"
DOMAIN_FLAG = "--domain"
HELP_FLAG = "--help"
# The teardown's flag that deletes the data table whatever it holds (D190).
DELETE_DATA_FLAG = "--delete-data"
# What PowerShell and bash both pass as it is, unquoted.
_PLAIN = re.compile(r"[A-Za-z0-9_./:+-]+")


def value_flag(key: str) -> str:
    """Return a value's flag: `admin_email` is `--admin-email` (D167)."""
    return "--" + key.replace("_", "-")


def quoted(word: str) -> str:
    """Return `word` as one shell word, in single quotes only when it needs them."""
    if _PLAIN.fullmatch(word):
        return word
    quoted_word = shlex.quote(word)
    # `shlex` leaves what bash alone passes as it is, such as a comma, unquoted.
    return quoted_word if quoted_word != word else f"'{word}'"


def command(
    subcommand: str | None = None,
    stage: str | None = None,
    *,
    domain: str | None = None,
    values: Mapping[str, str] | None = None,
    flags: Sequence[str] = (),
) -> str:
    """Return a command to paste: `uv run itinerarywatch <subcommand> [<stage>] --domain ...`.

    Args:
        subcommand: `setup`, `teardown`, `status`, `values`, a placeholder such as `<command>`,
            or `None` for the program alone, as `uv run itinerarywatch --help` is.
        stage: The stage `setup` is asked for alone, if any.
        domain: The instance's domain, quoted when a shell would split it; `None` only where no
            domain is known (`values --skeleton`, help).
        values: Other values the command needs, by the owner's key, each given as its flag.
        flags: Flags that take no value, such as `--delete-data` or `--help`, as they are
            written.

    Returns:
        The command, its words separated by single spaces.
    """
    words = [RUN]
    if subcommand is not None:
        words.append(subcommand)
    if stage is not None:
        words.append(stage)
    if domain is not None:
        words += [DOMAIN_FLAG, quoted(domain)]
    for key, value in (values or {}).items():
        flag, word = value_flag(key), quoted(value)
        # After a space, the parser would read a value such as `-work` as a flag of its own.
        words += [f"{flag}={word}"] if value.startswith("-") else [flag, word]
    words.extend(flags)
    return " ".join(words)
