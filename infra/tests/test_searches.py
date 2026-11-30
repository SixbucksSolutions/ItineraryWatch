"""Tests of the search URLs `cdk synth` accepts for the checker (E0.4-T03-S01, E0.5-T01-S02).

The cases are `fixtures/celebrity/search-urls.json` and `fixtures/norwegian/search-urls.json`, the
tables the `celebrity` and `norwegian` crates' `tests/search_urls.rs` run through the Rust
adapters, so that the two sides cannot drift.
"""

import json
from pathlib import Path
from typing import Any

import pytest

from itinerarywatch_infra.searches import (
    CELEBRITY_CANONICAL_PREFIX,
    NORWEGIAN_CANONICAL_PREFIX,
    SearchUrlError,
    canonical_search,
)

FIXTURES = Path(__file__).resolve().parents[2] / "fixtures"
CASES: list[dict[str, Any]] = json.loads(
    (FIXTURES / "celebrity" / "search-urls.json").read_text(encoding="utf-8")
)["cases"]
NORWEGIAN_CASES: list[dict[str, Any]] = json.loads(
    (FIXTURES / "norwegian" / "search-urls.json").read_text(encoding="utf-8")
)["cases"]
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)
TERRY_NORWEGIAN = (
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14"
    "&sort=duration_desc"
)
TERRY_NORWEGIAN_CANONICAL = "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14"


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


@pytest.mark.parametrize(
    "case",
    NORWEGIAN_CASES,
    ids=[f"{index}: {case['why']}" for index, case in enumerate(NORWEGIAN_CASES)],
)
def test_synth_answers_each_norwegian_case_as_the_table_says(case: dict[str, Any]) -> None:
    """A Norwegian URL synth accepts gets the adapter's canonical form; one it refuses raises."""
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


def test_the_norwegian_table_is_wide_enough_to_trust() -> None:
    """The Norwegian table holds many cases of each answer, and shows where synth is stricter."""
    accepted = [case for case in NORWEGIAN_CASES if _synth_answer(case) is not None]
    refused = [case for case in NORWEGIAN_CASES if case["canonical"] is None]
    stricter = [case for case in NORWEGIAN_CASES if case.get("synth") == "refused"]
    assert len(NORWEGIAN_CASES) >= 50  # noqa: PLR2004 - A floor, so that a truncated table fails.
    assert len(accepted) >= 20  # noqa: PLR2004 - The same.
    assert len(refused) >= 20  # noqa: PLR2004 - The same.
    assert stricter
    assert all(case["canonical"] is not None for case in stricter)
    keys = {key for case in NORWEGIAN_CASES for key in case}
    assert keys == {"url", "canonical", "why", "synth"}
    assert len({case["url"] for case in NORWEGIAN_CASES}) == len(NORWEGIAN_CASES)
    for case in NORWEGIAN_CASES:
        assert case["why"][0].isupper(), case["why"]
        assert case["canonical"] is None or case["canonical"].startswith(NORWEGIAN_CANONICAL_PREFIX)


def test_the_norwegian_table_holds_no_secret_looking_word() -> None:
    """The check `fixtures/norwegian/README.md` gives for a commit, run on the table."""
    text = (FIXTURES / "norwegian" / "search-urls.json").read_text(encoding="utf-8").lower()
    for word in ("key", "token", "cookie", "secret"):
        assert word not in text


def test_terrys_search_has_the_id_documents_give() -> None:
    """Terry's search's canonical form is the one docs/history-table.md hashes."""
    assert canonical_search(TERRY) == (
        f"{CELEBRITY_CANONICAL_PREFIX}nights:9~11,gte12|startDate:2028-01-01~2028-01-31"
        "|visiting:CARI"
    )


def test_terrys_norwegian_search_has_the_form_the_documents_give() -> None:
    """The sort is left out and the filters are in the form's fixed order, whatever the URL's."""
    assert canonical_search(TERRY_NORWEGIAN) == TERRY_NORWEGIAN_CANONICAL
    shuffled = (
        "https://www.ncl.com/vacations?durations=15,9-14&sort=duration_desc&dates=Jan-2028"
        "&utm_source=mail&destinations=CARIBBEAN#results"
    )
    assert canonical_search(shuffled) == TERRY_NORWEGIAN_CANONICAL


