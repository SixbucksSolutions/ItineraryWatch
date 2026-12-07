//! A change in words: each change's heading, a changed sailing's differences day by day and stop
//! by stop (D59), and the names, reasons, stops and times they are written with (D67).

use std::collections::{BTreeMap, BTreeSet};

use history::ChangeKind;
use report::{CruiseLine, FailureReason};
use sailing::{Date, Sailing, Stop, TimeOfDay};

use crate::{DayChange, SailingLinks};

/// The cruise line's name, as a section and a line under "Not checked today:" name it.
pub(crate) const fn line_name(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "Celebrity",
        CruiseLine::Norwegian => "Norwegian",
    }
}

/// A few lowercase words for a D9 reason, for "couldn't be checked today (...)". A failure's
/// detail is never shown.
pub(crate) const fn failure_words(reason: FailureReason) -> &'static str {
    match reason {
        FailureReason::Unreachable => "the site could not be reached",
        FailureReason::Refused => "the site refused the request",
        FailureReason::Challenge => "the site answered with a bot challenge",
        FailureReason::MaintenancePage => "the site showed a maintenance page",
        FailureReason::HttpStatus => "the site answered with an error",
        FailureReason::NotJson => "the site's answer could not be read",
        FailureReason::UnexpectedShape => "the site's answer was not in the expected form",
        FailureReason::FiltersNotEchoed => "the site's answer did not match the search",
        FailureReason::Incomplete => "the site's answer was incomplete",
        FailureReason::OtherMarket => "the site answered for another market",
        FailureReason::EmptyUnconfirmed => {
            "the site listed no sailings without saying there were none"
        }
        FailureReason::NotImplemented => "this cruise line cannot be read yet",
        FailureReason::BrowserError => "the browser reading the site failed",
    }
}

/// A time of day as D67 writes it: `h:mm` then `am` or `pm`, with no leading zero and no space.
pub(crate) fn time(time: TimeOfDay) -> String {
    let (hour, half) = match time.hour() {
        0 => (12, "am"),
        hour @ 1..=11 => (hour, "am"),
        12 => (12, "pm"),
        hour => (hour - 12, "pm"),
    };
    format!("{hour}:{:02}{half}", time.minute())
}

/// A time that MAY be absent: `not listed` when it is.
fn time_or_not_listed(value: Option<TimeOfDay>) -> String {
    value.map_or_else(|| "not listed".to_owned(), time)
}

/// A stop in full: a port with its times, scenic cruising with its times, or `At sea`, each time
/// clause left out when its time is absent.
pub(crate) fn stop(stop: &Stop) -> String {
    let mut text = stop_name(stop).to_owned();
    let clauses = match stop {
        Stop::Port(port) => [("arrives", port.arrival), ("departs", port.departure)],
        Stop::ScenicCruising(scenic) => {
            text.push_str(" (scenic cruising)");
            [("starts", scenic.start), ("ends", scenic.end)]
        }
        Stop::AtSea => return text,
    };
    for (verb, value) in clauses {
        if let Some(value) = value {
            text.push_str(", ");
            text.push_str(verb);
            text.push(' ');
            text.push_str(&time(value));
        }
    }
    text
}

/// A stop's name: the port's or the scenic cruising's, or `At sea`.
fn stop_name(stop: &Stop) -> &str {
    match stop {
        Stop::Port(port) => &port.name,
        Stop::ScenicCruising(scenic) => &scenic.name,
        Stop::AtSea => "At sea",
    }
}

/// A stop's identity within its day: its kind and name, and which of that kind and name it is,
/// from 0, so that the nth of a name in one record matches the nth in the other.
type StopId<'a> = (u8, &'a str, usize);

/// Each stop's identity, in the stops' order.
fn identities<'a>(stops: &[&'a Stop]) -> Vec<StopId<'a>> {
    let mut seen: BTreeMap<(u8, &str), usize> = BTreeMap::new();
    stops
        .iter()
        .map(|stop| {
            let (kind, name) = match stop {
                Stop::Port(port) => (0, port.name.as_str()),
                Stop::ScenicCruising(scenic) => (1, scenic.name.as_str()),
                Stop::AtSea => (2, ""),
            };
            let count = seen.entry((kind, name)).or_insert(0);
            let id = (kind, name, *count);
            *count += 1;
            id
        })
        .collect()
}

/// A record's stops by date, in date order, each date's stops in the record's order. Two days of
/// one date, which the record does not forbid, are read as one.
fn days_by_date(sailing: &Sailing) -> BTreeMap<Date, Vec<&Stop>> {
    let mut days: BTreeMap<Date, Vec<&Stop>> = BTreeMap::new();
    for day in &sailing.days {
        days.entry(day.date()).or_default().extend(day.stops());
    }
    days
}

/// A record's dates: its departure, then ` to ` and its last day's date when it has days.
fn dates(sailing: &Sailing) -> String {
    match sailing.days.iter().map(sailing::Day::date).max() {
        Some(last) => format!("{} to {last}", sailing.departure),
        None => sailing.departure.to_string(),
    }
}

/// A record's itinerary: its title and, in brackets, its code.
fn itinerary(sailing: &Sailing) -> String {
    format!("{} ({})", sailing.itinerary.title, sailing.itinerary.code)
}

/// One change's lines, its heading and, for a changed sailing, its differences, each indented two
/// spaces. The change MUST have passed `check_change`, so that its records are where its kind
/// says.
#[cfg(test)]
pub(crate) fn change_lines(change: &DayChange, lines: &mut Vec<String>) {
    change_lines_with(change, None, lines);
}

