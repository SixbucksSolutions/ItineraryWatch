"""`itinerarywatch teardown` and `status`, through the command (E0.10-T03-S02; D176, D186, D190).

RFC 2119 keywords; the capitals are load-bearing. Each test runs `main` in a `cli.World` whose
providers are `tests/teardown_world.py`'s instance in memory, so that no test reaches AWS,
Cloudflare, Clerk or GitHub. **A command test keeps only its own parts** (D186): the stages are
hidden with `hide_other_stages`, and only the teardown's own steps run. The rules checked:

- **The steps run in v0.9's section 9 order**, each after the account guard.
- **Another account is refused before any delete**, anywhere.
- **A run stopped half-way runs again to the end.**
- **A table holding items without `--delete-data` is left as it is, every later step still runs,
  and the run ends with exit 3**; run again with the flag, it finishes (D190).
- **Each stage's record is removed once it is undone** (D176), so that a new setup with other
  values is not refused, and the account's id is kept (D190, 2).
- **`status` reads every stage.**
"""

import io
import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.cli import World, main
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stages import STAGE_NAMES
from itinerarywatch_setup.values import check_locked
from tests.setup_fakes import FakeClock
from tests.setup_rig import (
    REQUIRED_FLAGS,
    assert_lines_capitalized,
    hide_other_stages,
    owner_values,
)
from tests.teardown_world import (
    ACCOUNT,
    APP_STACK,
    BUCKET,
    CLERK,
    OTHER_ACCOUNT,
    OTHER_LOG_GROUPS,
    TOOLKIT_STACK,
    WORKER,
    FakeTable,
    Instance,
    whole_instance,
)
from tests.test_setup_cloudflare_tokens import (
    DOMAIN,
    GROUP_IDS,
    LOOKUP_NAME,
    SETUP_NAME,
    TOKENS_PATH,
    WORKERS_NAME,
    ZONE_ID,
    assert_no_values,
    grants,
)

if TYPE_CHECKING:
    from pathlib import Path

ORDER = [
    "check",
    "actions",
    "app-stack",
    "data-table",
    "certificate-and-address",
    "deploy-role-stack",
    "bootstrap",
    "policies",
    "dns-and-worker",
    "tokens",
    "clerk-application",
]
# The flags of the values the instance was set up with (`owner_values`).
FLAGS = [*REQUIRED_FLAGS]


@pytest.fixture(autouse=True)
def _only_the_teardown(monkeypatch: pytest.MonkeyPatch) -> None:
    """Hide every stage module (D186): `teardown` runs only its own steps."""
    hide_other_stages(monkeypatch)


class Run:
    """One run of the command against an instance, and what it printed."""

    def __init__(self, home: Path, instance: Instance, argv: list[str]) -> None:
        """Run `main` with `argv` in a world on `instance`, its saved file under `home`."""
        self.stdout = io.StringIO()
        self.stderr = io.StringIO()
        world = World(
            home=home,
            environ={"ITINERARYWATCH_CLOUDFLARE_TOKEN": instance.cloudflare.owner_token},
            stdout=self.stdout,
            stderr=self.stderr,
            runner=instance.runner,
            prompt_secret=_no_prompt,
            aws_session_factory=instance.aws.session_factory,
            cloudflare_transport=instance.cloudflare.fake.transport,
            http_transport=None,
            sleep=instance.clock.sleep,
            monotonic=instance.clock.monotonic,
        )
        self.code = main(argv, world=world)

    def result(self) -> dict[str, object]:
        """Return the one JSON object `--output json` printed."""
        value = json.loads(self.stdout.getvalue())
        assert isinstance(value, dict)
        return value

    def states(self) -> dict[str, tuple[str, str]]:
        """Return each step the run reported, with its state and detail."""
        stages = self.result()["stages"]
        assert isinstance(stages, list)
        return {str(each["name"]): (str(each["state"]), str(each["detail"])) for each in stages}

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


def _no_prompt(prompt: str) -> str:
    message = f"A test MUST NOT be asked for a secret: {prompt}"
    raise AssertionError(message)


def saved(home: Path) -> SavedState:
    """Return the saved file the command wrote under `home`."""
    state = SavedState.load(saved_path(DOMAIN, home))
    assert state is not None
    return state


