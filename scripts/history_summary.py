"""Writes the checker's, a rehearsal step's or the history function's answer as Markdown.

RFC 2119 keywords; the capitals are load-bearing.

Run for a job summary by `check-run.yml` (E0.4-T04-S01), `rehearsal-run.yml` (E0.4-T03-S02,
E0.6-T01-S04: a step checks two searches) and `history-show.yml` (E0.4-T03-S02), with the
runner's own Python and its standard library only:

    python3 -I scripts/history_summary.py check <answer.json>
    python3 -I scripts/history_summary.py rehearsal <answer.json>
    python3 -I scripts/history_summary.py history <answer.json>

- **It MUST print the Markdown on stdout and exit 0 when the answer has the expected shape**, and
  MUST print one sentence on stderr and exit 1 when it does not: the answer is not JSON, or not a
  checker's, a rehearsal step's or a history's. It reads no network and no clock.
- **Every date and time it writes MUST follow D67**: a date as `2026-12-01`, a check's time as
  `2026-12-01 10:00am UTC`, with its zone named, and a stop's local time as `11:00pm`, with no zone
  (D57): `h:mm` with no leading zero, then `am` or `pm` with no space, and never a `T`. The answer's
  JSON keeps its machine formats; this converts them.
- **Every string from the answer MUST go through `cell` or `code`**, so that none breaks a table or
  is read as Markdown it does not mean.

It is Python, not Rust (D38's order), because a job summary is written on a runner that has no
build of the workspace, and its standard library is all it needs.
`infra/tests/test_history_summary.py` tests it on an answer `crates/rehearsal-lambda` pins, whose
`outcomes` are in the checker's JSON, and `infra.yml` lints, type-checks and tests it with infra/'s
own checks.
"""

# A script run by path, not a module of a package.
# ruff: noqa: INP001

import json
import sys
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

# What a job summary shows for a missing value.
NONE = "None"
# The number of hours on the 12-hour clock.
HALF_DAY_HOURS = 12
# A day's time of day as the `sailing` crate writes it: `HH:MM`.
TIME_OF_DAY_LENGTH = 5


class ShapeError(ValueError):
    """An answer that is not the shape the summary shows, as a sentence for a person."""


def _one_line(value: object) -> str:
    """Return `value` as one line of text, with no `|` that ends a table cell."""
    if value is None:
        return NONE
    text = value if isinstance(value, str) else json.dumps(value)
    return " ".join(text.replace("|", "\\|").split())


def cell(value: object) -> str:
    """Return `value` as text for a table cell or a line: one line, and no HTML tag it opens."""
    return _one_line(value).replace("<", "&lt;")


def code(value: object) -> str:
    """Return `value` as inline code, with any backtick in it made a quote."""
    text = _one_line(value).replace("`", "'")
    return f"`{text}`"


def clock(hour: int, minute: int) -> str:
    """Return a time of day on the 12-hour clock, D67's way: `1:34am`, `12:56pm`."""
    suffix = "am" if hour < HALF_DAY_HOURS else "pm"
    hour = hour % HALF_DAY_HOURS or HALF_DAY_HOURS
    return f"{hour}:{minute:02d}{suffix}"


def instant(seconds: object) -> str:
    """Return whole seconds since the epoch as D67's date and time, in UTC, with the zone named."""
    if not isinstance(seconds, int) or isinstance(seconds, bool):
        return NONE
    try:
        moment = datetime.fromtimestamp(seconds, UTC)
    except (OverflowError, OSError, ValueError) as error:
        message = f"The instant {seconds} is out of range."
        raise ShapeError(message) from error
    return f"{moment:%Y-%m-%d} {clock(moment.hour, moment.minute)} UTC"


def local_time(value: object) -> str:
    """Return a stop's `HH:MM` local time as D67's `h:mmam`, or `not listed` when it is absent."""
    if value is None:
        return "not listed"
    if not isinstance(value, str) or len(value) != TIME_OF_DAY_LENGTH or value[2] != ":":
        return cell(value)
    hours, minutes = value[:2], value[3:]
    if not (hours.isdigit() and minutes.isdigit()):
        return cell(value)
    return clock(int(hours), int(minutes))


def date(value: object) -> str:
    """Return a `YYYY-MM-DD` day as it is, which is D67's date, or `None`."""
    return cell(value)


def sailing_name(key: object) -> str:
    """Return a sailing key as its ship and departure date."""
    if not isinstance(key, dict):
        return cell(key)
    return f"{cell(key.get('ship'))}, departing {date(key.get('departure'))}"


