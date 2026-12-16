"""The teardown's first step, `check`: the AWS account, then the Cloudflare token (D223, 4).

RFC 2119 keywords; the capitals are load-bearing. Each test runs `main` in a `cli.World` whose
providers are `tests/teardown_world.py`'s instance in memory, as `test_setup_teardown_command.py`
does, so that no test reaches AWS, Cloudflare, Clerk or GitHub. The rules checked:

- **A wrong token stops a whole teardown with nothing deleted or switched off**, in AWS, GitHub,
  Cloudflare and Clerk, whichever refusal of S01's it meets: one Cloudflare does not accept, one
  that sees two accounts or none, one that is not active, one for another account than the
  recorded one.
- **A teardown refused whole, with no AWS account recorded or another one signed in, asks for no
  token**: the prompt is never called (D192).
- **The prompt is called exactly once in a whole teardown, before the first delete**, and the
  account is read once, since every step shares the run's one session.
- **A dry run never asks.**
- **A teardown run again after a complete one ends well.**
- **The teardown's `check` is a step of its own**, not `setup`'s `check` stage.
"""

import io
import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.cli import World, main
from itinerarywatch_setup.saved import saved_path
from itinerarywatch_setup.stages import CheckStage, default_stages, default_teardown_steps
from itinerarywatch_setup.teardown_check import PASSED, PASSED_WITH_NO_ACCOUNT
from itinerarywatch_setup.teardown_check import STEP as CHECK
from tests.setup_rig import REQUIRED_FLAGS, hide_other_stages
from tests.teardown_world import OTHER_ACCOUNT, Instance, whole_instance
from tests.test_setup_cloudflare_tokens import ACCOUNT_ID, DOMAIN, OTHER_ACCOUNT_ID, VERIFY_PATH
from tests.test_setup_teardown import clerk_deletes, gh_writes
from tests.test_setup_teardown_command import all_gone, saved, set_up

if TYPE_CHECKING:
    from pathlib import Path


@pytest.fixture(autouse=True)
def _only_the_teardown(monkeypatch: pytest.MonkeyPatch) -> None:
    """Hide every stage module (D186): `teardown` runs only its own steps."""
    hide_other_stages(monkeypatch)


class Prompted:
    """A run whose token comes from the prompt, which counts its calls and what had happened."""

    def __init__(self, home: Path, instance: Instance, argv: list[str]) -> None:
        """Run `main` with `argv`; the token is not in the environment, so the prompt is used."""
        self.instance = instance
        self.calls = 0
        self.changed_before_the_first_ask: list[str] | None = None
        self.stdout = io.StringIO()
        world = World(
            home=home,
            environ={},
            stdout=self.stdout,
            stderr=io.StringIO(),
            runner=instance.runner,
            prompt_secret=self._prompt,
            aws_session_factory=instance.aws.session_factory,
            cloudflare_transport=instance.cloudflare.fake.transport,
            http_transport=None,
            sleep=instance.clock.sleep,
            monotonic=instance.clock.monotonic,
        )
        self.code = main(["--output", "json", *argv], world=world)

    def _prompt(self, prompt: str) -> str:
        self.calls += 1
        if self.changed_before_the_first_ask is None:
            self.changed_before_the_first_ask = changes(self.instance)
        assert "Cloudflare token" in prompt
        return self.instance.cloudflare.owner_token

    def result(self) -> dict[str, object]:
        """Return the one JSON object `--output json` printed."""
        value = json.loads(self.stdout.getvalue())
        assert isinstance(value, dict)
        return value

    def steps(self) -> list[str]:
        """Return the steps the run reported, in order."""
        stages = self.result()["stages"]
        assert isinstance(stages, list)
        return [str(each["name"]) for each in stages]

    def lines(self) -> list[str]:
        """Return the lines a person would have read."""
        lines = self.result()["lines"]
        assert isinstance(lines, list)
        return [str(line) for line in lines]


def changes(instance: Instance) -> list[str]:
    """Return every change any provider was asked for: nothing, until a step deletes."""
    found = [f"aws {operation}" for operation in instance.aws.writes()]
    found += [f"gh {args}" for args in gh_writes(instance)]
    found += [f"clerk {args}" for args in clerk_deletes(instance)]
    found += [
        f"cloudflare {r.method} {r.path}"
        for r in instance.cloudflare.fake.requests
        if r.method != "GET"
    ]
    return found