def kept_line(home: Path) -> str:
    """Return the line that says the saved file under `home` keeps the account (D190, 2)."""
    return (
        f"The saved file {saved_path(DOMAIN, home)} keeps the AWS account's id, so the teardown"
        f" can run again; {DOMAIN} can be set up again only in that account. To set it up in"
        " another account, move that file aside first."
    )


def set_up(home: Path, instance: Instance) -> None:
    """Write the instance's saved file under `home`, as a whole setup leaves it."""
    instance.saved.save(saved_path(DOMAIN, home))


def teardown(home: Path, instance: Instance, *extra: str) -> Run:
    """Run `teardown --output json` with the instance's values."""
    return Run(home, instance, ["--output", "json", "teardown", *FLAGS, *extra])


def all_gone(instance: Instance) -> None:
    """Fail unless everything the command made is gone, and nothing else."""
    aws = instance.aws
    assert aws.stacks == {}
    assert aws.table is None
    assert aws.certificates == set()
    assert aws.identities == {DOMAIN}  # The domain's identity goes with the app stack, faked apart.
    assert aws.buckets == {}
    assert aws.policies == {}
    assert sorted(aws.log_groups) == sorted(OTHER_LOG_GROUPS)
    assert instance.fork.enabled is False
    assert instance.cloudflare.records[ZONE_ID] == []
    assert WORKER not in instance.cloudflare.scripts
    assert instance.cloudflare.tokens == {}
    assert instance.clerk.applications == {}


