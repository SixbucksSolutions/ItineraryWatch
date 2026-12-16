"""Tests of the saved file: `~/.itinerarywatch/<domain>.json` (D167, D168, E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. The file holds the owner's values, the account's
id and what each stage made, and never a secret.
"""

import json
import stat
import sys
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import UsageError
from itinerarywatch_setup.saved import SAVED_DIRECTORY_NAME, SavedState, saved_path
from tests.setup_rig import REQUIRED_FLAGS, TOKEN, invoke, make_rig, owner_values

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.stages import Context

# An account id that is plainly false (D92).
ACCOUNT_ID = "000000000000"
posix_only = pytest.mark.skipif(sys.platform == "win32", reason="File modes are POSIX's.")


def _state() -> SavedState:
    return SavedState(
        values=owner_values().to_json(),
        account_id=ACCOUNT_ID,
        stages={
            "aws": {"finished": True, "policy_versions": 3, "bucket": None, "note": "done"},
            "cloudflare": {"finished": False},
        },
    )


def test_the_saved_path_is_in_a_directory_of_the_homes_named_by_the_domain(tmp_path: Path) -> None:
    """docs/epics/v0.10.md: `~/.itinerarywatch/<domain>.json`."""
    assert SAVED_DIRECTORY_NAME == ".itinerarywatch"
    assert saved_path("example.com", tmp_path) == tmp_path / ".itinerarywatch" / "example.com.json"


def test_a_saved_state_is_read_back_as_it_was_written(tmp_path: Path) -> None:
    """Values, the account's id and each stage's record all round-trip."""
    path = saved_path("example.com", tmp_path)
    state = _state()
    state.save(path)
    assert SavedState.load(path) == state


def test_a_state_with_no_account_or_stages_round_trips(tmp_path: Path) -> None:
    """The first run saves the values before any account is recorded."""
    path = saved_path("example.com", tmp_path)
    state = SavedState(values=owner_values().to_json())
    state.save(path)
    loaded = SavedState.load(path)
    assert loaded == state
    assert loaded is not None
    assert loaded.account_id is None
    assert loaded.stages == {}


def test_saving_again_replaces_the_file(tmp_path: Path) -> None:
    """A later run's state is the file; no earlier one is left beside it."""
    path = saved_path("example.com", tmp_path)
    _state().save(path)
    later = SavedState(values=owner_values(check_time="10:00").to_json(), account_id=ACCOUNT_ID)
    later.save(path)
    assert SavedState.load(path) == later
    assert [entry.name for entry in path.parent.iterdir()] == ["example.com.json"]


def test_the_file_is_sorted_indented_json_with_a_final_newline(tmp_path: Path) -> None:
    """D167's file is the owner's, and a person reads it."""
    path = saved_path("example.com", tmp_path)
    _state().save(path)
    text = path.read_text(encoding="utf-8")
    assert text.endswith("\n")
    assert text == json.dumps(json.loads(text), sort_keys=True, indent=2) + "\n"


@posix_only
def test_the_file_is_the_owners_alone(tmp_path: Path) -> None:
    """Mode 0600 for the file and 0700 for its directory, where the system has modes."""
    path = saved_path("example.com", tmp_path)
    _state().save(path)
    assert stat.S_IMODE(path.stat().st_mode) == 0o600  # noqa: PLR2004 - The mode is the point.
    assert stat.S_IMODE(path.parent.stat().st_mode) == 0o700  # noqa: PLR2004 - Likewise.


def test_a_file_that_is_not_there_is_none(tmp_path: Path) -> None:
    """The first run has no saved file, which is not an error."""
    assert SavedState.load(saved_path("example.com", tmp_path)) is None


@pytest.mark.parametrize("text", ["", "{", "[]", "null", '"text"', "{}"])
def test_a_malformed_file_is_a_usage_error(tmp_path: Path, text: str) -> None:
    """A file that is not the command's own MUST stop it, and never be guessed at."""
    path = saved_path("example.com", tmp_path)
    path.parent.mkdir(parents=True)
    path.write_text(text, encoding="utf-8")
    with pytest.raises(UsageError):
        SavedState.load(path)


def test_a_run_stores_no_secret(tmp_path: Path) -> None:
    """D168: the Cloudflare token reaches the command by the environment and is never saved.

    A stage reads the token by calling Cloudflare's token verify (through the fake), so the token
    is in the run's hands; still no byte of the saved file, of what the command prints, in text
    or JSON, or of the file's directory names it.
    """

    def verify(context: Context) -> None:
        context.providers.cloudflare().get("/accounts/x/tokens/verify", step="cloudflare-token")
        context.record("cloudflare")["verified"] = True

    for output in ("text", "json"):
        home = tmp_path / output
        rig = make_rig(home, actions={"cloudflare": verify})
        rig.cloudflare.respond("GET", "/accounts/x/tokens/verify", {"status": "active"})
        assert invoke(rig, ["--output", output, "setup", *REQUIRED_FLAGS]) == 0
        (request,) = rig.cloudflare.requests
        assert request.authorization == f"Bearer {TOKEN}"
        saved = rig.saved_file().read_text(encoding="utf-8")
        assert TOKEN not in saved
        assert '"verified": true' in saved
        assert TOKEN not in rig.output()
        assert "token" not in " ".join(json.loads(saved)).lower()
        for path in (home / ".itinerarywatch").rglob("*"):
            assert TOKEN not in path.name
