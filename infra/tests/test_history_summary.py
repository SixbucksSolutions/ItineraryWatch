"""Tests of `scripts/history_summary.py`, the job summaries' renderer (E0.4-T03-S02, E0.4-T04-S01).

They render two answers the crates pin, so that the renderer and the functions' JSON cannot drift
without a test failing: `data/rehearsal-step-4.json`, which `crates/rehearsal-lambda` writes from
steps 1 to 4 run in order, with its two searches' outcomes (E0.6-T01-S04), and
`data/checker-answer.json`, which `crates/checker-lambda` writes:
six searches, one for each outcome the checker's JSON has (a read with three changes, a failed
read, `already_checked`, `not_after_last_success`, `error`, and a Norwegian failed read with its
responses' cache values, E0.5-T03-S01). An invocation's answer holds one search; the renderer is
tested on every kind at once. And `data/notifier-answer.json`, which `crates/notifier-lambda`
writes (E0.6-T03-S01): day 4's run after day 3's, with a sent summary whose second send failed, a
watch that is `failures_only`, a search `recovered` and one `started_failing`, and the admins'
email of two alerts to two admins, the second of whose sends failed, beside one entry skipped
(E0.9-T02-S02).
"""

import copy
import importlib.util
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

if TYPE_CHECKING:
    from types import ModuleType

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "history_summary.py"
ANSWER = Path(__file__).resolve().parent / "data" / "rehearsal-step-4.json"
CHECKER_ANSWER = Path(__file__).resolve().parent / "data" / "checker-answer.json"
NOTIFIER_ANSWER = Path(__file__).resolve().parent / "data" / "notifier-answer.json"


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("history_summary", SCRIPT)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


summary = _load()


def _answer() -> dict[str, Any]:
    answer = json.loads(ANSWER.read_text(encoding="utf-8"))
    assert isinstance(answer, dict)
    return answer


def _rehearsal(answer: dict[str, Any]) -> str:
    return "\n".join(summary.rehearsal(answer))


def _history(answer: object) -> str:
    return "\n".join(summary.history(answer))


def _checker_answer() -> dict[str, Any]:
    answer = json.loads(CHECKER_ANSWER.read_text(encoding="utf-8"))
    assert isinstance(answer, dict)
    return answer


def _section(text: str, number: int) -> str:
    """The checker summary's section for its search `number`, counted from 1."""
    return text.split("\n### Search: ")[number]


def _check(answer: object) -> str:
    return "\n".join(summary.check(answer))


# D67's formats.


@pytest.mark.parametrize(
    ("hour", "minute", "text"),
    [
        (0, 0, "12:00am"),
        (1, 34, "1:34am"),
        (11, 59, "11:59am"),
        (12, 0, "12:00pm"),
        (12, 56, "12:56pm"),
        (13, 5, "1:05pm"),
        (23, 0, "11:00pm"),
    ],
)
def test_a_time_is_h_mm_and_am_or_pm(hour: int, minute: int, text: str) -> None:
    """No leading zero, no space, and 12 for noon and midnight (D67)."""
    assert summary.clock(hour, minute) == text


def test_an_instant_is_a_date_and_a_time_in_utc_with_no_t() -> None:
    """Whole seconds since the epoch, as `2026-12-01 10:00am UTC`."""
    assert summary.instant(1_796_119_200) == "2026-12-01 10:00am UTC"
    assert summary.instant(1_796_083_200) == "2026-12-01 12:00am UTC"
    assert summary.instant(None) == "None"
    assert summary.instant(True) == "None"  # noqa: FBT003 - a bool is not an instant.


def test_a_stops_time_is_local_with_no_zone() -> None:
    """A stop's `HH:MM` is the port's local time (D57), shown as `11:00pm`."""
    assert summary.local_time("23:00") == "11:00pm"
    assert summary.local_time("08:00") == "8:00am"
    assert summary.local_time(None) == "not listed"
    assert summary.local_time("8 pm") == "8 pm"


def test_no_date_or_time_in_a_summary_uses_a_t_or_a_leading_zero() -> None:
    """Every rendered time matches D67, and no ISO 8601 `T` reaches the summary."""
    text = _rehearsal(_answer()) + _history(_answer()["history"]) + _check(_checker_answer())
    assert not re.search(r"\d{4}-\d{2}-\d{2}T", text)
    assert not re.search(r"\b0\d:\d\d", text)
    times = re.findall(r"\b\d{1,2}:\d\d[a-z]*", text)
    assert "11:00pm" in times, "The pattern finds a time the summary is known to hold"
    assert all(re.fullmatch(r"([1-9]|1[0-2]):[0-5]\d(am|pm)", time) for time in times), times
    assert "2026-12-03 10:00am UTC" in text
    assert "2026-12-04 10:15am UTC" in text, "Norwegian's read, 15 minutes after Celebrity's"


