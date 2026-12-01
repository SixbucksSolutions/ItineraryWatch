//! The order of a summary: sections in the order of `searches`, a section's changes changed, then
//! new, then removed, each by departure date and then ship, and each kind's heading line.

use sailing::{CruiseLine, Sailing};
use summary::DayChange;

use crate::common::{
    at, celebrity, changed_change, date, day, eclipse, new_change, norwegian, port, quiet, read,
    removed_change, report_day, sailing, sea, text_of,
};

/// A sailing whose one day's port departure is at `hour`, so that a changed one has a difference.
fn with_departure_hour(ship: &str, departs: u8, hour: u8) -> Sailing {
    celebrity(
        ship,
        departs,
        vec![day(
            departs,
            vec![port("Nassau, Bahamas", None, at(hour, 0))],
        )],
    )
}

fn changed_ship(ship: &str, departs: u8) -> DayChange {
    changed_change(
        report_day(),
        &with_departure_hour(ship, departs, 16),
        &with_departure_hour(ship, departs, 17),
    )
}

/// The heading lines of `text`: those starting with a change's kind.
fn headings(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| {
            line.starts_with("Changed: ")
                || line.starts_with("New: ")
                || line.starts_with("Removed: ")
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn each_kind_has_its_heading_line() {
    let ship = celebrity(
        "Celebrity Beyond",
        20,
        vec![
            day(20, vec![port("Fort Lauderdale, Florida", None, at(16, 0))]),
            sea(21),
            day(29, vec![port("Fort Lauderdale, Florida", at(6, 0), None)]),
        ],
    );
    let new = text_of(&[read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &ship)],
    )]);
    assert_eq!(
        headings(&new),
        ["New: Celebrity Beyond, 2028-01-20 to 2028-01-29: 12 Night Southern Caribbean (EC12D059)"]
    );
    let removed = text_of(&[read(
        CruiseLine::Celebrity,
        vec![removed_change(report_day(), &ship)],
    )]);
    assert_eq!(
        headings(&removed),
        [
            "Removed: Celebrity Beyond, 2028-01-20 to 2028-01-29: 12 Night Southern Caribbean (EC12D059)"
        ]
    );
    let changed = text_of(&[read(
        CruiseLine::Celebrity,
        vec![changed_change(
            report_day(),
            &with_departure_hour("Celebrity Beyond", 20, 16),
            &with_departure_hour("Celebrity Beyond", 20, 17),
        )],
    )]);
    assert_eq!(
        headings(&changed),
        ["Changed: Celebrity Beyond, departs 2028-01-20: 12 Night Southern Caribbean (EC12D059)"]
    );
}

#[test]
fn a_new_or_removed_sailing_with_no_days_has_its_departure_alone() {
    let bare = celebrity("Celebrity Beyond", 20, Vec::new());
    let new = text_of(&[read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &bare)],
    )]);
    assert_eq!(
        headings(&new),
        ["New: Celebrity Beyond, 2028-01-20: 12 Night Southern Caribbean (EC12D059)"]
    );
    let removed = text_of(&[read(
        CruiseLine::Celebrity,
        vec![removed_change(report_day(), &bare)],
    )]);
    assert_eq!(
        headings(&removed),
        ["Removed: Celebrity Beyond, 2028-01-20: 12 Night Southern Caribbean (EC12D059)"]
    );
}

#[test]
fn a_new_sailing_ends_on_its_latest_days_date() {
    // The end is the latest of the days' dates, whatever the record's order of its days.
    let ship = celebrity("Celebrity Beyond", 20, vec![sea(20), sea(22), sea(21)]);
    let text = text_of(&[read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &ship)],
    )]);
    assert_eq!(
        headings(&text),
        ["New: Celebrity Beyond, 2028-01-20 to 2028-01-22: 12 Night Southern Caribbean (EC12D059)"]
    );
}

#[test]
fn a_changed_sailings_heading_names_its_itinerary_as_it_now_is() {
    let before = eclipse(vec![sea(18)]);
    let after = sailing(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        before.departure,
        ("EC12D060", "12 Night Eastern Caribbean"),
        vec![sea(18)],
    );
    let text = text_of(&[read(
        CruiseLine::Celebrity,
        vec![changed_change(report_day(), &before, &after)],
    )]);
    assert_eq!(
        headings(&text),
        ["Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Eastern Caribbean (EC12D060)"]
    );
}

