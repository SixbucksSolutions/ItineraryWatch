"""Tests of the search URLs `cdk synth` accepts for the checker (E0.4-T03-S01).

The cases are `fixtures/celebrity/search-urls.json`, the table the `celebrity` crate's
`tests/search_urls.rs` runs through the Rust adapter, so that the two cannot drift.
"""

import json
from pathlib import Path
from typing import Any

import pytest

from itinerarywatch_infra.searches import (
    CELEBRITY_CANONICAL_PREFIX,
    SearchUrlError,
    canonical_search,
)

CASES_FILE = Path(__file__).resolve().parents[2] / "fixtures" / "celebrity" / "search-urls.json"
CASES: list[dict[str, Any]] = json.loads(CASES_FILE.read_text(encoding="utf-8"))["cases"]
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)


def _synth_answer(case: dict[str, Any]) -> str | None:
    """What synth MUST answer: the adapter's, unless the case marks synth as the stricter side."""
    if case.get("synth") == "refused":
        return None
    answer: str | None = case["canonical"]
    return answer


@pytest.mark.parametrize("case", CASES, ids=[case["why"] for case in CASES])
def test_synth_answers_each_case_as_the_table_says(case: dict[str, Any]) -> None:
    """A URL synth accepts gets the adapter's canonical form; one it refuses raises."""
    expected = _synth_answer(case)
    if expected is None:
        with pytest.raises(SearchUrlError):
            canonical_search(case["url"])
    else:
        assert canonical_search(case["url"]) == expected


def test_the_table_is_wide_enough_to_trust() -> None:
    """The table holds many accepted and refused cases, and shows where synth is stricter."""
    accepted = [case for case in CASES if _synth_answer(case) is not None]
    refused = [case for case in CASES if case["canonical"] is None]
    stricter = [case for case in CASES if case.get("synth") == "refused"]
    assert len(accepted) >= 20  # noqa: PLR2004 - A floor, so that a truncated table fails.
    assert len(refused) >= 20  # noqa: PLR2004 - The same.
    assert stricter
    assert all(case["canonical"] is not None for case in stricter)
    assert {"synth"} >= {key for case in CASES for key in case} - {"url", "canonical", "why"}


def test_terrys_search_has_the_id_documents_give() -> None:
    """Terry's search's canonical form is the one docs/history-table.md hashes."""
    assert canonical_search(TERRY) == (
        f"{CELEBRITY_CANONICAL_PREFIX}nights:9~11,gte12|startDate:2028-01-01~2028-01-31"
        "|visiting:CARI"
    )


@pytest.mark.parametrize(
    ("url", "words"),
    [
        ("https://www.ncl.com/vacations?destinations=CARIBBEAN", "Norwegian has no adapter"),
        ("https://www.royalcaribbean.com/cruises?search=nights:7", "only Celebrity's"),
        ("https://www.celebritycruises.com/cruises?search=nights:7&country=GBR", "country"),
    ],
)
def test_a_refusal_says_why(url: str, words: str) -> None:
    """The sentence names what is wrong, for the person running synth."""
    with pytest.raises(SearchUrlError, match=words):
        canonical_search(url)