def test_a_cell_never_breaks_its_table() -> None:
    """A `|` is escaped, a line break is a space, and a backtick in code is a quote."""
    assert summary.cell("a|b\nc") == "a\\|b c"
    assert summary.code("a`b") == "`a'b`"
    assert summary.cell(None) == "None"


@pytest.mark.parametrize(
    ("text", "ended"),
    [
        ("Read, 6 sailings", "Read, 6 sailings."),
        ("Failed: priced in CAD.", "Failed: priced in CAD."),
        ("Is it?", "Is it?"),
    ],
)
def test_a_sentence_ends_with_one_full_stop(text: str, ended: str) -> None:
    """A failure's detail brings its own full stop, and none is added after it."""
    assert summary.sentence(text) == ended


# The rehearsal's summary, from step 4's real answer.


def test_the_rehearsal_shows_the_step_its_day_and_each_searchs_outcome() -> None:
    """Step 4: its simulated day, no emptying, and a read and no change on each search."""
    text = _rehearsal(_answer())
    assert text.startswith("## Rehearsal step 4\n")
    assert "- Simulated day: 2026-12-04" in text
    assert "- Emptied first: no, only step 1 empties the rehearsal's table" in text
    assert "- Searches checked: 2" in text
    celebrity, norwegian = text.split("### This step's check of search ")[1:]
    assert celebrity.startswith("1: https://www.celebritycruises.com/cruises?search=")
    assert "- Outcome: checked. Read, 6 sailings." in celebrity
    assert "- Read at: 2026-12-04 10:00am UTC" in celebrity
    assert "- Requests: 1, each made to the rehearsal's own responses, none to a cruise line" in (
        celebrity
    )
    assert "- Changes reported: 0" in celebrity
    assert "cache values" not in celebrity.split("### The rehearsal")[0]
    assert norwegian.startswith("2: https://www.ncl.com/vacations?destinations=CARIBBEAN")
    assert "- Outcome: checked. Read, 1 sailing." in norwegian
    assert "- Read at: 2026-12-04 10:15am UTC" in norwegian
    assert "- Requests: 3, each made to the rehearsal's own responses, none to a cruise line" in (
        norwegian
    )
    assert "- Changes reported: 0" in norwegian


def test_a_norwegian_outcome_shows_its_responses_cache_values() -> None:
    """The Norwegian search shows each response's cache values, as the checker's summary does."""
    text = _rehearsal(_answer())
    section = text.split("#### Its responses' cache values\n", 1)[1].split("###", 1)[0]
    assert "- Sailings dropped for departing outside the search's months: 0" in section
    assert "| 1 | `https://www.ncl.com/api/v2/vacations/search?" in section
    assert "| HIT | None |" in section
    assert "JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028` | REVALIDATE | None |" in section
    assert "package/27216624` | REVALIDATE | None |" in section
    assert text.count("#### Its responses' cache values") == 1, "Celebrity has none"


def test_the_history_shows_each_check_with_its_result() -> None:
    """Four checks of each search, Celebrity's step 3 failed with its reason and detail."""
    text = _rehearsal(_answer())
    assert "| 2026-12-01 | 2026-12-01 10:00am UTC | 1 | Read, 6 sailings |" in text
    assert "| 2026-12-03 | 2026-12-03 10:00am UTC | 1 | Failed, reason `other_market`: " in text
    assert "| 2026-12-01 | 2026-12-01 10:15am UTC | 3 | Read, 1 sailing |" in text
    assert "| 2026-12-03 | 2026-12-03 10:15am UTC | 3 | Read, 1 sailing |" in text


def test_the_history_shows_norwegians_listing_and_its_one_change() -> None:
    """Joy's sailing is listed throughout, and step 3's change takes it from version 1 to 2."""
    text = _rehearsal(_answer())
    assert "| Norwegian Joy, departing 2028-01-31 | Yes | 2026-12-01 | 2026-12-04 | 2 |" in text
    assert "| 2026-12-03 | Norwegian Joy, departing 2028-01-31 | `changed` | 1 | 2 |" in text


def test_norwegians_versions_differ_in_oranjestads_departure() -> None:
    """Step 3 moves Oranjestad's departure from 8:00pm to 10:00pm, the line's local time."""
    text = _rehearsal(_answer())
    section = text.split("#### Norwegian Joy, departing 2028-01-31\n", 1)[1]
    first, second = section.split("##### Version 2", 1)
    assert "Oranjestad, Aruba, arrival 11:00am, departure 8:00pm" in first
    assert "Oranjestad, Aruba, arrival 11:00am, departure 10:00pm" in second
    assert "- First read: 2026-12-03 10:15am UTC" in second
    assert "- Last read: 2026-12-04 10:15am UTC" in second


