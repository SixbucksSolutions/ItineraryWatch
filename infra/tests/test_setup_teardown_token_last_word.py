"""The `tokens` step's last word, which depends on whether the data table was kept (D190, D223).

RFC 2119 keywords; the capitals are load-bearing. The step ends by saying what to do with the
Cloudflare token the owner made. **Where the `data-table` step kept the table for its items in
this run, the teardown is not done**, and the `--delete-data` run to come asks for a token again
(its `check` step, D223, 4): the step says in one line to keep the token, or roll it, until that
run is done, then delete it. **Otherwise the line says to delete it once the teardown is done**,
not "now" (D226): the `clerk-application` step runs after this one, and a run that fails there
asks for the token again.

- **A whole teardown** with a kept table, with an empty one, and with `--delete-data` on a full
  one says the right line, once, and never the other.
- **The kept table's run says it once**, and the `--delete-data` run after it says the other.
- **A step that never reached the data table** (`Context.data_table_kept` is false) says the plain
  line, whatever the table holds.
- **`--dry-run`'s plan** says both, since it cannot know the table's items.
"""

import io
from typing import TYPE_CHECKING

from itinerarywatch_setup.teardown_data_table import STEP as DATA_TABLE
from itinerarywatch_setup.teardown_tokens import KEPT_LAST_WORD, LAST_WORD
from itinerarywatch_setup.teardown_tokens import STEP as TOKENS
from tests.teardown_world import FakeTable, whole_instance
from tests.test_setup_teardown_command import Run, set_up, teardown

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.stages import Context


def _said(run: Run) -> tuple[int, int]:
    # How many times each last word is among the lines the run printed.
    lines = run.lines()
    return lines.count(LAST_WORD), lines.count(KEPT_LAST_WORD)


def _lines(context: Context) -> list[str]:
    stream = context.out.stream
    assert isinstance(stream, io.StringIO)
    return stream.getvalue().splitlines()


def test_the_two_words_differ_and_the_kept_one_gives_both_halves_in_one_line() -> None:
    """Keep or roll it until the `--delete-data` run is done, then delete it: one line, no break."""
    assert "\n" not in KEPT_LAST_WORD
    assert KEPT_LAST_WORD != LAST_WORD
    for word in ("Keep", "roll", "--delete-data", "needs one again", "MUST delete it"):
        assert word in KEPT_LAST_WORD
    assert "delete the Cloudflare token" in LAST_WORD
    assert "--delete-data" not in LAST_WORD


def test_the_plain_word_says_once_the_teardown_is_done_and_never_now() -> None:
    """D226: the `clerk-application` step runs after `tokens`, so "now" would be too early."""
    assert LAST_WORD.startswith("Once the teardown is done, you MUST delete the Cloudflare token")
    assert " now" not in LAST_WORD.lower()
    assert " now" not in KEPT_LAST_WORD.lower()


def test_a_whole_teardown_that_keeps_the_table_says_to_keep_the_token(tmp_path: Path) -> None:
    """The table holds items: the line says keep it, once, and never the plain one."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=7)
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3  # noqa: PLR2004 - The kept table's exit.
    assert _said(run) == (0, 1)


def test_the_run_after_a_kept_table_says_to_delete_the_token_now(tmp_path: Path) -> None:
    """The first run keeps the token; the `--delete-data` run, which is done, says delete it."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=7)
    set_up(tmp_path, instance)
    assert _said(teardown(tmp_path, instance)) == (0, 1)
    again = teardown(tmp_path, instance, "--delete-data")
    assert again.code == 0, again.result()
    assert _said(again) == (1, 0)


def test_a_whole_teardown_with_an_empty_table_says_to_delete_the_token(tmp_path: Path) -> None:
    """No table is kept: the line is the one it always was, once."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    assert _said(run) == (1, 0)


def test_delete_data_on_a_full_table_says_to_delete_the_token(tmp_path: Path) -> None:
    """The table goes with its history, so nothing is kept and the token is not needed again."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=7)
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance, "--delete-data")
    assert run.code == 0, run.result()
    assert instance.aws.table is None
    assert _said(run) == (1, 0)


def test_a_run_stopped_before_the_data_table_says_neither_word(tmp_path: Path) -> None:
    """A teardown refused for want of a recorded account stops at `check`: nothing is said."""
    instance = whole_instance()
    instance.saved.account_id = None
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3  # noqa: PLR2004 - A check's refusal.
    assert _said(run) == (0, 0)


def test_the_flag_is_set_by_the_data_table_step_and_by_nothing_else(tmp_path: Path) -> None:
    """Fresh, it is false; the step that leaves the table sets it; the tokens step reads it."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=3)
    context = instance.context(tmp_path)
    assert context.data_table_kept is False
    # A tokens step that runs without the data table's having been reached says the plain line.
    TOKENS.run(context)
    assert LAST_WORD in _lines(context)
    assert KEPT_LAST_WORD not in _lines(context)
    # The data table left alone for its items sets it.
    other = whole_instance()
    other.aws.table = FakeTable(items=3)
    kept = other.context(tmp_path)
    DATA_TABLE.run(kept)
    assert kept.data_table_kept is True
    assert len(kept.deferred) == 1
    # With `--delete-data` the table goes, and nothing is kept.
    full = whole_instance()
    full.aws.table = FakeTable(items=3)
    gone = full.context(tmp_path, delete_data=True)
    DATA_TABLE.run(gone)
    assert gone.data_table_kept is False


def test_the_plan_says_both_words_since_it_cannot_know_the_tables_items(tmp_path: Path) -> None:
    """`--dry-run` calls nothing: its plan says the token is deleted, or kept for a table's run."""
    instance = whole_instance()
    plan = TOKENS.plan(instance.context(tmp_path))
    (line,) = [each for each in plan if "Cloudflare token made for the command" in each]
    assert "once the teardown is done" in line
    assert "MUST delete" in line
    assert "--delete-data" in line
    assert "kept, or rolled" in line
    assert instance.aws.calls == []