#[test]
fn changes_are_changed_then_new_then_removed_each_by_departure_then_ship() {
    let new = |ship: &str, departs: u8| {
        new_change(report_day(), &celebrity(ship, departs, vec![sea(departs)]))
    };
    let removed = |ship: &str, departs: u8| {
        removed_change(report_day(), &celebrity(ship, departs, vec![sea(departs)]))
    };
    let changes = vec![
        removed("Celebrity Silhouette", 28),
        new("Celebrity Beyond", 25),
        changed_ship("Celebrity Eclipse", 30),
        removed("Celebrity Apex", 12),
        changed_ship("Celebrity Solstice", 9),
        new("Celebrity Edge", 3),
        changed_ship("Celebrity Apex", 9),
        new("Celebrity Constellation", 25),
        removed("Celebrity Reflection", 12),
    ];
    let text = text_of(&[read(CruiseLine::Celebrity, changes)]);
    let heads: Vec<String> = headings(&text)
        .iter()
        .map(|line| line.split(": ").take(2).collect::<Vec<_>>().join(": "))
        .collect();
    assert_eq!(
        heads,
        [
            "Changed: Celebrity Apex, departs 2028-01-09",
            "Changed: Celebrity Solstice, departs 2028-01-09",
            "Changed: Celebrity Eclipse, departs 2028-01-30",
            "New: Celebrity Edge, 2028-01-03 to 2028-01-03",
            "New: Celebrity Beyond, 2028-01-25 to 2028-01-25",
            "New: Celebrity Constellation, 2028-01-25 to 2028-01-25",
            "Removed: Celebrity Apex, 2028-01-12 to 2028-01-12",
            "Removed: Celebrity Reflection, 2028-01-12 to 2028-01-12",
            "Removed: Celebrity Silhouette, 2028-01-28 to 2028-01-28",
        ]
    );
}

#[test]
fn departures_order_by_date_across_months_and_years() {
    let new = |departure| {
        new_change(
            report_day(),
            &norwegian("Norwegian Prima", departure, vec![sea(1)]),
        )
    };
    let changes = vec![
        new(date(2029, 1, 2)),
        new(date(2028, 12, 30)),
        new(date(2028, 2, 3)),
        new(date(2028, 11, 4)),
    ];
    let text = text_of(&[read(CruiseLine::Norwegian, changes)]);
    let dates: Vec<String> = headings(&text)
        .iter()
        .map(|line| {
            line.split(", ")
                .nth(1)
                .expect("A date")
                .chars()
                .take(10)
                .collect()
        })
        .collect();
    assert_eq!(
        dates,
        ["2028-02-03", "2028-11-04", "2028-12-30", "2029-01-02"]
    );
}

#[test]
fn a_changed_sailings_details_stay_under_its_own_heading() {
    let text = text_of(&[read(
        CruiseLine::Celebrity,
        vec![
            changed_ship("Celebrity Eclipse", 30),
            changed_ship("Celebrity Apex", 9),
        ],
    )]);
    let lines: Vec<&str> = text.lines().skip(5).take(4).collect();
    assert_eq!(
        lines,
        [
            "Changed: Celebrity Apex, departs 2028-01-09: 12 Night Southern Caribbean (EC12D059)",
            "  2028-01-09: Nassau, Bahamas: departs 5:00pm, was 4:00pm",
            "Changed: Celebrity Eclipse, departs 2028-01-30: 12 Night Southern Caribbean (EC12D059)",
            "  2028-01-30: Nassau, Bahamas: departs 5:00pm, was 4:00pm",
        ]
    );
}

#[test]
fn sections_follow_the_order_of_searches() {
    let celebrity_change = new_change(
        report_day(),
        &celebrity("Celebrity Beyond", 20, vec![sea(20)]),
    );
    let norwegian_change = new_change(
        report_day(),
        &norwegian("Norwegian Prima", date(2028, 1, 21), vec![sea(21)]),
    );
    let names = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| *line == "Celebrity" || *line == "Norwegian")
            .map(str::to_owned)
            .collect()
    };
    let celebrity_first = text_of(&[
        read(CruiseLine::Celebrity, vec![celebrity_change.clone()]),
        read(CruiseLine::Norwegian, vec![norwegian_change.clone()]),
    ]);
    assert_eq!(names(&celebrity_first), ["Celebrity", "Norwegian"]);
    let norwegian_first = text_of(&[
        read(CruiseLine::Norwegian, vec![norwegian_change]),
        read(CruiseLine::Celebrity, vec![celebrity_change]),
    ]);
    assert_eq!(names(&norwegian_first), ["Norwegian", "Celebrity"]);
}

#[test]
fn a_section_is_the_name_the_url_whole_and_then_its_lines() {
    let text = text_of(&[
        quiet(CruiseLine::Celebrity),
        read(
            CruiseLine::Norwegian,
            vec![new_change(
                report_day(),
                &norwegian("Norwegian Prima", date(2028, 1, 21), vec![sea(21)]),
            )],
        ),
    ]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[3], "Celebrity");
    assert_eq!(lines[4], crate::common::CELEBRITY_URL);
    assert_eq!(lines[5], "No changes.");
    assert_eq!(lines[6], "");
    assert_eq!(lines[7], "Norwegian");
    assert_eq!(lines[8], crate::common::NORWEGIAN_URL);
    assert!(lines[9].starts_with("New: Norwegian Prima, 2028-01-21 to 2028-01-21: "));
}
