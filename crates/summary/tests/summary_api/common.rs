//! Builders and readers the test modules share: dates, times, stops, days, sailings, changes,
//! searches, and the text a summary holds.

use history::{Change, ChangeKind};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, ScenicCruising, Stop,
    TimeOfDay,
};
use summary::{DayChange, SearchDay, SearchStatus, Summary, summarize};

/// The title the tests give a watch unless a test is about the title.
pub(crate) const TITLE: &str = "Caribbean 2028";

/// The footer line every text ends with.
pub(crate) const FOOTER: &str =
    "ItineraryWatch checks each search once a day and writes only when something changed.";

/// The watch's Celebrity search URL, whole, as the tests give it.
pub(crate) const CELEBRITY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11|startDate:2028-01-01~2028-01-31&country=USA&currency=USD";

/// The watch's Norwegian search URL, whole, as the tests give it.
pub(crate) const NORWEGIAN_URL: &str =
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14";

/// A real date; a bad one is a mistake in the test itself.
pub(crate) fn date(year: u16, month: u8, of_month: u8) -> Date {
    Date::new(year, month, of_month).expect("The test's date is a real date")
}

/// The UTC day the summaries are for, unless a test is about the day: 2026-12-02.
pub(crate) fn report_day() -> Date {
    date(2026, 12, 2)
}

/// A date in January 2028, where most test sailings depart or call.
pub(crate) fn january(of_month: u8) -> Date {
    date(2028, 1, of_month)
}

/// A real time of day, present; a bad one is a mistake in the test itself.
// Clippy's `unnecessary_wraps`: the `Option` is the point, so that a call reads as a port's field.
#[expect(
    clippy::unnecessary_wraps,
    reason = "The Option is the field's type, which every call site fills"
)]
pub(crate) fn at(hour: u8, minute: u8) -> Option<TimeOfDay> {
    Some(TimeOfDay::new(hour, minute).expect("The test's time is a real time"))
}

/// A port stop with the times given.
pub(crate) fn port(name: &str, arrival: Option<TimeOfDay>, departure: Option<TimeOfDay>) -> Stop {
    Stop::Port(Port {
        name: name.to_owned(),
        arrival,
        departure,
    })
}

/// A scenic cruising stop with the times given.
pub(crate) fn scenic(name: &str, start: Option<TimeOfDay>, end: Option<TimeOfDay>) -> Stop {
    Stop::ScenicCruising(ScenicCruising {
        name: name.to_owned(),
        start,
        end,
    })
}

/// A day of January 2028 with the given stops; a refused list is a mistake in the test itself.
pub(crate) fn day(of_month: u8, stops: Vec<Stop>) -> Day {
    Day::new(january(of_month), stops).expect("The test's stops make a day")
}

/// A day at sea in January 2028.
pub(crate) fn sea(of_month: u8) -> Day {
    Day::at_sea(january(of_month))
}

/// A sailing, with every field given.
pub(crate) fn sailing(
    line: CruiseLine,
    ship: &str,
    departure: Date,
    itinerary: (&str, &str),
    days: Vec<Day>,
) -> Sailing {
    Sailing {
        cruise_line: line,
        ship: ship.to_owned(),
        departure,
        itinerary: Itinerary {
            code: itinerary.0.to_owned(),
            title: itinerary.1.to_owned(),
        },
        days,
    }
}

/// A Celebrity sailing of `ship` departing on a day of January 2028, on the itinerary
/// `EC12D059`.
pub(crate) fn celebrity(ship: &str, departs: u8, days: Vec<Day>) -> Sailing {
    sailing(
        CruiseLine::Celebrity,
        ship,
        january(departs),
        ("EC12D059", "12 Night Southern Caribbean"),
        days,
    )
}

/// A Norwegian sailing of `ship` departing on `departure`, on the itinerary `NCL9`.
pub(crate) fn norwegian(ship: &str, departure: Date, days: Vec<Day>) -> Sailing {
    sailing(
        CruiseLine::Norwegian,
        ship,
        departure,
        ("NCL9", "9 Day Western Caribbean"),
        days,
    )
}

/// The Eclipse, departing 2028-01-17, with the given days: the sailing the detail tests change.
pub(crate) fn eclipse(days: Vec<Day>) -> Sailing {
    celebrity("Celebrity Eclipse", 17, days)
}

/// `sailing` with another itinerary.
pub(crate) fn retitled(sailing: &Sailing, code: &str, title: &str) -> Sailing {
    let mut other = sailing.clone();
    other.itinerary = Itinerary {
        code: code.to_owned(),
        title: title.to_owned(),
    };
    other
}

/// A change of `kind` for `key`'s sailing, on `on`, with the version numbers given.
fn change(
    on: Date,
    sailing: &Sailing,
    kind: ChangeKind,
    before: Option<u32>,
    after: Option<u32>,
) -> Change {
    Change {
        day: on,
        key: sailing.key(),
        kind,
        before,
        after,
    }
}