def test_the_history_shows_each_listing() -> None:
    """The removed sailing is listed no longer, the new one from step 2, the changed at 2."""
    text = _rehearsal(_answer())
    assert "| Celebrity Eclipse, departing 2028-01-05 | No | 2026-12-01 | 2026-12-01 | 1 |" in text
    assert "| Celebrity Eclipse, departing 2028-01-08 | Yes | 2026-12-02 | 2026-12-04 | 1 |" in text
    assert "| Celebrity Eclipse, departing 2028-01-17 | Yes | 2026-12-01 | 2026-12-04 | 2 |" in text


def test_the_history_shows_step_2s_three_changes() -> None:
    """One removed, one new and one changed, each with its versions before and after."""
    text = _rehearsal(_answer())
    assert "| 2026-12-02 | Celebrity Eclipse, departing 2028-01-05 | `removed` | 1 | None |" in text
    assert "| 2026-12-02 | Celebrity Eclipse, departing 2028-01-08 | `new` | None | 1 |" in text
    assert "| 2026-12-02 | Celebrity Eclipse, departing 2028-01-17 | `changed` | 1 | 2 |" in text


def test_each_sailings_versions_show_their_days_and_stops() -> None:
    """The changed sailing's two versions differ in Oranjestad's departure."""
    text = _rehearsal(_answer())
    section = text.split("#### Celebrity Eclipse, departing 2028-01-17\n", 1)[1]
    first, second = section.split("##### Version 2", 1)
    second = second.split("\n#### ", 1)[0]
    assert "Oranjestad, Aruba, arrival 8:00am, departure 11:00pm" in first
    assert "Oranjestad, Aruba, arrival 8:00am, departure 10:00pm" in second
    assert "- First read: 2026-12-02 10:00am UTC" in second
    assert "- Last read: 2026-12-04 10:00am UTC" in second
    assert "| Day | Date | Stops |" in first
    # 7 Celebrity sailings, one changed, and Norwegian's one sailing, changed.
    assert text.count("##### Version ") == 10  # noqa: PLR2004 - 8 sailings, two changed.


@pytest.mark.parametrize(
    ("search", "line"),
    [
        (
            {"outcome": "already_checked"},
            (
                "- Outcome: already checked. The step's day already has a check, so nothing was"
                " fetched or written."
            ),
        ),
        (
            {"outcome": "not_after_last_success", "lastSuccess": "2026-12-04"},
            (
                "- Outcome: not after the last successful check, on 2026-12-04, so nothing was"
                " fetched or written."
            ),
        ),
        (
            {"outcome": "error", "kind": "store", "error": "The store failed: x|y"},
            "- Outcome: error `store`. The store failed: x\\|y.",
        ),
    ],
)
def test_a_refused_or_failed_step_says_so(search: dict[str, Any], line: str) -> None:
    """Each outcome the checker's JSON has is a sentence, and the history still follows."""
    answer = _answer()
    answer["outcomes"] = [{"searchUrl": "u", "searchId": "i", **search}]
    text = _rehearsal(answer)
    assert line in text
    assert "- Searches checked: 1" in text
    assert "This step's changes" not in text
    assert "### The rehearsal searches' history after the step" in text


def test_each_search_is_refused_or_checked_for_itself() -> None:
    """Celebrity's can be refused and Norwegian's read, each with its own outcome sentence."""
    answer = _answer()
    answer["outcomes"][0] = {"searchUrl": "u", "searchId": "i", "outcome": "already_checked"}
    text = _rehearsal(answer)
    first, second = text.split("### This step's check of search ")[1:]
    assert "- Outcome: already checked." in first
    assert "- Outcome: checked. Read, 1 sailing." in second


def test_a_step_that_checked_no_search_says_so() -> None:
    """An empty list is said, not left blank."""
    answer = _answer()
    answer["outcomes"] = []
    text = _rehearsal(answer)
    assert "- Searches checked: 0" in text
    assert "No search was checked." in text


def test_step_1_says_what_it_emptied_and_a_steps_changes_are_tabled() -> None:
    """Step 1's count, and a step's own changes in their table."""
    answer = _answer()
    answer["emptied"] = 23
    answer["outcomes"][0]["changes"] = copy.deepcopy(answer["history"]["searches"][0]["changes"])
    answer["outcomes"][1]["changes"] = copy.deepcopy(answer["history"]["searches"][1]["changes"])
    text = _rehearsal(answer)
    assert "- Emptied first: 23 items deleted from the rehearsal's table" in text
    celebrity, norwegian = text.split("#### This step's changes\n")[1:]
    celebrity = celebrity.split("###", 1)[0]
    assert celebrity.count("| 2026-12-02 |") == 3  # noqa: PLR2004 - step 2's three.
    norwegian = norwegian.split("#### Its responses", 1)[0]
    assert norwegian.count("| 2026-12-03 | Norwegian Joy,") == 1