def test_a_norwegian_search_and_a_celebrity_search_never_share_a_form() -> None:
    """Each line's form starts with its own name, so that no two lines' searches collide."""
    assert canonical_search(TERRY).startswith("celebrity:")
    assert canonical_search(TERRY_NORWEGIAN).startswith("norwegian:")
    assert canonical_search(TERRY) != canonical_search(TERRY_NORWEGIAN)


@pytest.mark.parametrize(
    ("url", "words"),
    [
        ("https://www.royalcaribbean.com/cruises?search=nights:7", "only Celebrity's"),
        ("https://www.celebritycruises.com/cruises?search=nights:7&country=GBR", "country"),
    ],
)
def test_a_refusal_says_why(url: str, words: str) -> None:
    """The sentence names what is wrong, for the person running synth."""
    with pytest.raises(SearchUrlError, match=words):
        canonical_search(url)


NORWEGIAN_BASE = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15"


@pytest.mark.parametrize(
    ("url", "words"),
    [
        ("https://www.royalcaribbean.com/cruises?search=nights:7", "Norwegian's"),
        (NORWEGIAN_BASE.replace("https:", "http:"), "https"),
        (NORWEGIAN_BASE.replace("www.ncl.com", "ncl.com"), r"www\.ncl\.com"),
        (NORWEGIAN_BASE.replace("ncl.com", "ncl.com:8443"), "port"),
        (NORWEGIAN_BASE.replace("www.", "user:pass@www."), "user name"),
        (NORWEGIAN_BASE.replace("/vacations", "/vacations/"), "path"),
        (NORWEGIAN_BASE.replace("destinations=CARIBBEAN&", ""), "no `destinations`"),
        (NORWEGIAN_BASE.replace("dates=Jan-2028&", ""), "no `dates`"),
        (NORWEGIAN_BASE.replace("&durations=15", ""), "no `durations`"),
        (NORWEGIAN_BASE.replace("dates=Jan-2028", "dates="), "`dates` is empty"),
        (NORWEGIAN_BASE + "&dates=Feb-2028", "`dates` more than once"),
        (NORWEGIAN_BASE + "&sort=a&sort=b", "`sort` more than once"),
        (NORWEGIAN_BASE + "&ships=GEM", "`ships`"),
        (NORWEGIAN_BASE.replace("durations=15", "durations=10-14"), "duration"),
        (NORWEGIAN_BASE.replace("durations=15", "durations=15,"), "duration"),
        (NORWEGIAN_BASE + "&utm_source=%FF", "UTF-8"),
        (NORWEGIAN_BASE + "&x=y z", "percent-encoded"),
    ],
)
def test_a_norwegian_refusal_says_why(url: str, words: str) -> None:
    """The sentence names what is wrong, for the person running synth."""
    with pytest.raises(SearchUrlError, match=words) as refusal:
        canonical_search(url)
    sentence = str(refusal.value)
    assert sentence[0].isupper()
    assert sentence.endswith(".")


def test_a_norwegian_refusal_never_holds_a_whole_long_parameter_name() -> None:
    """A parameter's name is quoted in the sentence, cut short, so that a long one stays short."""
    name = "x" * 500
    with pytest.raises(SearchUrlError) as refusal:
        canonical_search(f"{NORWEGIAN_BASE}&{name}=1")
    assert len(str(refusal.value)) < 200  # noqa: PLR2004 - A sentence, not the whole name.


def test_a_tracking_parameter_is_never_a_reason_to_refuse_a_norwegian_search() -> None:
    """A tracking parameter, in any case, of any value and any number, changes no answer."""
    base = canonical_search(NORWEGIAN_BASE)
    for extra in (
        "utm_source=a",
        "UTM_Campaign=a&utm_campaign=b",
        "gclid=",
        "FBCLID",
        "%75tm_x=1",
        "msclkid=1&MSCLKID=2",
    ):
        assert canonical_search(f"{NORWEGIAN_BASE}&{extra}") == base
    assert base == "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15"