def teardown(home: Path, instance: Instance, *extra: str) -> Prompted:
    """Run `teardown` with the instance's values and the token at the prompt."""
    return Prompted(home, instance, ["teardown", *REQUIRED_FLAGS, *extra])


def _refuse_401(instance: Instance) -> None:
    # A rolled or deleted token: Cloudflare's own words, as the probe saw them (D224).
    instance.cloudflare.fake.refuse("GET", "/accounts", [(1000, "Invalid API Token")], status=401)


def _two_accounts(instance: Instance) -> None:
    instance.cloudflare.accounts.append({"id": OTHER_ACCOUNT_ID, "name": "Another"})


def _no_account(instance: Instance) -> None:
    # A user-owned token, the old template's: `GET /accounts` lists none (D221).
    instance.cloudflare.accounts.clear()


def _not_active(instance: Instance) -> None:
    instance.cloudflare.owner_status = "disabled"


def _another_accounts_token(instance: Instance) -> None:
    # The token is the one account's it sees, and the saved file records another (D223, 1).
    instance.saved.stages["cloudflare"]["account_id"] = OTHER_ACCOUNT_ID


WRONG_TOKENS = {
    "not accepted": (_refuse_401, "does not accept"),
    "two accounts": (_two_accounts, "2 accounts"),
    "no account": (_no_account, "0 accounts"),
    "not active": (_not_active, "not active"),
    "another account's": (_another_accounts_token, "another Cloudflare account"),
}


@pytest.mark.parametrize("case", WRONG_TOKENS)
def test_a_wrong_token_stops_the_whole_teardown_with_nothing_gone(
    tmp_path: Path, case: str
) -> None:
    """Exit 3 at the first step: nothing is deleted or switched off, anywhere, and no id printed."""
    prepare, words = WRONG_TOKENS[case]
    instance = whole_instance()
    prepare(instance)
    set_up(tmp_path, instance)
    before = set(saved(tmp_path).stages)
    run = teardown(tmp_path, instance)
    assert run.code == 3, run.result()  # noqa: PLR2004
    assert words in str(run.result()["message"])
    assert run.steps() == []
    assert changes(instance) == []
    assert instance.fork.enabled is True
    assert instance.aws.stacks
    assert instance.aws.table is not None
    assert instance.cloudflare.tokens
    assert instance.clerk.applications
    assert set(saved(tmp_path).stages) == before
    for identifier in (ACCOUNT_ID, OTHER_ACCOUNT_ID):
        assert identifier not in json.dumps(run.result())
    assert run.calls == 1


def test_a_wrong_token_is_a_refusal_of_the_check_step_not_of_a_later_one(tmp_path: Path) -> None:
    """Called alone, the step raises the session's refusal after the AWS guard has passed."""
    instance = whole_instance()
    _two_accounts(instance)
    context = instance.context(tmp_path)
    with pytest.raises(Exception, match="2 accounts"):
        CHECK.run(context)
    assert instance.aws.operations() == ["GetCallerIdentity"]
    assert changes(instance) == []


def test_a_passing_check_mints_deletes_and_saves_nothing(tmp_path: Path) -> None:
    """With the right token too: two reads of Cloudflare, one of AWS, and the saved file as it was.

    The lookup token is minted by the first step that needs it, so a check that passed leaves
    nothing behind when the next step stops.
    """
    instance = whole_instance()
    context = instance.context(tmp_path)
    stages = json.dumps(context.saved.stages)
    CHECK.run(context)
    assert changes(instance) == []
    assert instance.aws.operations() == ["GetCallerIdentity"]
    assert [r.path for r in instance.cloudflare.fake.requests] == ["/accounts", VERIFY_PATH]
    assert instance.runner.calls == []
    assert json.dumps(context.saved.stages) == stages
    assert not context.saved_path.exists()


# A teardown refused whole asks for nothing (D192).


def test_with_no_aws_account_recorded_it_is_refused_without_the_prompt(tmp_path: Path) -> None:
    """D192: exit 3 at the guard, and the Cloudflare token was never asked for."""
    instance = whole_instance(account_id=None)
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3, run.result()  # noqa: PLR2004
    assert "records no AWS account" in str(run.result()["message"])
    assert run.calls == 0
    assert instance.cloudflare.fake.requests == []
    assert instance.aws.calls == []
    assert changes(instance) == []