# The history function's summary.


def test_the_history_shows_every_search_and_every_sailing() -> None:
    """The history function's answer is the rehearsal's `history`, in the same shape."""
    history = _answer()["history"]
    text = _history(history)
    assert text.startswith("## History\n")
    assert "### Search: https://www.celebritycruises.com/cruises?search=" in text
    assert "### Search: https://www.ncl.com/vacations?destinations=CARIBBEAN" in text
    assert text.count("#### Celebrity ") == 7  # noqa: PLR2004 - 7 sailings.
    assert text.count("#### Norwegian ") == 1


def test_an_empty_history_says_so() -> None:
    """No searches and no sailings are said, not left blank."""
    text = _history({"searches": [], "sailings": []})
    assert "No search is configured." in text
    assert "No sailings." in text


# The checker's summary.


def test_the_check_shows_the_day_the_search_id_and_every_search() -> None:
    """The UTC day and the search's id, then the searches in the order the checker answered."""
    text = _check(_checker_answer())
    search_id = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4"
    assert text.startswith(f"## Check run: search `{search_id}`\n")
    assert "- UTC day checked: 2026-12-01" in text
    assert "Search index" not in text
    assert "- Searches: 6" in text
    assert text.count("\n### Search: ") == 6  # noqa: PLR2004 - one for each outcome.
    assert _section(text, 1).startswith("https://www.celebritycruises.com/cruises?search=")
    assert "- Search id: `3068bd77" in _section(text, 1)
    assert _section(text, 5).startswith(
        "https://www.celebritycruises.com/cruises?search=nights:9\\|visiting:CARI"
    )


def test_a_read_shows_its_count_its_time_and_its_changes() -> None:
    """The first search: a read of 6 sailings, when, its requests, and its three changes."""
    section = _section(_check(_checker_answer()), 1)
    assert "- Outcome: checked. Read, 6 sailings.\n" in section
    assert "- Read at: 2026-12-01 10:00am UTC" in section
    assert "- Requests: 1" in section
    assert "- Changes reported: 3" in section
    assert (
        "| 2026-12-01 | Celebrity Eclipse, departing 2028-01-05 | `removed` | 1 | None |" in section
    )
    assert "| 2026-12-01 | Celebrity Eclipse, departing 2028-01-08 | `new` | None | 1 |" in section
    assert "| 2026-12-01 | Celebrity Eclipse, departing 2028-01-17 | `changed` | 1 | 2 |" in section


def test_a_failed_read_shows_its_reason_and_detail() -> None:
    """The second search: a failed read is a check (D9), with its reason and detail, no change."""
    section = _section(_check(_checker_answer()), 2)
    assert (
        "- Outcome: checked. Failed, reason `other_market`: The sailings read are priced in CAD,"
        " not only USD.\n"
    ) in section
    assert "- Read at: 2026-12-01 10:00am UTC" in section
    assert "- Changes reported: 0" in section
    assert "#### Its changes\n\nNo changes." in section


@pytest.mark.parametrize(
    ("number", "line"),
    [
        (
            3,
            (
                "- Outcome: already checked. The search already has a check for 2026-12-01, the"
                " UTC day, so no request was made and no check was written."
            ),
        ),
        (
            4,
            (
                "- Outcome: not after the last successful check, on 2026-12-02, so no request was"
                " made and no check was written."
            ),
        ),
        (5, "- Outcome: error `store`. The store failed: DynamoDB failed: throttled."),
    ],
)
def test_a_refused_or_failed_check_says_so(number: int, line: str) -> None:
    """Each refusal and the error is a sentence, with no read and no changes table."""
    section = _section(_check(_checker_answer()), number)
    assert f"{line}\n" in section
    assert "- Read at:" not in section
    assert "#### Its changes" not in section


def test_a_norwegian_read_shows_each_responses_cache_values() -> None:
    """The sixth search: Norwegian's, with its dropped sailings and a row a response (D90)."""
    section = _section(_check(_checker_answer()), 6)
    assert section.startswith("https://www.ncl.com/vacations?destinations=CARIBBEAN")
    assert "- Outcome: checked. Failed, reason `unreachable`:" in section
    assert "#### Its responses' cache values" in section
    assert "- Sailings dropped for departing outside the search's months: 2" in section
    assert "| Response | URL | cdn-cache | x-envoy-upstream-service-time |" in section
    assert (
        "| 1 | `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028"
        "&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24"
        "&offset=0` | HIT | 156 |"
    ) in section
    assert (
        "| 2 | `https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624`"
        " | None | None |"
    ) in section


def test_a_celebrity_search_shows_no_cache_values() -> None:
    """Only a Norwegian read reports them, so no Celebrity section has the table."""
    text = _check(_checker_answer())
    for number in range(1, 6):
        assert "cache values" not in _section(text, number)