def test_a_whole_teardown_runs_every_step_in_order_and_removes_everything(tmp_path: Path) -> None:
    """Exit 0, the eleven steps, `check` then section 9's order, and nothing the setup made left."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    assert run.steps() == ORDER
    all_gone(instance)
    assert_lines_capitalized("\n".join(run.lines()))
    assert run.lines()[-1] == "Stage clerk-application: done."
    assert run.result()["message"] == f"Teardown is done. {kept_line(tmp_path)}"
    # No token's value reaches the output or the saved file (D168).
    saved_text = saved_path(DOMAIN, tmp_path).read_text(encoding="utf-8")
    assert_no_values(instance.cloudflare, run.stdout.getvalue(), run.stderr.getvalue(), saved_text)


def test_a_whole_teardown_on_account_owned_tokens_asks_each_path_with_its_token(
    tmp_path: Path,
) -> None:
    """D220, D221: each path is asked with its own token (the owner's, lookup, setup or Workers').

    **No request is for a `/user` path, no token made holds a Legacy group, and the permission
    groups are read once** for the whole teardown, in one request with no parameter. The Worker is
    deleted with the Workers token, which holds Workers Admin; Workers Editor cannot do it
    (https://developers.cloudflare.com/workers/authorization/workers/).
    """
    instance = whole_instance()
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    cloudflare = instance.cloudflare
    all_gone(instance)
    cloudflare.assert_no_legacy_group_and_no_user_path()
    for request in cloudflare.fake.requests:
        who = cloudflare.role_of(request.authorization)
        if request.path == "/accounts" or request.path.startswith(TOKENS_PATH):
            assert who == "owner", request
        elif "/workers/scripts/" in request.path and request.method == "DELETE":
            assert who == WORKERS_NAME, request
        elif "/dns_records" in request.path:
            assert who == SETUP_NAME, request
        else:
            assert who == LOOKUP_NAME, request
    (asked,) = cloudflare.group_requests()
    assert asked.params == {}
    assert [r.path for r in cloudflare.fake.requests].count("/accounts") == 1
    assert_no_values(cloudflare, run.stdout.getvalue(), run.stderr.getvalue())


def test_a_teardown_that_makes_the_workers_token_again_still_reads_the_groups_once(
    tmp_path: Path,
) -> None:
    """The lookup token and the Workers token made anew take their ids from one read (D221)."""
    instance = whole_instance()
    cloudflare = instance.cloudflare
    (workers,) = cloudflare.named(WORKERS_NAME)
    del cloudflare.tokens[workers.id]
    set_up(tmp_path, instance)
    assert teardown(tmp_path, instance).code == 0
    (body,) = cloudflare.minted(WORKERS_NAME)
    held = {group for _, _, group in grants(body)}
    assert held == {GROUP_IDS["Workers Admin"], GROUP_IDS["Workers Routes Write"]}
    assert len(cloudflare.group_requests()) == 1
    cloudflare.assert_no_legacy_group_and_no_user_path()


def test_the_kept_account_line_is_the_very_last_line(tmp_path: Path) -> None:
    """D190 (2): in text, the run's last line says the saved file keeps the account's id."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    run = Run(tmp_path, instance, ["teardown", *FLAGS])
    assert run.code == 0
    last = run.stdout.getvalue().rstrip("\n").splitlines()[-1]
    assert last == f"Teardown is done. {kept_line(tmp_path)}"
    assert "move that file aside" in last


def test_a_whole_teardown_removes_every_stage_record_and_keeps_the_account(tmp_path: Path) -> None:
    """D176 and D190 (2): no record left, so the locked values are free; the account is kept."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    assert teardown(tmp_path, instance).code == 0
    after = saved(tmp_path)
    assert after.stages == {}
    assert after.account_id == ACCOUNT
    check_locked(owner_values(aws_region="us-west-2", bootstrap_qualifier="other"), after)


def test_another_account_is_refused_before_any_delete_anywhere(tmp_path: Path) -> None:
    """Exit 3 at the first step's guard: nothing written, and no other provider called."""
    instance = whole_instance()
    instance.aws.account = OTHER_ACCOUNT
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3, run.result()  # noqa: PLR2004
    assert instance.aws.operations() == ["GetCallerIdentity"]
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []
    assert set(saved(tmp_path).stages) == set(STAGE_NAMES[1:])


def test_a_run_stopped_half_way_runs_again_to_the_end(tmp_path: Path) -> None:
    """The app stack still deleting past its limit is exit 4; the next run finishes it all."""
    instance = whole_instance()
    instance.aws.stacks[APP_STACK].reads_to_delete = 10_000
    set_up(tmp_path, instance)
    first = teardown(tmp_path, instance)
    assert first.code == 4, first.result()  # noqa: PLR2004
    assert first.result()["step"] == "teardown-app-stack"
    assert first.steps() == ["check", "actions"]
    assert "github" not in saved(tmp_path).stages
    assert instance.aws.table is not None
    instance.aws.stacks[APP_STACK].reads_to_delete = 2
    second = teardown(tmp_path, instance)
    assert second.code == 0, second.result()
    assert second.steps() == ORDER
    all_gone(instance)
    assert saved(tmp_path).stages == {}
    assert instance.aws.operations().count("DeleteStack") == 3  # noqa: PLR2004


def test_a_table_holding_items_is_left_the_rest_runs_and_the_run_ends_in_exit_3(
    tmp_path: Path,
) -> None:
    """D190: no UpdateTable, no DeleteTable; every later step runs; then exit 3 naming the flag."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=7)
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3, run.result()  # noqa: PLR2004
    assert run.steps() == ORDER
    assert instance.aws.table == FakeTable(items=7)
    assert not [w for w in instance.aws.writes() if w.startswith("dynamodb.")]
    message = str(run.result()["message"])
    assert "itinerarywatch-data" in message
    assert "--delete-data" in message
    # The step that only deferred is not done, with the deferred refusal; the others are done.
    states = run.states()
    assert states.pop("data-table") == ("not_done", message)
    assert {state for state, _ in states.values()} == {"done"}
    # Every later step ran: the bootstrap, the Worker, the tokens and Clerk are gone.
    assert TOOLKIT_STACK not in instance.aws.stacks
    assert BUCKET not in instance.aws.buckets
    assert instance.cloudflare.tokens == {}
    assert instance.clerk.applications == {}
    again = teardown(tmp_path, instance, "--delete-data")
    assert again.code == 0, again.result()
    assert instance.aws.table is None


def test_a_kept_table_is_said_not_done_in_text(tmp_path: Path) -> None:
    """In text, the step's line says not done, with the refusal; the run ends in exit 3."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=1)
    set_up(tmp_path, instance)
    run = Run(tmp_path, instance, ["teardown", *FLAGS])
    assert run.code == 3  # noqa: PLR2004
    lines = run.stdout.getvalue().splitlines()
    (line,) = [each for each in lines if each.startswith("Stage data-table:")]
    assert line.startswith("Stage data-table: not done. ")
    assert "--delete-data" in line
    assert "Stage clerk-application: done." in lines


def test_a_kept_table_and_a_later_refusal_end_in_the_refusals_exit(tmp_path: Path) -> None:
    """A step's refusal stops the run with its own exit, 6, not the deferred exit 3."""
    instance = whole_instance()
    instance.aws.table = FakeTable(items=7)
    refusal = {"errors": [{"message": "forbidden", "long_message": "Not allowed", "code": "x"}]}
    instance.runner.answer(
        [*CLERK, "api"], stdout=json.dumps(refusal), stderr="Not allowed here\n", returncode=1
    )
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 6, run.result()  # noqa: PLR2004
    assert run.result()["step"] == "teardown-clerk-application"
    assert str(run.result()["message"]).endswith(": Not allowed")
    assert instance.aws.table == FakeTable(items=7)


def test_a_fork_and_a_zone_deleted_by_hand_still_let_every_step_run(tmp_path: Path) -> None:
    """D195 (2): what the owner removed counts as undone; the tokens and Clerk still go."""
    instance = whole_instance()
    instance.fork.gone = True
    instance.cloudflare.zones.clear()
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    assert run.steps() == ORDER
    assert WORKER not in instance.cloudflare.scripts
    assert instance.cloudflare.tokens == {}
    assert instance.clerk.applications == {}
    assert saved(tmp_path).stages == {}


def test_an_empty_table_needs_no_flag(tmp_path: Path) -> None:
    """The epic: the table goes when it holds no item, with no flag."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    assert teardown(tmp_path, instance).code == 0
    assert instance.aws.table is None


def test_a_teardown_run_again_once_done_is_a_guarded_no_op(tmp_path: Path) -> None:
    """D190 (2): the kept account lets a finished teardown run again, deleting nothing new."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    assert teardown(tmp_path, instance).code == 0
    instance.clock = FakeClock()
    run = teardown(tmp_path, instance)
    assert run.code == 0, run.result()
    all_gone(instance)


def test_a_saved_file_with_no_account_is_refused(tmp_path: Path) -> None:
    """D168: with no recorded account, the teardown deletes nothing."""
    instance = whole_instance(account_id=None)
    set_up(tmp_path, instance)
    run = teardown(tmp_path, instance)
    assert run.code == 3  # noqa: PLR2004
    assert "records no AWS account" in str(run.result()["message"])
    assert instance.aws.calls == []
    assert instance.runner.calls == []


def test_a_dry_run_reaches_no_provider_and_saves_nothing(tmp_path: Path) -> None:
    """`--dry-run teardown` prints each step's plan, and calls and changes nothing (D176)."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    before = saved_path(DOMAIN, tmp_path).read_text(encoding="utf-8")
    run = Run(tmp_path, instance, ["--output", "json", "--dry-run", "teardown", *FLAGS])
    assert run.code == 0
    assert [line for line in run.lines() if line.startswith("Plan for ")] == [
        f"Plan for {name}:" for name in ORDER
    ]
    assert_lines_capitalized("\n".join(run.lines()))
    assert instance.aws.calls == []
    assert instance.runner.calls == []
    assert instance.cloudflare.fake.requests == []
    assert saved_path(DOMAIN, tmp_path).read_text(encoding="utf-8") == before


# `status` (the epic's row for this story).


def test_status_after_a_teardown_finds_no_record_of_any_stage(tmp_path: Path) -> None:
    """Once torn down, `status --dry-run` names every stage, and the saved file holds none."""
    instance = whole_instance()
    set_up(tmp_path, instance)
    assert teardown(tmp_path, instance).code == 0
    run = Run(tmp_path, instance, ["--output", "json", "--dry-run", "status", *FLAGS])
    assert run.code == 0
    stages = run.result()["stages"]
    assert isinstance(stages, list)
    assert [each["name"] for each in stages] == list(STAGE_NAMES)
    assert all("holds no record" in str(each["detail"]) for each in stages)
