"""Tests of the values a finished stage locks, and of where the domain comes from.

RFC 2119 keywords; the capitals are load-bearing (D167, E0.10-T01-S01). The domain names the
saved file, so it MUST come from a flag or from `--values`; and `domain`, `aws_region`,
`bootstrap_qualifier`, `api_subdomain` and `web_worker_name` name what a finished stage made, so
a run MUST NOT change one of them after that, or a stage would look for resources that are not
there.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stages import STAGE_NAMES
from itinerarywatch_setup.values import LOCKED_KEYS, check_locked
from tests.setup_rig import (
    DOMAIN,
    REQUIRED_FLAGS,
    Rig,
    assert_lines_capitalized,
    invoke,
    make_rig,
    owner_values,
)

if TYPE_CHECKING:
    from pathlib import Path

Stages = dict[str, dict[str, str | int | bool | None]]

# A different value for each locked key, valid for it.
OTHER = {
    "domain": "example.org",
    "aws_region": "eu-west-2",
    "bootstrap_qualifier": "other",
    "api_subdomain": "gateway",
    "web_worker_name": "another-worker",
}
FLAG = {
    "aws_region": "--aws-region",
    "bootstrap_qualifier": "--bootstrap-qualifier",
    "api_subdomain": "--api-subdomain",
    "web_worker_name": "--web-worker-name",
}
# The required flags but the region, which a test gives itself.
WITHOUT_REGION = REQUIRED_FLAGS[:4]
AFTER_CHECK = list(STAGE_NAMES[1:])
FINISHED: Stages = {"aws": {"finished": True}}
NOT_FINISHED: list[Stages] = [{}, {"aws": {"finished": False}}, {"aws": {"bucket": "none"}}]


def _saved(stages: Stages) -> SavedState:
    return SavedState(values=owner_values().to_json(), account_id="000000000000", stages=stages)


def _save(rig: Rig, stages: Stages) -> None:
    _saved(stages).save(saved_path(DOMAIN, rig.home))


def test_the_locked_keys_are_those_a_stage_names_a_resource_by() -> None:
    """The architect's rule: five keys are locked, and none of the others."""
    assert LOCKED_KEYS == (
        "domain",
        "aws_region",
        "bootstrap_qualifier",
        "api_subdomain",
        "web_worker_name",
    )


@pytest.mark.parametrize("key", LOCKED_KEYS)
def test_a_changed_locked_value_is_refused_once_a_stage_has_finished(key: str) -> None:
    """`check_locked` refuses with exit 3, naming the key in snake case."""
    values = owner_values(**{key: OTHER[key]})
    with pytest.raises(CheckRefused) as stop:
        check_locked(values, _saved(FINISHED))
    assert stop.value.code == ExitCode.REFUSED
    assert key in str(stop.value)
    assert str(stop.value)[0].isupper()


@pytest.mark.parametrize("key", LOCKED_KEYS)
@pytest.mark.parametrize("stages", NOT_FINISHED)
def test_a_changed_locked_value_is_fine_while_no_stage_has_finished(
    key: str, stages: Stages
) -> None:
    """Nothing is named by it yet, so the owner MAY still change their mind."""
    check_locked(owner_values(**{key: OTHER[key]}), _saved(stages))


def test_an_unchanged_value_is_fine_after_a_stage_has_finished() -> None:
    """A run that gives the same values again is the run `setup` is idempotent for."""
    check_locked(owner_values(), _saved(FINISHED))


@pytest.mark.parametrize("key", ["check_time", "sender_name", "admin_email", "aws_profile"])
def test_a_value_that_is_not_locked_may_change_after_a_stage_has_finished(key: str) -> None:
    """The check time, the sender's name, the address and the profile name no resource."""
    changes = {
        "check_time": "10:00",
        "sender_name": "news",
        "admin_email": "other@example.com",
        "aws_profile": "other-profile",
    }
    check_locked(owner_values(**{key: changes[key]}), _saved(FINISHED))


def test_any_finished_stage_locks_the_values() -> None:
    """One finished stage among unfinished ones is enough."""
    stages: Stages = {"cloudflare": {"finished": False}, "github": {"finished": True}}
    with pytest.raises(CheckRefused, match="aws_region"):
        check_locked(owner_values(aws_region="eu-west-2"), _saved(stages))


@pytest.mark.parametrize("key", FLAG)
@pytest.mark.parametrize("command", ["setup", "teardown"])
@pytest.mark.parametrize("extra", [[], ["--dry-run"]], ids=["run", "dry-run"])
def test_setup_and_teardown_refuse_a_changed_locked_value_even_as_a_dry_run(
    tmp_path: Path, key: str, command: str, extra: list[str]
) -> None:
    """Through the command: exit 3 naming the key, before any stage or step runs."""
    rig = make_rig(tmp_path)
    _save(rig, FINISHED)
    before = rig.saved_file().read_text(encoding="utf-8")
    assert invoke(rig, [command, *REQUIRED_FLAGS, FLAG[key], OTHER[key], *extra]) == 3  # noqa: PLR2004
    assert key in rig.output()
    assert_lines_capitalized(rig.output())
    assert rig.ran() == []
    assert rig.steps_run() == []
    assert rig.saved_file().read_text(encoding="utf-8") == before