def test_a_norwegian_read_with_no_response_says_so() -> None:
    """A read whose first request got no response has an empty list, which is said."""
    answer = _checker_answer()
    norwegian = answer["searches"][5]
    norwegian["responses"] = []
    norwegian["droppedOutsideMonths"] = 0
    section = _section(_check(answer), 6)
    assert "No response came back." in section
    assert "| Response |" not in section


def test_an_answer_with_no_search_id_is_still_shown() -> None:
    """An answer with no `searchId`: the heading names no search."""
    answer = _checker_answer()
    del answer["searchId"]
    text = _check(answer)
    assert text.startswith("## Check run\n")


def test_an_errors_sentence_is_kept_safe_and_ends_with_one_full_stop() -> None:
    """A `|` in the sentence is escaped, and a sentence's own full stop is not doubled."""
    answer = {
        "day": "2026-12-01",
        "searches": [
            {"searchUrl": "u", "searchId": "i", "outcome": "error", "kind": "k", "error": "x|y."}
        ],
    }
    assert "- Outcome: error `k`. x\\|y.\n" in _check(answer) + "\n"


def test_each_search_is_shown_in_order() -> None:
    """Two searches, each under its own heading, in the order the checker answered."""
    answer = _checker_answer()
    answer["searches"] = answer["searches"][:1]
    answer["searches"].append(
        {"searchUrl": "second", "searchId": "i", "outcome": "already_checked"}
    )
    text = _check(answer)
    assert "- Searches: 2" in text
    assert text.index("### Search: https://") < text.index("### Search: second")


def test_no_search_checked_says_so() -> None:
    """An empty list is said, not left blank."""
    text = _check({"day": "2026-12-04", "searches": []})
    assert "- Searches: 0" in text
    assert "No search was checked." in text


@pytest.mark.parametrize(
    ("answer", "message"),
    [
        ([], "The answer's answer is not an object."),
        ({"searches": []}, "The answer has no day."),
        ({"day": "2026-12-04", "searches": {}}, "The answer's searches is not a list."),
        ({"day": "2026-12-04", "searches": ["x"]}, "The answer's search is not an object."),
        (
            {"day": "2026-12-04", "searches": [{"outcome": "skipped"}]},
            "A search's outcome is not one the summary knows.",
        ),
        (
            {
                "day": "2026-12-04",
                "searches": [{"outcome": "already_checked", "responses": {}}],
            },
            "The answer's search's responses is not a list.",
        ),
        (
            {
                "day": "2026-12-04",
                "searches": [{"outcome": "already_checked", "responses": ["x"]}],
            },
            "The answer's response is not an object.",
        ),
        (
            {"day": "2026-12-04", "searches": [{"outcome": "checked", "changes": []}]},
            "The answer's search's check is not an object.",
        ),
    ],
)
def test_an_answer_that_is_not_the_checkers_is_refused(answer: object, message: str) -> None:
    """The workflow fails on these, rather than show a summary that is not the checker's."""
    with pytest.raises(summary.ShapeError, match=re.escape(message)):
        summary.check(answer)


# The notifier's answer (E0.6-T03-S01).


def _notifier_answer() -> dict[str, Any]:
    answer = json.loads(NOTIFIER_ANSWER.read_text(encoding="utf-8"))
    assert isinstance(answer, dict)
    return answer


def _summary(answer: object) -> str:
    return "\n".join(summary.notifier_summary(answer))


def _rows(text: str, heading: str) -> list[str]:
    """The table rows under `heading`, its header and its rule left out."""
    section = text.split(f"\n{heading}\n")[1].split("\n### ", maxsplit=1)[0]
    rows = [line for line in section.splitlines() if line.startswith("| ")]
    return rows[1:]


def test_the_summary_shows_the_day_the_run_and_the_counts() -> None:
    """The UTC day decided, the day's run, two watches, two searches, and what failed."""
    text = _summary(_notifier_answer())
    assert text.startswith("## Summary run\n")
    assert "- UTC day decided: 2026-12-04" in text
    assert "- Run: the day's run" in text
    assert "- Watches: 2" in text
    assert "- Searches decided for the admins' alert: 2" in text
    assert (
        "- Result: something failed. Watch 1's send to recipient 2 failed."
        " The admins' email to admin 2 failed." in text
    )


def test_each_watch_shows_its_decision_subject_and_sends_by_position() -> None:
    """A sent watch with one failed send, then a failures-only one, in the answer's order."""
    rows = _rows(_summary(_notifier_answer()), "### Watches")
    assert rows == [
        (
            "| 1 | `family` | Sent | No | `ItineraryWatch: Caribbean 2028: 1 change on 2026-12-04`"
            " | Recipient 1: sent<br>Recipient 2: failed | None |"
        ),
        (
            "| 2 | `solo` | Failures only: no change, some search not checked, nothing sent | No"
            " | None | None | None |"
        ),
    ]