def test_in_another_aws_account_it_is_refused_without_the_prompt(tmp_path: Path) -> None:
    """The guard compares the signed-in account first: exit 3, nothing asked of Cloudflare."""
    instance = whole_instance()
    instance.aws.account = OTHER_ACCOUNT
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3, run.result()  # noqa: PLR2004
    assert run.calls == 0
    assert instance.cloudflare.fake.requests == []
    assert instance.aws.operations() == ["GetCallerIdentity"]
    assert changes(instance) == []


# The prompt, once, before the first delete.


def test_a_whole_teardown_asks_once_before_the_first_delete_and_reads_the_account_once(
    tmp_path: Path,
) -> None:
    """One prompt, one `GET /accounts`, one verify: every step shares the run's one session."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    assert run.calls == 1
    assert run.changed_before_the_first_ask == []
    paths = [request.path for request in instance.cloudflare.fake.requests]
    assert paths.count("/accounts") == 1
    assert paths.count(VERIFY_PATH) == 1
    assert run.steps()[0] == "check"
    assert run.lines().count(PASSED) == 1
    assert run.lines().index(PASSED) < min(
        i for i, line in enumerate(run.lines()) if line.startswith("Stage actions")
    )
    all_gone(instance)


def test_the_token_is_in_the_environment_and_no_prompt_is_shown(tmp_path: Path) -> None:
    """With `ITINERARYWATCH_CLOUDFLARE_TOKEN` set, the step reads it and the prompt never shows."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    stdout = io.StringIO()
    asked: list[str] = []

    def prompt(text: str) -> str:
        asked.append(text)
        return ""

    world = World(
        home=tmp_path,
        environ={"ITINERARYWATCH_CLOUDFLARE_TOKEN": instance.cloudflare.owner_token},
        stdout=stdout,
        stderr=io.StringIO(),
        runner=instance.runner,
        prompt_secret=prompt,
        aws_session_factory=instance.aws.session_factory,
        cloudflare_transport=instance.cloudflare.fake.transport,
        http_transport=None,
        sleep=instance.clock.sleep,
        monotonic=instance.clock.monotonic,
    )
    assert main(["--output", "json", "teardown", *REQUIRED_FLAGS], world=world) == 0
    assert asked == []


def test_a_dry_run_never_asks_and_reaches_no_provider(tmp_path: Path) -> None:
    """The plan names the token and says it is asked for; nothing is asked, called or saved."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    before = saved_path(DOMAIN, tmp_path).read_text(encoding="utf-8")
    run = Prompted(tmp_path, instance, ["--dry-run", "teardown", *REQUIRED_FLAGS])
    assert run.code == 0, run.result()
    assert run.calls == 0
    assert run.lines()[0] == "Plan for check:"
    assert any("Ask for a Cloudflare token" in line for line in run.lines())
    assert instance.cloudflare.fake.requests == []
    assert instance.aws.calls == []
    assert instance.runner.calls == []
    assert saved_path(DOMAIN, tmp_path).read_text(encoding="utf-8") == before


def test_a_teardown_run_again_after_a_complete_one_ends_well(tmp_path: Path) -> None:
    """The second run's `check` passes with nothing left, and every step is still a no-op."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    first = teardown(tmp_path, instance)
    assert first.code == 0, first.result()
    second = teardown(tmp_path, instance)
    assert second.code == 0, second.result()
    assert second.calls == 1
    assert second.steps()[0] == "check"
    # Nothing is recorded to compare the token's account with any more, and it does not say it was.
    assert PASSED in first.lines()
    assert PASSED not in second.lines()
    assert second.lines().count(PASSED_WITH_NO_ACCOUNT) == 1
    assert saved(tmp_path).stages == {}
    all_gone(instance)


# The step is the teardown's own.


def test_the_teardown_check_is_a_step_and_not_setups_check_stage() -> None:
    """Two things share a name: a stage of `setup` and a step of `teardown`; they are not one."""
    first = default_teardown_steps()[0]
    assert first is CHECK
    assert first.name == default_stages()[0].name == "check"
    assert isinstance(default_stages()[0], CheckStage)
    assert not isinstance(first, CheckStage)
    assert "Check" in CHECK.summary