def version_number(value: object) -> str:
    """Return a version's number, or `None` for a change with no version on that side."""
    return NONE if value is None else cell(value)


def sentence(text: str) -> str:
    """Return `text` ended with one full stop: a failure's detail is a sentence with its own."""
    return text if text.endswith((".", "!", "?")) else f"{text}."


def check_result(result: object) -> str:
    """Return a check's result: read with its count, or failed with its reason and detail."""
    if not isinstance(result, dict):
        return cell(result)
    if result.get("outcome") == "read":
        count = result.get("sailings")
        return f"Read, {cell(count)} {'sailing' if count == 1 else 'sailings'}"
    if result.get("outcome") == "failed":
        return f"Failed, reason {code(result.get('reason'))}: {cell(result.get('detail'))}"
    return f"Unknown result {code(result.get('outcome'))}"


def stop(value: object) -> str:
    """Return one stop of a day: a port or scenic cruising with its local times, or at sea."""
    if not isinstance(value, dict):
        return cell(value)
    kind = value.get("kind")
    if kind == "port":
        return (
            f"Port: {cell(value.get('name'))}, arrival {local_time(value.get('arrival'))},"
            f" departure {local_time(value.get('departure'))}"
        )
    if kind == "scenic_cruising":
        return (
            f"Scenic cruising: {cell(value.get('name'))}, start {local_time(value.get('start'))},"
            f" end {local_time(value.get('end'))}"
        )
    if kind == "at_sea":
        return "At sea"
    return f"Unknown stop {code(kind)}"


def _list(value: object, what: str) -> list[Any]:
    if not isinstance(value, list):
        message = f"The answer's {what} is not a list."
        raise ShapeError(message)
    return value