def _send_failed(answer: dict[str, Any]) -> dict[str, Any]:
    """`answer` with its first watch's every send failed, as `send_failed` records it (D103)."""
    failed = copy.deepcopy(answer)
    watch = failed["watches"][0]
    watch["outcome"] = "send_failed"
    watch["sends"] = [
        {"recipient": 1, "ok": False, "error": "Email address is not verified: <address>"},
    ]
    return failed


def test_a_watch_whose_every_send_failed_is_send_failed_and_shows_no_address() -> None:
    """`send_failed` is a watch outcome with its own words, its sends by position, no text."""
    answer = _send_failed(_notifier_answer())
    text = _summary(answer)
    assert _rows(text, "### Watches")[0] == (
        "| 1 | `family` | Send failed: every send failed, so nothing reached anyone | No"
        " | `ItineraryWatch: Caribbean 2028: 1 change on 2026-12-04`"
        " | Recipient 1: failed | None |"
    )
    assert "- Result: something failed. Watch 1's send to recipient 1 failed." in text
    assert "@" not in text
    assert "example.com" not in text
    assert "not verified" not in text
    assert "<address>" not in text


def test_a_send_failed_watch_claimed_before_still_shows_its_outcome() -> None:
    """A second run's answer says `send_failed` too, claimed before, with the stored sends."""
    answer = _send_failed(_notifier_answer())
    answer["watches"][0]["alreadyClaimed"] = True
    row = _rows(_summary(answer), "### Watches")[0]
    assert "| Send failed: every send failed, so nothing reached anyone | Yes |" in row


def test_a_sent_watch_with_one_failed_send_of_two_is_still_sent() -> None:
    """One of two failing is `sent`, as the stored answer has it: only none working is not."""
    rows = _rows(_summary(_notifier_answer()), "### Watches")
    assert rows[0].startswith("| 1 | `family` | Sent | No |")
    assert "Recipient 1: sent<br>Recipient 2: failed" in rows[0]


def test_each_search_shows_its_decision_state_reason_and_alert() -> None:
    """Celebrity recovered, Norwegian started failing, refused."""
    answer = _notifier_answer()
    rows = _rows(_summary(answer), "### Searches, for the admins' alert")
    celebrity, norwegian = (search["id"] for search in answer["searches"])
    assert rows == [
        f"| 0 | `{celebrity}` | Decided | Healthy | None | Recovered | None |",
        f"| 1 | `{norwegian}` | Decided | Failing | `refused` | Started failing | None |",
    ]


def test_the_admins_email_shows_its_outcome_subject_alerts_and_sends_by_position() -> None:
    """Sent, with its subject, its two alerts, two admins and one skipped, the second failed."""
    text = _summary(_notifier_answer())
    section = text.split("\n### The admins' email\n")[1]
    assert section.splitlines()[1:9] == [
        "- Outcome: Sent: at least one admin's email was accepted",
        "- Claimed before: No",
        "- Subject: `ItineraryWatch: 2 search alerts on 2026-12-04`",
        "- Alerts in it: 2",
        "- Admins: 2, skipped: 1",
        "- Sends: Not every one sent",
        "- Each send: Admin 1: sent, Admin 2: failed",
        "- Error: None",
    ]


def test_a_paused_search_and_held_alerts_are_shown() -> None:
    """A paused line's search, and the admins' alert held for no admin or unreadable settings."""
    answer = copy.deepcopy(_notifier_answer())
    answer["searches"][0].update(decision="paused", state=None, reason=None, alert=None)
    answer["admins"].update(outcome="no_admin", admins=0, skipped=0, sends=[], ok=None)
    text = _summary(answer)
    assert "| Paused: its line is paused, so not decided | None | None | None | None |" in text
    assert "- Outcome: No admin: the alerts were held, and no search's state was stored" in text
    assert "- Each send: None" in text
    assert "The admins' email" not in text.split("### Watches")[0]
    answer["admins"].update(outcome="no_settings", error="The settings could not be read")
    text = _summary(answer)
    assert "- Outcome: The settings could not be read: the alerts were held" in text
    assert "The admins' email has an error." in text


def _with_errors(answer: dict[str, Any]) -> dict[str, Any]:
    """`answer` with an error, holding an address and a detail, in every place one MAY be."""
    errored = copy.deepcopy(answer)
    sentence = "SES refused: someone@example.com detail-xyz"
    errored["watches"][1]["outcome"] = "error"
    errored["watches"][1]["error"] = sentence
    errored["searches"][1]["decision"] = "error"
    errored["searches"][1]["error"] = sentence
    errored["admins"]["outcome"] = "send_failed"
    errored["admins"]["ok"] = False
    errored["admins"]["error"] = sentence
    errored["admins"]["sends"][0].update(ok=False, error=sentence)
    return errored


