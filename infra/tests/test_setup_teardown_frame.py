"""`stages.run_teardown`, the frame, with steps of the test's own (E0.10-T03-S02; D176, D190).

RFC 2119 keywords; the capitals are load-bearing. No provider is called: the steps here only
record that they ran. The rules checked:

- **A refusal a step defers is raised once every later step has run**, and only after the saved
  file is saved, so that what the later steps undid is kept.
- **The step that deferred is reported not done, with the refusal's words**; the others done.
- **A dry run calls no step's `run`, saves nothing and defers nothing.**
- **The run's last word is the kept-account line** (D190, 2).
"""

import io
from dataclasses import dataclass, field
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stages import (
    StageReport,
    StageState,
    kept_account_line,
    run_teardown,
)
from tests.teardown_world import whole_instance

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.stages import Context


@dataclass
class Step:
    """A teardown step that records its run, removes a stage's record, and MAY defer or raise."""

    name: str
    ran: list[str]
    forgets: str | None = None
    defers: str | None = None
    raises: Exception | None = None
    summary: str = "A step of the test's."
    planned: list[str] = field(default_factory=list)

    def plan(self, context: Context) -> list[str]:
        """Say the step's plan, and record that it was asked."""
        del context
        self.planned.append(self.name)
        return [f"Undo {self.name}."]

    def run(self, context: Context) -> None:
        """Record the run, forget the stage's record unsaved, then defer or raise as told."""
        self.ran.append(self.name)
        if self.forgets is not None:
            # Unsaved on purpose: the frame's own save MUST keep it.
            context.saved.stages.pop(self.forgets, None)
        if self.defers is not None:
            context.deferred.append(CheckRefused(self.defers))
        if self.raises is not None:
            raise self.raises

    def state(self, context: Context) -> StageReport:
        """Say nothing is left."""
        del context
        return StageReport(self.name, StageState.DONE)


def context_on_disk(tmp_path: Path, *, dry_run: bool = False) -> Context:
    """Return a context on a whole instance, its saved file written to disk."""
    context = whole_instance().context(tmp_path)
    context.saved.save(context.saved_path)
    context.dry_run = dry_run
    return context


def on_disk(context: Context) -> SavedState:
    """Return the saved file as it is on disk."""
    state = SavedState.load(context.saved_path)
    assert state is not None
    return state


def printed(context: Context) -> list[str]:
    """Return the lines the context's reporter printed."""
    stream = context.out.stream
    assert isinstance(stream, io.StringIO)
    return stream.getvalue().splitlines()


def test_a_deferred_refusal_is_raised_after_every_step_and_the_save(tmp_path: Path) -> None:
    """The first deferred refusal, once every step ran and the file was saved."""
    context = context_on_disk(tmp_path)
    ran: list[str] = []
    steps = [
        Step("first", ran, defers="Left the first thing."),
        Step("second", ran, forgets="github", defers="Left the second thing."),
        Step("third", ran, forgets="clerk"),
    ]
    with pytest.raises(CheckRefused, match="Left the first thing"):
        run_teardown(context, steps, delete_data=False)
    assert ran == ["first", "second", "third"]
    assert {"github", "clerk"}.isdisjoint(on_disk(context).stages)


def test_a_step_that_deferred_is_reported_not_done_with_its_words(tmp_path: Path) -> None:
    """Not done, with the refusal it deferred; a step that deferred nothing is done."""
    context = context_on_disk(tmp_path)
    ran: list[str] = []
    steps = [Step("kept", ran, defers="Left the table."), Step("after", ran)]
    with pytest.raises(CheckRefused):
        run_teardown(context, steps, delete_data=False)
    assert printed(context) == ["Stage kept: not done. Left the table.", "Stage after: done."]
    states = [(each.name, each.state, each.detail) for each in context.out.stages]
    assert states == [
        ("kept", StageState.NOT_DONE, "Left the table."),
        ("after", StageState.DONE, ""),
    ]


def test_a_steps_own_error_stops_the_run_and_is_raised_before_any_deferred(
    tmp_path: Path,
) -> None:
    """A step that raises stops the run; what it and earlier steps undid is still saved."""
    context = context_on_disk(tmp_path)
    ran: list[str] = []
    refusal = ProviderRefused("Clerk", "teardown-clerk-application", "Not allowed")
    steps = [
        Step("kept", ran, defers="Left the table."),
        Step("refused", ran, forgets="github", raises=refusal),
        Step("never", ran),
    ]
    with pytest.raises(ProviderRefused):
        run_teardown(context, steps, delete_data=False)
    assert ran == ["kept", "refused"]
    assert "github" not in on_disk(context).stages


def test_a_dry_run_runs_no_step_saves_nothing_and_defers_nothing(tmp_path: Path) -> None:
    """Plans only: the saved file is as it was, and nothing is deferred or raised."""
    context = context_on_disk(tmp_path, dry_run=True)
    before = context.saved_path.read_text(encoding="utf-8")
    ran: list[str] = []
    step = Step("first", ran, forgets="github", defers="Left it.")
    assert run_teardown(context, [step], delete_data=False) == ""
    assert ran == []
    assert step.planned == ["first"]
    assert context.deferred == []
    assert context.saved_path.read_text(encoding="utf-8") == before


def test_the_last_word_is_the_kept_account_line(tmp_path: Path) -> None:
    """A whole run returns the line that says the saved file keeps the account (D190, 2)."""
    context = context_on_disk(tmp_path)
    last = run_teardown(context, [Step("only", [])], delete_data=False)
    assert last == kept_account_line(context)
    assert str(context.saved_path) in last
    assert last.endswith("move that file aside first.")