/// A new sailing: no before, version 1 after.
pub(crate) fn new_change(on: Date, after: &Sailing) -> DayChange {
    DayChange {
        change: change(on, after, ChangeKind::New, None, Some(1)),
        before: None,
        after: Some(after.clone()),
    }
}

/// A removed sailing: its last version before, no after.
pub(crate) fn removed_change(on: Date, before: &Sailing) -> DayChange {
    DayChange {
        change: change(on, before, ChangeKind::Removed, Some(3), None),
        before: Some(before.clone()),
        after: None,
    }
}

/// A changed sailing: version 1 before, version 2 after. The two records MUST share a key.
pub(crate) fn changed_change(on: Date, before: &Sailing, after: &Sailing) -> DayChange {
    DayChange {
        change: change(on, after, ChangeKind::Changed, Some(1), Some(2)),
        before: Some(before.clone()),
        after: Some(after.clone()),
    }
}

/// The URL the tests give a line's search.
pub(crate) fn url_of(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => CELEBRITY_URL,
        CruiseLine::Norwegian => NORWEGIAN_URL,
    }
}

/// A search with the status given, at the line's URL.
pub(crate) fn search(line: CruiseLine, status: SearchStatus) -> SearchDay {
    SearchDay {
        line,
        url: url_of(line).to_owned(),
        status,
    }
}

/// A search the day's check read, with the changes given.
pub(crate) fn read(line: CruiseLine, changes: Vec<DayChange>) -> SearchDay {
    search(line, SearchStatus::Read(changes))
}

/// A search the day's check read, with no change.
pub(crate) fn quiet(line: CruiseLine) -> SearchDay {
    read(line, Vec::new())
}

/// A search whose check failed, with the reason and detail given.
pub(crate) fn failed(line: CruiseLine, reason: FailureReason, detail: &str) -> SearchDay {
    search(
        line,
        SearchStatus::Failed(Failure {
            reason,
            detail: detail.to_owned(),
        }),
    )
}

/// A search with no check for the day.
pub(crate) fn no_check(line: CruiseLine) -> SearchDay {
    search(line, SearchStatus::NoCheck)
}

/// A search the checker does not check.
pub(crate) fn not_configured(line: CruiseLine) -> SearchDay {
    search(line, SearchStatus::NotConfigured)
}

/// The summary of `searches` under [`TITLE`] for [`report_day`], which MUST exist.
pub(crate) fn summary_of(searches: &[SearchDay]) -> Summary {
    summarize(TITLE, report_day(), searches)
        .expect("The input holds together")
        .expect("The day has a summary")
}

/// The text of [`summary_of`].
pub(crate) fn text_of(searches: &[SearchDay]) -> String {
    summary_of(searches).text
}

/// Lines joined by `\n`, with one `\n` at the end: the text a summary MUST hold.
pub(crate) fn lines_text(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// The lines of the first section of `text`: those after the title, the "Changes found" line and
/// the blank line, up to the next blank line. The section's own first line is its line's name.
pub(crate) fn first_section(text: &str) -> Vec<String> {
    text.lines()
        .skip(3)
        .take_while(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The lines under the first section's name and URL: its changes' headings and details.
pub(crate) fn first_section_body(text: &str) -> Vec<String> {
    first_section(text).split_off(2)
}

/// A one-search Celebrity watch with one changed Eclipse: what the detail tests read. Returns the
/// lines under the heading, each checked to be indented by exactly two spaces and then stripped
/// of them, after checking the heading.
pub(crate) fn details(before: Vec<Day>, after: Vec<Day>) -> Vec<String> {
    details_of(&eclipse(before), &eclipse(after))
}

/// [`details`] for two whole records of the same sailing.
pub(crate) fn details_of(before: &Sailing, after: &Sailing) -> Vec<String> {
    let search = read(
        CruiseLine::Celebrity,
        vec![changed_change(report_day(), before, after)],
    );
    let body = first_section_body(&text_of(&[search]));
    let (heading, rest) = body.split_first().expect("The section holds the change");
    assert_eq!(
        heading,
        &format!(
            "Changed: {}, departs {}: {} ({})",
            after.ship, after.departure, after.itinerary.title, after.itinerary.code
        )
    );
    rest.iter()
        .map(|line| {
            let stripped = line
                .strip_prefix("  ")
                .unwrap_or_else(|| panic!("A detail line is indented by two spaces: {line:?}"));
            assert!(
                !stripped.starts_with(' '),
                "A detail line is indented by two spaces and no more: {line:?}"
            );
            stripped.to_owned()
        })
        .collect()
}

/// Asserts that `lines` holds exactly the `expected` lines, in any order, for a case where the
/// contract does not fix their order.
pub(crate) fn assert_same_lines(lines: &[String], expected: &[&str]) {
    let mut got: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut want: Vec<&str> = expected.to_vec();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want, "The lines, in any order");
}