def test_no_error_text_address_or_body_is_ever_shown() -> None:
    """Every `error` is shown as there being one, never its text, and no `@` reaches the page."""
    answer = _notifier_answer()
    assert answer["watches"][0]["sends"][1]["error"] is not None
    assert answer["admins"]["sends"][1]["error"] is not None
    for case in (answer, _with_errors(answer)):
        text = _summary(case)
        assert "@" not in text
        assert "example.com" not in text
        assert "detail-xyz" not in text
        assert "not verified" not in text
        assert "SES refused" not in text
    text = _summary(_with_errors(answer))
    assert text.count("Yes, not shown") == 3  # noqa: PLR2004 - A watch, a search, the admins.
    assert "Watch 2 has an error." in text
    assert "Search 1 has an error." in text
    assert "The admins' email has an error." in text
    assert "The admins' email to admin 1, 2 failed." in text
    assert "- Sends: Not every one sent" in text


def test_a_string_from_the_table_is_escaped_and_an_address_in_it_hidden() -> None:
    """A subject or id that holds Markdown, HTML, a link, a `|` or an address breaks nothing.

    Each is inline code, in which GitHub renders no Markdown, link or HTML, with its backticks made
    quotes so that it cannot end the code early.
    """
    answer = copy.deepcopy(_notifier_answer())
    answer["watches"][0]["subject"] = "A <b>bold</b> | `tick` *subject* to x@example.com"
    answer["watches"][0]["id"] = "odd`id"
    answer["admins"]["subject"] = "[Sign in](https://example.com/x) <script>alert(1)</script>"
    text = _summary(answer)
    assert "| `A <b>bold</b> \\| 'tick' *subject* to <address>` |" in text
    assert "- Subject: `[Sign in](https://example.com/x) <script>alert(1)</script>`" in text
    assert "`odd'id`" in text
    assert "@" not in text
    for row in _rows(text, "### Watches"):
        assert row.count(" | ") == 6  # noqa: PLR2004 - Seven cells.


def test_a_rehearsal_steps_answer_names_its_step() -> None:
    """`{"rehearsal": 3}`'s answer is headed with its step."""
    answer = copy.deepcopy(_notifier_answer())
    answer["mode"] = "rehearsal"
    answer["step"] = 3
    text = _summary(answer)
    assert text.startswith("## Summary run: rehearsal step 3\n")
    assert "- Run: rehearsal step 3" in text


def test_an_answer_with_nothing_to_decide_says_so() -> None:
    """No watch stored, no search configured and no admin: each is said, not left blank."""
    answer: dict[str, Any] = {
        "day": "2026-12-05",
        "mode": "day",
        "step": None,
        "watches": [],
        "searches": [],
        "admins": {
            "outcome": "no_admin",
            "alreadyClaimed": False,
            "subject": None,
            "alerts": 0,
            "admins": 0,
            "skipped": 0,
            "sends": [],
            "ok": None,
            "error": None,
        },
    }
    text = _summary(answer)
    assert "No watch is stored." in text
    assert "No search is configured." in text
    assert "- Outcome: No admin: the alerts were held, and no search's state was stored" in text
    assert "- Sends: Not tried" in text
    assert "- Result: nothing failed." in text


def _changed(path: tuple[object, ...], value: object) -> dict[str, Any]:
    answer = copy.deepcopy(_notifier_answer())
    place: Any = answer
    for key in path[:-1]:
        place = place[key]
    if value is KeyError:
        del place[path[-1]]
    else:
        place[path[-1]] = value
    return answer