def _object(value: object, what: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        message = f"The answer's {what} is not an object."
        raise ShapeError(message)
    return value


def changes_table(changes: list[Any]) -> list[str]:
    """Return a table of changes: day, sailing, kind, and the versions before and after."""
    if not changes:
        return ["No changes.", ""]
    lines = [
        "| Day | Sailing | Kind | Version before | Version after |",
        "|---|---|---|---|---|",
    ]
    for change in changes:
        entry = _object(change, "change")
        lines.append(
            f"| {date(entry.get('day'))} | {sailing_name(entry.get('key'))}"
            f" | {code(entry.get('kind'))} | {version_number(entry.get('before'))}"
            f" | {version_number(entry.get('after'))} |"
        )
    return [*lines, ""]


def search_section(search: dict[str, Any], heading: str) -> list[str]:
    """Return one search's checks, listings and changes, under a heading of level `heading`."""
    lines = [
        f"{heading} Search: {cell(search.get('searchUrl'))}",
        "",
        f"- Search id: {code(search.get('searchId'))}",
        f"- Last successful check: {date(search.get('lastSuccess'))}",
        "",
        f"{heading}# Checks",
        "",
    ]
    checks = _list(search.get("checks"), "search's checks")
    if checks:
        lines += ["| Day | Read at | Requests | Result |", "|---|---|---|---|"]
        for check in checks:
            entry = _object(check, "check")
            lines.append(
                f"| {date(entry.get('day'))} | {instant(entry.get('readAt'))}"
                f" | {cell(entry.get('requests'))} | {check_result(entry.get('result'))} |"
            )
        lines.append("")
    else:
        lines += ["No checks.", ""]
    lines += [f"{heading}# Listings", ""]
    listings = _list(search.get("listings"), "search's listings")
    if listings:
        lines += [
            "| Sailing | Listed now | First listed | Last listed | Version last seen |",
            "|---|---|---|---|---|",
        ]
        for listing in listings:
            entry = _object(listing, "listing")
            listed = "Yes" if entry.get("listed") is True else "No"
            lines.append(
                f"| {sailing_name(entry.get('key'))} | {listed}"
                f" | {date(entry.get('firstListed'))} | {date(entry.get('lastListed'))}"
                f" | {cell(entry.get('versionSeen'))} |"
            )
        lines.append("")
    else:
        lines += ["No listings.", ""]
    lines += [f"{heading}# Changes", ""]
    return lines + changes_table(_list(search.get("changes"), "search's changes"))


def version_section(version: dict[str, Any], heading: str) -> list[str]:
    """Return one version: its number, when it was first and last read, and its days."""
    record = _object(version.get("sailing"), "version's sailing")
    found = record.get("itinerary")
    itinerary: dict[str, Any] = found if isinstance(found, dict) else {}
    lines = [
        (
            f"{heading} Version {cell(version.get('number'))}: {code(itinerary.get('code'))}"
            f" {cell(itinerary.get('title'))}"
        ),
        "",
        f"- First read: {instant(version.get('firstRead'))}",
        f"- Last read: {instant(version.get('lastRead'))}",
        "",
        "| Day | Date | Stops |",
        "|---|---|---|",
    ]
    for number, day in enumerate(_list(record.get("days"), "sailing's days"), start=1):
        entry = _object(day, "day")
        stops = [stop(item) for item in _list(entry.get("stops"), "day's stops")]
        shown = "<br>".join(stops) if stops else "No stops"
        lines.append(f"| {number} | {date(entry.get('date'))} | {shown} |")
    return [*lines, ""]


def history_sections(history: object, heading: str) -> list[str]:
    """Return every search's section, then every sailing's versions, under level `heading`."""
    view = _object(history, "history")
    searches = _list(view.get("searches"), "searches")
    sailings = _list(view.get("sailings"), "sailings")
    lines: list[str] = []
    if not searches:
        lines += ["No search is configured.", ""]
    for search in searches:
        lines += search_section(_object(search, "search"), heading)
    lines += [f"{heading} Sailings' versions", ""]
    if not sailings:
        lines += ["No sailings.", ""]
    for sailing in sailings:
        entry = _object(sailing, "sailing")
        lines += [f"{heading}# {sailing_name(entry.get('key'))}", ""]
        for version in _list(entry.get("versions"), "sailing's versions"):
            lines += version_section(_object(version, "version"), f"{heading}##")
    return lines


def outcome_lines(search: dict[str, Any]) -> list[str]:
    """Return a step's outcome, as the checker's JSON gives it, as a sentence and its facts."""
    outcome = search.get("outcome")
    if outcome == "checked":
        check = _object(search.get("check"), "step's check")
        changes = _list(search.get("changes"), "step's changes")
        return [
            f"- Outcome: checked. {sentence(check_result(check.get('result')))}",
            f"- Read at: {instant(check.get('readAt'))}",
            (
                f"- Requests: {cell(check.get('requests'))}, each made to the rehearsal's own"
                " responses, none to a cruise line"
            ),
            f"- Changes reported: {len(changes)}",
        ]
    if outcome == "already_checked":
        return [
            (
                "- Outcome: already checked. The step's day already has a check, so nothing was"
                " fetched or written."
            ),
        ]
    if outcome == "not_after_last_success":
        return [
            (
                "- Outcome: not after the last successful check, on"
                f" {date(search.get('lastSuccess'))}, so nothing was fetched or written."
            ),
        ]
    if outcome == "error":
        error = sentence(cell(search.get("error")))
        return [f"- Outcome: error {code(search.get('kind'))}. {error}"]
    message = "The step's outcome is not one the summary knows."
    raise ShapeError(message)


def checker_outcome_lines(search: dict[str, Any], day: str) -> list[str]:
    """Return a search's outcome from the checker on the UTC day `day`, as a sentence and facts."""
    outcome = search.get("outcome")
    if outcome == "checked":
        check = _object(search.get("check"), "search's check")
        changes = _list(search.get("changes"), "search's changes")
        return [
            f"- Outcome: checked. {sentence(check_result(check.get('result')))}",
            f"- Read at: {instant(check.get('readAt'))}",
            f"- Requests: {cell(check.get('requests'))}",
            f"- Changes reported: {len(changes)}",
        ]
    if outcome == "already_checked":
        return [
            (
                f"- Outcome: already checked. The search already has a check for {day}, the UTC"
                " day, so no request was made and no check was written."
            ),
        ]
    if outcome == "not_after_last_success":
        last = date(search.get("lastSuccess"))
        return [
            (
                f"- Outcome: not after the last successful check, on {last}, so no request was"
                " made and no check was written."
            ),
        ]
    if outcome == "error":
        error = sentence(cell(search.get("error")))
        return [f"- Outcome: error {code(search.get('kind'))}. {error}"]
    message = "A search's outcome is not one the summary knows."
    raise ShapeError(message)


def cache_table(search: dict[str, Any]) -> list[str]:
    """Return a Norwegian read's cache values: each response's, in request order (D89, D90)."""
    responses = _list(search.get("responses"), "search's responses")
    lines = [
        "#### Its responses' cache values",
        "",
        (
            "- Sailings dropped for departing outside the search's months:"
            f" {cell(search.get('droppedOutsideMonths'))}"
        ),
        "",
    ]
    if not responses:
        return [*lines, "No response came back.", ""]
    lines += [
        "| Response | URL | cdn-cache | x-envoy-upstream-service-time |",
        "|---|---|---|---|",
    ]
    for number, response in enumerate(responses, start=1):
        entry = _object(response, "response")
        lines.append(
            f"| {number} | {code(entry.get('url'))} | {cell(entry.get('cdnCache'))}"
            f" | {cell(entry.get('upstreamServiceTime'))} |"
        )
    return [*lines, ""]


def check(answer: object) -> list[str]:
    """Return the checker's answer: the UTC day, then each search's outcome and its changes.

    The checker checks one search an invocation (E0.5-T03-S01), and its answer names it by
    `searchIndex`; an answer with none, from before, is still shown.
    """
    response = _object(answer, "answer")
    if "day" not in response:
        message = "The answer has no day."
        raise ShapeError(message)
    day = date(response.get("day"))
    searches = _list(response.get("searches"), "searches")
    index = response.get("searchIndex")
    lines = [
        "## Check run" if index is None else f"## Check run: search {cell(index)}",
        "",
        f"- UTC day checked: {day}",
    ]
    if index is not None:
        lines.append(f"- Search index: {cell(index)}, counted from 0 in the configured list")
    lines += [f"- Searches: {len(searches)}", ""]
    if not searches:
        lines += ["No search was checked.", ""]
    for item in searches:
        search = _object(item, "search")
        lines += [
            f"### Search: {cell(search.get('searchUrl'))}",
            "",
            f"- Search id: {code(search.get('searchId'))}",
            *checker_outcome_lines(search, day),
            "",
        ]
        if search.get("outcome") == "checked":
            lines += ["#### Its changes", ""]
            lines += changes_table(_list(search.get("changes"), "search's changes"))
        if "responses" in search:
            lines += cache_table(search)
    return lines


def rehearsal(answer: object) -> list[str]:
    """Return a rehearsal step's answer: the step, each search's outcome, then the history.

    The answer's `outcomes` hold one entry for each search the step checked, Celebrity's first and
    Norwegian's second, in the checker's JSON; a Norwegian outcome also shows its responses' cache
    values, as the checker's summary does.
    """
    step = _object(answer, "answer")
    outcomes = _list(step.get("outcomes"), "step's outcomes")
    emptied = step.get("emptied")
    lines = [
        f"## Rehearsal step {cell(step.get('step'))}",
        "",
        f"- Simulated day: {date(step.get('day'))}",
        (
            f"- Emptied first: {cell(emptied)} items deleted from the rehearsal's table"
            if emptied is not None
            else "- Emptied first: no, only step 1 empties the rehearsal's table"
        ),
        f"- Searches checked: {len(outcomes)}",
        "",
    ]
    if not outcomes:
        lines += ["No search was checked.", ""]
    for number, item in enumerate(outcomes, start=1):
        search = _object(item, "step's search")
        lines += [
            f"### This step's check of search {number}: {cell(search.get('searchUrl'))}",
            "",
            f"- Search id: {code(search.get('searchId'))}",
            *outcome_lines(search),
            "",
        ]
        if search.get("outcome") == "checked":
            lines += ["#### This step's changes", ""]
            lines += changes_table(_list(search.get("changes"), "step's changes"))
        if "responses" in search:
            lines += cache_table(search)
    lines += ["### The rehearsal searches' history after the step", ""]
    return lines + history_sections(step.get("history"), "###")


def history(answer: object) -> list[str]:
    """Return the history function's answer: each configured search, then every sailing."""
    return ["## History", "", *history_sections(answer, "###")]


def main(arguments: list[str]) -> int:
    """Print the Markdown for `arguments`, a kind and a file; return the exit status."""
    kinds = {"check": check, "rehearsal": rehearsal, "history": history}
    if len(arguments) != 2 or arguments[0] not in kinds:  # noqa: PLR2004 - a kind and a file.
        sys.stderr.write("Usage: history_summary.py check|rehearsal|history <answer.json>\n")
        return 1
    # One exception type a clause: infra/'s formatter targets Python 3.15, which writes a tuple of
    # them unparenthesized, a form the runner's older Python cannot read.
    try:
        text = Path(arguments[1]).read_text(encoding="utf-8")
    except OSError:
        sys.stderr.write("The answer cannot be read.\n")
        return 1
    try:
        answer = json.loads(text)
    except ValueError:
        sys.stderr.write("The answer is not JSON.\n")
        return 1
    try:
        lines = kinds[arguments[0]](answer)
    except ShapeError as error:
        sys.stderr.write(f"{error}\n")
        return 1
    sys.stdout.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