/// [`change_lines`], with, when `page_links` gives the web origin and the sailing's id, the
/// sailing's history page's URL on a line of its own after the heading and before the
/// differences. **A sailing `page_links` holds no id for gets no URL** (D141, 4).
pub(crate) fn change_lines_with(
    change: &DayChange,
    page_links: Option<&SailingLinks<'_>>,
    lines: &mut Vec<String>,
) {
    let key = &change.change.key;
    let (heading, differing) = match (change.change.kind, &change.before, &change.after) {
        (ChangeKind::Changed, Some(before), Some(after)) => (
            format!(
                "Changed: {}, departs {}: {}",
                key.ship,
                key.departure,
                itinerary(after)
            ),
            differences(before, after),
        ),
        (ChangeKind::New, _, Some(after)) => (
            format!("New: {}, {}: {}", key.ship, dates(after), itinerary(after)),
            Vec::new(),
        ),
        (ChangeKind::Removed, Some(before), _) => (
            format!(
                "Removed: {}, {}: {}",
                key.ship,
                dates(before),
                itinerary(before)
            ),
            Vec::new(),
        ),
        // `check_change` refuses every other shape before any text is made.
        _ => return,
    };
    lines.push(heading);
    if let Some(url) = page_links.and_then(|page_links| page_links.url(key)) {
        lines.push(url);
    }
    lines.extend(differing.into_iter().map(|line| format!("  {line}")));
}

/// Every difference between a changed sailing's two records, one line each, unindented: its
/// itinerary, then day by day, and `The sailing's record changed.` when the records differ and
/// nothing else says how. Two equal records have none.
///
/// These are the words a summary writes under a changed sailing's heading (D97), and the API's
/// `GET /sailings/{id}` gives them for each version after the first
/// (E0.8-T01-S02, E0.8-T06-S01), so that the web and the email say a change alike.
#[must_use]
pub fn differences(before: &Sailing, after: &Sailing) -> Vec<String> {
    let mut lines = Vec::new();
    if before.itinerary != after.itinerary {
        lines.push(format!(
            "Itinerary: {}, was {}",
            itinerary(after),
            itinerary(before)
        ));
    }
    let old_days = days_by_date(before);
    let new_days = days_by_date(after);
    let every_date: BTreeSet<Date> = old_days.keys().chain(new_days.keys()).copied().collect();
    for date in every_date {
        match (old_days.get(&date), new_days.get(&date)) {
            (None, Some(stops)) => {
                lines.push(format!("Day added, {date}: {}", stops_text(stops)));
            }
            (Some(stops), None) => {
                lines.push(format!("Day removed, {date}: {}", stops_text(stops)));
            }
            (Some(old), Some(new)) => day_differences(date, old, new, &mut lines),
            (None, None) => {}
        }
    }
    if lines.is_empty() && before != after {
        lines.push("The sailing's record changed.".to_owned());
    }
    lines
}

/// A day's stops in full, joined by `; `.
fn stops_text(stops: &[&Stop]) -> String {
    stops
        .iter()
        .map(|each| stop(each))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The differences within one day both records hold, stop by stop: stops added, stops removed,
/// each matched stop's times that differ, then whether the matched stops were reordered.
fn day_differences(date: Date, old: &[&Stop], new: &[&Stop], lines: &mut Vec<String>) {
    let old_ids = identities(old);
    let new_ids = identities(new);
    let old_set: BTreeSet<StopId<'_>> = old_ids.iter().copied().collect();
    let new_set: BTreeSet<StopId<'_>> = new_ids.iter().copied().collect();

    for (each, id) in new.iter().zip(&new_ids) {
        if !old_set.contains(id) {
            lines.push(format!("{date}: added {}", stop(each)));
        }
    }
    for (each, id) in old.iter().zip(&old_ids) {
        if !new_set.contains(id) {
            lines.push(format!("{date}: removed {}", stop(each)));
        }
    }
    for (new_stop, id) in new.iter().zip(&new_ids) {
        let Some(position) = old_ids.iter().position(|old_id| old_id == id) else {
            continue;
        };
        let name = stop_name(new_stop);
        for (verb, was, now) in times(old[position], new_stop) {
            if was != now {
                lines.push(format!(
                    "{date}: {name}: {verb} {}, was {}",
                    time_or_not_listed(now),
                    time_or_not_listed(was)
                ));
            }
        }
    }
    let old_matched: Vec<&StopId<'_>> = old_ids.iter().filter(|id| new_set.contains(id)).collect();
    let new_matched: Vec<&StopId<'_>> = new_ids.iter().filter(|id| old_set.contains(id)).collect();
    if old_matched != new_matched {
        let names: Vec<&str> = new.iter().map(|each| stop_name(each)).collect();
        lines.push(format!("{date}: stops reordered: {}", names.join(", ")));
    }
}

/// A matched pair of stops' times, each with its verb, as `(verb, before, after)`: arrival or
/// start before departure or end. A day at sea has none.
fn times(old: &Stop, new: &Stop) -> Vec<(&'static str, Option<TimeOfDay>, Option<TimeOfDay>)> {
    match (old, new) {
        (Stop::Port(old), Stop::Port(new)) => vec![
            ("arrives", old.arrival, new.arrival),
            ("departs", old.departure, new.departure),
        ],
        (Stop::ScenicCruising(old), Stop::ScenicCruising(new)) => {
            vec![("starts", old.start, new.start), ("ends", old.end, new.end)]
        }
        // A matched pair is of one kind, so a day at sea is the only other case.
        _ => Vec::new(),
    }
}