def test_the_refusal_is_one_json_object_with_the_refused_outcome(tmp_path: Path) -> None:
    """In JSON mode the exit is still 3 and the object says `refused`."""
    rig = make_rig(tmp_path)
    _save(rig, FINISHED)
    assert (
        invoke(rig, ["--output", "json", "setup", *WITHOUT_REGION, "--aws-region", "eu-west-2"])
        == ExitCode.REFUSED
    )
    result = rig.result()
    assert result["outcome"] == "refused"
    assert "aws_region" in str(result["message"])


@pytest.mark.parametrize("stages", NOT_FINISHED)
def test_setup_accepts_a_changed_locked_value_while_no_stage_has_finished(
    tmp_path: Path, stages: Stages
) -> None:
    """With nothing finished, the run goes on and saves the new value."""
    rig = make_rig(tmp_path)
    _save(rig, stages)
    assert invoke(rig, ["setup", *WITHOUT_REGION, "--aws-region", "eu-west-2"]) == 0
    saved = rig.saved()
    assert saved is not None
    assert saved.values["aws_region"] == "eu-west-2"


@pytest.mark.parametrize("command", ["setup", "teardown"])
def test_a_value_that_is_not_locked_may_change_through_the_command(
    tmp_path: Path, command: str
) -> None:
    """The check time and the sender's name change freely, and the new ones are saved."""
    rig = make_rig(tmp_path)
    _save(rig, FINISHED)
    argv = [command, *REQUIRED_FLAGS, "--check-time", "10:00", "--sender-name", "news"]
    assert invoke(rig, argv) == 0
    saved = rig.saved()
    assert saved is not None
    assert saved.values["check_time"] == "10:00"
    assert saved.values["sender_name"] == "news"
    assert saved.stages["aws"]["finished"] is True


# The domain comes from a flag or `--values`, never from the saved file alone.


def _save_domains(rig: Rig, *domains: str) -> None:
    for domain in domains:
        SavedState(values=owner_values(domain=domain).to_json()).save(saved_path(domain, rig.home))


@pytest.mark.parametrize("command", ["setup", "status", "teardown", "values"])
def test_no_domain_is_a_usage_error_that_lists_the_saved_domains(
    tmp_path: Path, command: str
) -> None:
    """With neither a flag nor `--values` giving it, exit 2, naming the saved files' domains."""
    rig = make_rig(tmp_path)
    _save_domains(rig, "example.com", "example.org")
    argv = [command, "--admin-email", "admin@example.com", "--aws-region", "eu-west-1"]
    assert invoke(rig, argv) == 2  # noqa: PLR2004
    assert "example.com" in rig.output()
    assert "example.org" in rig.output()
    assert "--domain" in rig.output()
    assert_lines_capitalized(rig.output())
    assert rig.ran() == []


def test_no_domain_and_no_saved_file_says_there_is_none(tmp_path: Path) -> None:
    """The message says there are no saved files, rather than listing nothing."""
    rig = make_rig(tmp_path)
    assert invoke(rig, ["setup"]) == 2  # noqa: PLR2004
    text = rig.output().lower()
    assert "--domain" in text
    assert any(words in text for words in ("none", "no saved", "no values"))


def test_no_domain_in_json_mode_names_the_saved_domains_in_the_message(tmp_path: Path) -> None:
    """The one JSON object has the usage outcome, and the message the domains."""
    rig = make_rig(tmp_path)
    _save_domains(rig, "example.com")
    assert invoke(rig, ["--output", "json", "setup"]) == 2  # noqa: PLR2004
    result = rig.result()
    assert result["outcome"] == "usage"
    assert "example.com" in str(result["message"])


def test_a_domain_in_the_saved_file_alone_is_not_a_domain_given(tmp_path: Path) -> None:
    """A saved file exists for the one domain, and a run that does not name it still stops."""
    rig = make_rig(tmp_path)
    _save_domains(rig, "example.com")
    assert invoke(rig, ["setup"]) == 2  # noqa: PLR2004
    assert rig.ran() == []


def test_a_domain_from_the_values_file_finds_the_saved_file(tmp_path: Path) -> None:
    """`--values` gives the domain, and the saved file for it fills in the other required keys."""
    rig = make_rig(tmp_path / "home")
    _save_domains(rig, "example.com")
    path = tmp_path / "values.json"
    path.write_text(json.dumps({"domain": "example.com"}), encoding="utf-8")
    assert invoke(rig, ["setup", "--values", str(path)]) == 0
    assert rig.ran() == AFTER_CHECK
    saved = rig.saved()
    assert saved is not None
    assert saved.values["admin_email"] == "admin@example.com"
    assert saved.values["aws_region"] == "eu-west-1"


def test_a_domain_flag_finds_the_saved_file(tmp_path: Path) -> None:
    """`--domain` alone is enough when the saved file for it holds the rest."""
    rig = make_rig(tmp_path)
    _save_domains(rig, "example.com")
    assert invoke(rig, ["values", "--domain", "example.com"]) == 0
    printed = json.loads(rig.stdout.getvalue())
    assert printed["admin_email"] == "admin@example.com"
    assert printed["aws_region"] == "eu-west-1"