@pytest.mark.parametrize(
    ("path", "value", "message"),
    [
        (("day",), KeyError, "does not have exactly the notifier's keys"),
        (("extra",), 1, "does not have exactly the notifier's keys"),
        (("day",), "2026-12-4", "The answer's day is not the notifier's."),
        (("day",), 20261204, "The answer's day is not the notifier's."),
        (("mode",), "night", "The answer's mode and step is not the notifier's."),
        (("step",), 1, "The answer's mode and step is not the notifier's."),
        (("mode",), "rehearsal", "The answer's mode and step is not the notifier's."),
        (("watches",), {}, "The answer's watches is not a list."),
        (("watches", 0, "outcome"), "lost", "The answer's watch's outcome is not the notifier's."),
        (("watches", 0, "position"), "1", "The answer's watch's position is not the notifier's."),
        (("watches", 0, "position"), True, "The answer's watch's position is not the notifier's."),
        (("watches", 0, "alreadyClaimed"), 0, "watch's alreadyClaimed is not the notifier's"),
        (("watches", 0, "subject"), 7, "The answer's watch's subject is not the notifier's."),
        (("watches", 0, "error"), [], "The answer's watch's error is not the notifier's."),
        (("watches", 0, "sends"), None, "The answer's watch's sends is not a list."),
        (("watches", 0, "sends", 0, "ok"), "yes", "The answer's send's ok is not the notifier's."),
        (("watches", 0, "sends", 0, "recipient"), 0, "send's recipient is not the notifier's"),
        (("watches", 0, "sends", 0, "address"), "x", "send does not have exactly"),
        (("watches", 0, "body"), "x", "watch does not have exactly"),
        (("searches", 0, "decision"), "maybe", "search's decision is not the notifier's"),
        (("searches", 0, "state"), "sick", "The answer's search's state is not the notifier's."),
        (("searches", 0, "alert"), "panic", "The answer's search's alert is not the notifier's."),
        (("searches", 0, "index"), -1, "The answer's search's index is not the notifier's."),
        (("searches", 0, "id"), None, "The answer's search's id is not the notifier's."),
        (("admins",), [], "The answer's admins is not an object."),
        (("admins", "outcome"), "maybe", "The answer's admins' outcome is not the notifier's."),
        (("admins", "outcome"), "no_owner", "The answer's admins' outcome is not the notifier's."),
        (("admins", "alerts"), 1.0, "The answer's admins' alerts is not the notifier's."),
        (("admins", "admins"), -1, "The answer's admins' admins is not the notifier's."),
        (("admins", "skipped"), "1", "The answer's admins' skipped is not the notifier's."),
        (("admins", "sends"), {}, "The answer's admins' sends is not a list."),
        (("admins", "sends", 0, "recipient"), 0, "send's recipient is not the notifier's"),
        (("admins", "ok"), "true", "The answer's admins' ok is not the notifier's."),
        (("admins", "email"), "x", "admins does not have exactly the notifier's keys"),
        (("owner",), {}, "does not have exactly the notifier's keys"),
    ],
)
def test_an_answer_that_is_not_the_notifiers_is_refused(
    path: tuple[object, ...],
    value: object,
    message: str,
) -> None:
    """The workflow fails on these, rather than show a summary that is not the notifier's."""
    with pytest.raises(summary.ShapeError, match=re.escape(message)):
        summary.notifier_summary(_changed(path, value))


def test_an_answer_that_is_not_an_object_is_refused() -> None:
    """A list, or the checker's answer, is not the notifier's."""
    with pytest.raises(
        summary.ShapeError, match=re.escape("The answer's answer is not an object.")
    ):
        summary.notifier_summary([])
    with pytest.raises(summary.ShapeError, match="exactly the notifier's keys"):
        summary.notifier_summary(_checker_answer())


# The command line.


def _run(*arguments: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(  # noqa: S603 - this repository's script, with fixed arguments.
        [sys.executable, "-I", str(SCRIPT), *arguments],
        capture_output=True,
        text=True,
        check=False,
    )


def test_the_script_prints_the_markdown_and_exits_0() -> None:
    """Run as the workflows run it."""
    done = _run("rehearsal", str(ANSWER))
    assert done.returncode == 0, done.stderr
    assert done.stdout == _rehearsal(_answer()) + "\n"


def test_the_script_prints_the_checkers_markdown_and_exits_0() -> None:
    """Run as `check-run.yml` runs it, on the checker's pinned answer."""
    done = _run("check", str(CHECKER_ANSWER))
    assert done.returncode == 0, done.stderr
    assert done.stdout == _check(_checker_answer()) + "\n"


def test_the_script_prints_the_notifiers_markdown_and_exits_0() -> None:
    """Run as `summary-run.yml` runs it, on the notifier's pinned answer."""
    done = _run("summary", str(NOTIFIER_ANSWER))
    assert done.returncode == 0, done.stderr
    assert done.stdout == _summary(_notifier_answer()) + "\n"
    assert "@" not in done.stdout


@pytest.mark.parametrize(
    ("arguments", "message"),
    [
        (("rehearsal",), "Usage:"),
        (("summary", str(ANSWER)), "does not have exactly the notifier's keys"),
        (("summary", str(SCRIPT)), "The answer is not JSON."),
        (("other", str(ANSWER)), "Usage:"),
        (("history", str(ANSWER)), "The answer's searches is not a list."),
        (("check", str(ANSWER)), "The answer's searches is not a list."),
        (("rehearsal", str(SCRIPT)), "The answer is not JSON."),
        (("rehearsal", str(ANSWER.parent / "missing.json")), "The answer cannot be read."),
    ],
)
def test_an_answer_of_another_shape_exits_1_and_says_why(
    arguments: tuple[str, ...], message: str
) -> None:
    """Nothing is printed on stdout, and one sentence on stderr."""
    done = _run(*arguments)
    assert done.returncode == 1
    assert done.stdout == ""
    assert message in done.stderr
