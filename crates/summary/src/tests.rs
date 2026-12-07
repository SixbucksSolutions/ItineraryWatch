//! The summary's unit tests, over records built here.

use history::{Change, ChangeKind};
use report::{CruiseLine, FailureReason};
use sailing::{Date, Day, Failure, Itinerary, Port, Sailing, ScenicCruising, Stop, TimeOfDay};

use crate::words::{self, differences, failure_words, stop, time};
use crate::{DayChange, Field, SearchDay, SearchStatus, Side, Summary, SummaryError, summarize};

const CELEBRITY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11|startDate:2028-01-01~2028-01-31&country=USA&currency=USD";
const NORWEGIAN_URL: &str =
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14";

fn date(text: &str) -> Date {
    text.parse().expect("A real date")
}

// Clippy's `unnecessary_wraps`: a record's times are `Option`s, and this builds a present one.
#[expect(clippy::unnecessary_wraps)]
fn at(text: &str) -> Option<TimeOfDay> {
    Some(text.parse().expect("A real time"))
}

fn today() -> Date {
    date("2026-12-02")
}

fn port(name: &str, arrival: Option<TimeOfDay>, departure: Option<TimeOfDay>) -> Stop {
    Stop::Port(Port {
        name: name.to_owned(),
        arrival,
        departure,
    })
}

fn scenic(name: &str, start: Option<TimeOfDay>, end: Option<TimeOfDay>) -> Stop {
    Stop::ScenicCruising(ScenicCruising {
        name: name.to_owned(),
        start,
        end,
    })
}

fn day(text: &str, stops: Vec<Stop>) -> Day {
    Day::new(date(text), stops).expect("A real day")
}

fn sailing(line: CruiseLine, ship: &str, departure: &str, days: Vec<Day>) -> Sailing {
    Sailing {
        cruise_line: line,
        ship: ship.to_owned(),
        departure: date(departure),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Southern Caribbean".to_owned(),
        },
        days,
    }
}

fn with_itinerary(mut record: Sailing, title: &str, code: &str) -> Sailing {
    record.itinerary = Itinerary {
        code: code.to_owned(),
        title: title.to_owned(),
    };
    record
}

fn changed(before: Sailing, after: Sailing) -> DayChange {
    DayChange {
        change: Change {
            day: today(),
            key: after.key(),
            kind: ChangeKind::Changed,
            before: Some(1),
            after: Some(2),
        },
        before: Some(before),
        after: Some(after),
    }
}

fn new(after: Sailing) -> DayChange {
    DayChange {
        change: Change {
            day: today(),
            key: after.key(),
            kind: ChangeKind::New,
            before: None,
            after: Some(1),
        },
        before: None,
        after: Some(after),
    }
}

fn removed(before: Sailing) -> DayChange {
    DayChange {
        change: Change {
            day: today(),
            key: before.key(),
            kind: ChangeKind::Removed,
            before: Some(1),
            after: None,
        },
        before: Some(before),
        after: None,
    }
}

fn search(line: CruiseLine, status: SearchStatus) -> SearchDay {
    SearchDay {
        line,
        url: match line {
            CruiseLine::Celebrity => CELEBRITY_URL,
            CruiseLine::Norwegian => NORWEGIAN_URL,
        }
        .to_owned(),
        status,
    }
}

fn failed(reason: FailureReason) -> SearchStatus {
    SearchStatus::Failed(Failure {
        reason,
        detail: "Secret detail that MUST NOT show".to_owned(),
    })
}

fn summary(searches: &[SearchDay]) -> Summary {
    summarize("Caribbean 2028", today(), searches)
        .expect("The input holds together")
        .expect("Something changed")
}

/// A sailing on Celebrity with one port day, for tests that need any change at all.
fn any_new() -> DayChange {
    new(sailing(
        CruiseLine::Celebrity,
        "Celebrity Beyond",
        "2028-01-20",
        vec![day(
            "2028-01-20",
            vec![port("Fort Lauderdale, Florida", None, at("16:00"))],
        )],
    ))
}

#[test]
fn the_contracts_example_is_written_exactly() {
    let before = sailing(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        "2028-01-17",
        vec![
            day(
                "2028-01-17",
                vec![port("Fort Lauderdale, Florida", None, at("16:00"))],
            ),
            day(
                "2028-01-21",
                vec![port("Oranjestad, Aruba", at("08:00"), at("23:00"))],
            ),
            day(
                "2028-01-23",
                vec![
                    scenic("Klein Bonaire", None, None),
                    port("Kralendijk, Bonaire", at("08:00"), at("17:00")),
                ],
            ),
        ],
    );
    let mut after = before.clone();
    after.days[1] = day(
        "2028-01-21",
        vec![port("Oranjestad, Aruba", at("08:00"), at("22:00"))],
    );
    after.days[2] = day("2028-01-23", vec![scenic("Klein Bonaire", None, None)]);
    let beyond = with_itinerary(
        sailing(
            CruiseLine::Celebrity,
            "Celebrity Beyond",
            "2028-01-20",
            vec![
                day(
                    "2028-01-20",
                    vec![port("Miami, Florida", None, at("16:00"))],
                ),
                day(
                    "2028-01-29",
                    vec![port("Miami, Florida", at("06:00"), None)],
                ),
            ],
        ),
        "9 Night Eastern Caribbean",
        "BE09E001",
    );
    let got = summary(&[
        search(
            CruiseLine::Celebrity,
            SearchStatus::Read(vec![new(beyond), changed(before, after)]),
        ),
        search(CruiseLine::Norwegian, SearchStatus::Read(Vec::new())),
    ]);
    assert_eq!(
        got.subject,
        "ItineraryWatch: Caribbean 2028: 2 changes on 2026-12-02"
    );
    let want = format!(
        "Caribbean 2028
Changes found on 2026-12-02, UTC.

Celebrity
{CELEBRITY_URL}
Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)
  2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm
  2028-01-23: removed Kralendijk, Bonaire, arrives 8:00am, departs 5:00pm
New: Celebrity Beyond, 2028-01-20 to 2028-01-29: 9 Night Eastern Caribbean (BE09E001)

Norwegian
{NORWEGIAN_URL}
No changes.

ItineraryWatch checks each search once a day and writes only when something changed.
"
    );
    assert_eq!(got.text, want);
}

#[test]
fn a_quiet_day_or_a_day_of_failures_alone_is_no_summary() {
    let quiet = |searches: &[SearchDay]| {
        summarize("Caribbean 2028", today(), searches).expect("The input holds together")
    };
    assert_eq!(quiet(&[]), None);
    assert_eq!(
        quiet(&[
            search(CruiseLine::Celebrity, SearchStatus::Read(Vec::new())),
            search(CruiseLine::Norwegian, SearchStatus::Read(Vec::new())),
        ]),
        None
    );
    assert_eq!(
        quiet(&[
            search(CruiseLine::Celebrity, failed(FailureReason::Refused)),
            search(CruiseLine::Norwegian, SearchStatus::NoCheck),
        ]),
        None
    );
    assert_eq!(
        quiet(&[
            search(CruiseLine::Celebrity, SearchStatus::NotConfigured),
            search(CruiseLine::Norwegian, SearchStatus::Read(Vec::new())),
        ]),
        None
    );
}

#[test]
fn searches_not_checked_are_listed_in_order_without_their_detail() {
    for (status, why) in [
        (
            SearchStatus::NotConfigured,
            "this search is not one ItineraryWatch checks yet.",
        ),
        (SearchStatus::NoCheck, "no check ran today."),
        (
            SearchStatus::Paused,
            "not checked today (checks of this cruise line are paused).",
        ),
        (
            failed(FailureReason::OtherMarket),
            "couldn't be checked today (the site answered for another market).",
        ),
    ] {
        let got = summary(&[
            search(CruiseLine::Norwegian, status),
            search(CruiseLine::Celebrity, SearchStatus::Read(vec![any_new()])),
        ]);
        assert_eq!(
            got.subject,
            "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-02"
        );
        assert!(
            got.text.ends_with(&format!(
                "\n\nNot checked today:\n- Norwegian: {why}\n\nItineraryWatch checks each \
                 search once a day and writes only when something changed.\n"
            )),
            "{}",
            got.text
        );
        assert!(!got.text.contains("Secret detail"));
        assert!(!got.text.contains(NORWEGIAN_URL));
        assert!(!got.text.contains("\nNorwegian\n"));
    }
}

#[test]
fn a_paused_search_is_no_summary_alone_and_names_its_line() {
    // E0.9-T02-S03, D152: like a search with no check, it never emails a user by itself.
    assert_eq!(
        summarize(
            "Caribbean 2028",
            today(),
            &[
                search(CruiseLine::Celebrity, SearchStatus::Paused),
                search(CruiseLine::Norwegian, SearchStatus::Read(Vec::new())),
            ]
        )
        .expect("The input holds together"),
        None
    );
    let got = summary(&[
        search(CruiseLine::Norwegian, SearchStatus::Paused),
        search(CruiseLine::Celebrity, SearchStatus::Read(vec![any_new()])),
    ]);
    assert!(
        got.text.contains(
            "Not checked today:\n- Norwegian: not checked today (checks of this cruise line are \
             paused).\n"
        ),
        "{}",
        got.text
    );
    assert!(!got.text.contains("no check ran today"));
}

#[test]
fn the_title_is_trimmed() {
    let got = summarize(
        "  Caribbean 2028\t",
        today(),
        &[search(
            CruiseLine::Celebrity,
            SearchStatus::Read(vec![any_new()]),
        )],
    )
    .expect("Fine")
    .expect("A change");
    assert_eq!(
        got.subject,
        "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-02"
    );
    assert!(
        got.text
            .starts_with("Caribbean 2028\nChanges found on 2026-12-02, UTC.\n\n")
    );
}

#[test]
fn changes_are_ordered_changed_new_removed_then_by_departure_and_ship() {
    let bare =
        |ship: &str, departure: &str| sailing(CruiseLine::Norwegian, ship, departure, Vec::new());
    let changed_one = changed(
        bare("Norwegian Joy", "2028-01-30"),
        with_itinerary(
            bare("Norwegian Joy", "2028-01-30"),
            "7 Night Bahamas",
            "JOY07",
        ),
    );
    let got = summary(&[search(
        CruiseLine::Norwegian,
        SearchStatus::Read(vec![
            removed(bare("Norwegian Joy", "2028-01-05")),
            new(bare("Norwegian Joy", "2028-01-10")),
            new(bare("Norwegian Epic", "2028-01-10")),
            new(bare("Norwegian Aqua", "2028-01-12")),
            changed_one,
        ]),
    )]);
    let headings: Vec<&str> = got
        .text
        .lines()
        .filter(|line| {
            line.starts_with("Changed: ")
                || line.starts_with("New: ")
                || line.starts_with("Removed: ")
        })
        .collect();
    assert_eq!(
        headings,
        [
            "Changed: Norwegian Joy, departs 2028-01-30: 7 Night Bahamas (JOY07)",
            "New: Norwegian Epic, 2028-01-10: 12 Night Southern Caribbean (EC12D059)",
            "New: Norwegian Joy, 2028-01-10: 12 Night Southern Caribbean (EC12D059)",
            "New: Norwegian Aqua, 2028-01-12: 12 Night Southern Caribbean (EC12D059)",
            "Removed: Norwegian Joy, 2028-01-05: 12 Night Southern Caribbean (EC12D059)",
        ]
    );
    assert!(got.text.contains(
        "  Itinerary: 7 Night Bahamas (JOY07), was 12 Night Southern Caribbean (EC12D059)\n"
    ));
}

#[test]
fn times_follow_d67() {
    for (given, want) in [
        ("00:00", "12:00am"),
        ("00:05", "12:05am"),
        ("01:00", "1:00am"),
        ("09:07", "9:07am"),
        ("11:59", "11:59am"),
        ("12:00", "12:00pm"),
        ("12:30", "12:30pm"),
        ("13:00", "1:00pm"),
        ("22:00", "10:00pm"),
        ("23:59", "11:59pm"),
    ] {
        assert_eq!(time(at(given).expect("A time")), want, "{given}");
    }
}

#[test]
fn stops_are_written_with_their_listed_times_only() {
    assert_eq!(
        stop(&port("Oranjestad, Aruba", at("08:00"), at("17:00"))),
        "Oranjestad, Aruba, arrives 8:00am, departs 5:00pm"
    );
    assert_eq!(
        stop(&port("Miami, Florida", None, at("16:00"))),
        "Miami, Florida, departs 4:00pm"
    );
    assert_eq!(
        stop(&port("Miami, Florida", at("06:00"), None)),
        "Miami, Florida, arrives 6:00am"
    );
    assert_eq!(stop(&port("Miami, Florida", None, None)), "Miami, Florida");
    assert_eq!(
        stop(&scenic("Panama Canal", at("06:00"), at("15:00"))),
        "Panama Canal (scenic cruising), starts 6:00am, ends 3:00pm"
    );
    assert_eq!(
        stop(&scenic("Panama Canal", None, None)),
        "Panama Canal (scenic cruising)"
    );
    assert_eq!(stop(&Stop::AtSea), "At sea");
}

fn eclipse(days: Vec<Day>) -> Sailing {
    sailing(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        "2028-01-17",
        days,
    )
}

#[test]
fn days_added_and_removed_list_their_stops() {
    let before = eclipse(vec![
        day("2028-01-18", vec![Stop::AtSea]),
        day(
            "2028-01-19",
            vec![
                scenic("Panama Canal", at("06:00"), at("15:00")),
                port("Colón, Panama", at("17:00"), at("21:00")),
            ],
        ),
    ]);
    let after = eclipse(vec![
        day("2028-01-18", vec![Stop::AtSea]),
        day("2028-01-20", vec![Stop::AtSea]),
    ]);
    assert_eq!(
        differences(&before, &after),
        [
            "Day removed, 2028-01-19: Panama Canal (scenic cruising), starts 6:00am, ends \
             3:00pm; Colón, Panama, arrives 5:00pm, departs 9:00pm",
            "Day added, 2028-01-20: At sea",
        ]
    );
}

#[test]
fn a_day_of_several_stops_is_compared_stop_by_stop() {
    let before = eclipse(vec![day(
        "2028-01-19",
        vec![
            scenic("Panama Canal", at("06:00"), at("15:00")),
            port("Colón, Panama", at("17:00"), at("21:00")),
        ],
    )]);
    let after = eclipse(vec![day(
        "2028-01-19",
        vec![
            scenic("Panama Canal", at("05:30"), None),
            port("Colón, Panama", at("17:00"), at("21:00")),
            port("Portobelo, Panama", None, at("23:00")),
        ],
    )]);
    assert_eq!(
        differences(&before, &after),
        [
            "2028-01-19: added Portobelo, Panama, departs 11:00pm",
            "2028-01-19: Panama Canal: starts 5:30am, was 6:00am",
            "2028-01-19: Panama Canal: ends not listed, was 3:00pm",
        ]
    );
}

#[test]
fn a_port_whose_times_change_gets_a_line_for_each() {
    let before = eclipse(vec![day(
        "2028-01-21",
        vec![port("Oranjestad, Aruba", None, at("23:00"))],
    )]);
    let after = eclipse(vec![day(
        "2028-01-21",
        vec![port("Oranjestad, Aruba", at("08:00"), at("22:00"))],
    )]);
    assert_eq!(
        differences(&before, &after),
        [
            "2028-01-21: Oranjestad, Aruba: arrives 8:00am, was not listed",
            "2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm",
        ]
    );
}

#[test]
fn a_port_turned_into_a_day_at_sea_is_one_removed_and_one_added() {
    let before = eclipse(vec![day(
        "2028-01-23",
        vec![port("Kralendijk, Bonaire", at("08:00"), at("17:00"))],
    )]);
    let after = eclipse(vec![day("2028-01-23", vec![Stop::AtSea])]);
    assert_eq!(
        differences(&before, &after),
        [
            "2028-01-23: added At sea",
            "2028-01-23: removed Kralendijk, Bonaire, arrives 8:00am, departs 5:00pm",
        ]
    );
}

#[test]
fn a_name_twice_in_a_day_matches_the_nth_to_the_nth() {
    let before = eclipse(vec![day(
        "2028-01-25",
        vec![
            port("Cristóbal, Panama", at("06:00"), at("07:00")),
            scenic("Panama Canal", at("07:00"), at("12:00")),
            port("Cristóbal, Panama", at("13:00"), at("18:00")),
        ],
    )]);
    let after = eclipse(vec![day(
        "2028-01-25",
        vec![
            port("Cristóbal, Panama", at("06:00"), at("07:00")),
            scenic("Panama Canal", at("07:00"), at("12:00")),
            port("Cristóbal, Panama", at("13:00"), at("19:00")),
        ],
    )]);
    assert_eq!(
        differences(&before, &after),
        ["2028-01-25: Cristóbal, Panama: departs 7:00pm, was 6:00pm"]
    );
}

#[test]
fn reordered_stops_get_one_line_after_the_others() {
    let before = eclipse(vec![day(
        "2028-01-19",
        vec![
            scenic("Panama Canal", at("06:00"), at("15:00")),
            port("Colón, Panama", at("17:00"), at("21:00")),
        ],
    )]);
    let after = eclipse(vec![day(
        "2028-01-19",
        vec![
            port("Colón, Panama", at("05:00"), at("06:00")),
            scenic("Panama Canal", at("06:00"), at("15:00")),
            port("Portobelo, Panama", None, None),
        ],
    )]);
    assert_eq!(
        differences(&before, &after),
        [
            "2028-01-19: added Portobelo, Panama",
            "2028-01-19: Colón, Panama: arrives 5:00am, was 5:00pm",
            "2028-01-19: Colón, Panama: departs 6:00am, was 9:00pm",
            "2028-01-19: stops reordered: Colón, Panama, Panama Canal, Portobelo, Panama",
        ]
    );
}

#[test]
fn a_new_itinerary_is_said_first() {
    let before = eclipse(vec![day("2028-01-18", vec![Stop::AtSea])]);
    let after = with_itinerary(
        eclipse(vec![day(
            "2028-01-18",
            vec![port("Nassau, Bahamas", at("08:00"), None)],
        )]),
        "11 Night Bahamas",
        "EC11B001",
    );
    assert_eq!(
        differences(&before, &after),
        [
            "Itinerary: 11 Night Bahamas (EC11B001), was 12 Night Southern Caribbean (EC12D059)",
            "2028-01-18: added Nassau, Bahamas, arrives 8:00am",
            "2028-01-18: removed At sea",
        ]
    );
}

#[test]
fn a_difference_nothing_else_names_is_still_said() {
    let first = day("2028-01-18", vec![Stop::AtSea]);
    let second = day("2028-01-19", vec![Stop::AtSea]);
    let before = eclipse(vec![first.clone(), second.clone()]);
    let after = eclipse(vec![second, first]);
    assert_eq!(
        differences(&before, &after),
        ["The sailing's record changed."]
    );
    assert_eq!(differences(&before, &before), Vec::<String>::new());
}

#[test]
fn a_new_or_removed_sailing_without_days_shows_its_departure_alone() {
    let lonely = sailing(
        CruiseLine::Celebrity,
        "Celebrity Apex",
        "2028-02-01",
        Vec::new(),
    );
    let mut lines = Vec::new();
    words::change_lines(&removed(lonely.clone()), &mut lines);
    words::change_lines(&new(lonely), &mut lines);
    assert_eq!(
        lines,
        [
            "Removed: Celebrity Apex, 2028-02-01: 12 Night Southern Caribbean (EC12D059)",
            "New: Celebrity Apex, 2028-02-01: 12 Night Southern Caribbean (EC12D059)",
        ]
    );
}

#[test]
fn every_failure_reason_has_its_own_lowercase_words() {
    let reasons = [
        FailureReason::Unreachable,
        FailureReason::Refused,
        FailureReason::Challenge,
        FailureReason::MaintenancePage,
        FailureReason::HttpStatus,
        FailureReason::NotJson,
        FailureReason::UnexpectedShape,
        FailureReason::FiltersNotEchoed,
        FailureReason::Incomplete,
        FailureReason::OtherMarket,
        FailureReason::EmptyUnconfirmed,
        FailureReason::NotImplemented,
        FailureReason::BrowserError,
    ];
    let mut seen = std::collections::BTreeSet::new();
    for reason in reasons {
        let text = failure_words(reason);
        assert!(text.starts_with(|c: char| c.is_ascii_lowercase()), "{text}");
        assert!(seen.insert(text), "{text} is used twice");
    }
    assert_eq!(
        failure_words(FailureReason::Refused),
        "the site refused the request"
    );
}

fn refusal(title: &str, searches: &[SearchDay]) -> SummaryError {
    let error = summarize(title, today(), searches).expect_err("It is refused");
    let text = error.to_string();
    assert!(text.starts_with(|c: char| c.is_ascii_uppercase()), "{text}");
    error
}

#[test]
fn an_empty_title_is_refused_even_on_a_quiet_day() {
    assert_eq!(refusal(" \t\n", &[]), SummaryError::EmptyTitle);
}

#[test]
fn a_title_or_url_holding_a_control_character_is_refused() {
    let changed = [search(
        CruiseLine::Celebrity,
        SearchStatus::Read(vec![any_new()]),
    )];
    for title in [
        "Caribbean\n2028",
        "Caribbean\r\nBcc: x",
        "Caribbean\t2028",
        "A\u{7f}B",
    ] {
        assert_eq!(
            refusal(title, &changed),
            SummaryError::ControlCharacter(Field::Title),
            "{title:?}"
        );
        // Even on a quiet day.
        assert_eq!(
            refusal(title, &[]),
            SummaryError::ControlCharacter(Field::Title)
        );
    }
    // The title is trimmed first, so a newline at its end is no refusal.
    assert!(summarize(" Caribbean 2028\n", today(), &changed).is_ok());

    let mut bad_url = search(CruiseLine::Norwegian, SearchStatus::NoCheck);
    bad_url.url.push_str("\r\nX-Injected: 1");
    let error = refusal("Caribbean", &[changed[0].clone(), bad_url]);
    assert_eq!(
        error,
        SummaryError::ControlCharacter(Field::Url(CruiseLine::Norwegian))
    );
    assert_eq!(
        error.to_string(),
        "The watch's Norwegian search URL holds a control character"
    );
    assert_eq!(
        SummaryError::ControlCharacter(Field::Title).to_string(),
        "The watch's title holds a control character"
    );
}

#[test]
fn a_days_lines_are_added_removed_times_then_reordered() {
    let before = eclipse(vec![day(
        "2028-01-19",
        vec![
            port("Colón, Panama", at("17:00"), at("21:00")),
            scenic("Panama Canal", at("06:00"), at("15:00")),
            port("Portobelo, Panama", None, None),
        ],
    )]);
    let after = eclipse(vec![day(
        "2028-01-19",
        vec![
            port("Cartagena, Colombia", None, at("18:00")),
            scenic("Panama Canal", at("06:00"), at("14:00")),
            port("Colón, Panama", at("17:00"), at("21:00")),
        ],
    )]);
    assert_eq!(
        differences(&before, &after),
        [
            "2028-01-19: added Cartagena, Colombia, departs 6:00pm",
            "2028-01-19: removed Portobelo, Panama",
            "2028-01-19: Panama Canal: ends 2:00pm, was 3:00pm",
            "2028-01-19: stops reordered: Cartagena, Colombia, Panama Canal, Colón, Panama",
        ]
    );
}

#[test]
fn two_searches_of_one_line_are_refused() {
    assert_eq!(
        refusal(
            "Caribbean",
            &[
                search(CruiseLine::Norwegian, SearchStatus::NoCheck),
                search(CruiseLine::Norwegian, SearchStatus::Read(Vec::new())),
            ]
        ),
        SummaryError::LineRepeated(CruiseLine::Norwegian)
    );
}

#[test]
fn a_change_that_does_not_hold_together_is_refused() {
    let good = any_new();
    let key = good.change.key.clone();
    let line = CruiseLine::Celebrity;
    let refused = |change: DayChange| {
        refusal(
            "Caribbean",
            &[search(line, SearchStatus::Read(vec![change]))],
        )
    };

    let mut other_day = good.clone();
    other_day.change.day = date("2026-12-01");
    assert_eq!(
        refused(other_day),
        SummaryError::ChangeOnAnotherDay {
            line,
            key: key.clone(),
            change_day: date("2026-12-01"),
        }
    );

    let mut bad_kind = good.clone();
    bad_kind.change.kind = ChangeKind::Changed;
    assert_eq!(
        refused(bad_kind),
        SummaryError::VersionsDoNotFitKind {
            line,
            key: key.clone()
        }
    );

    let mut neither = good.clone();
    neither.change.after = None;
    neither.after = None;
    assert_eq!(
        refused(neither),
        SummaryError::VersionsDoNotFitKind {
            line,
            key: key.clone()
        }
    );

    let mut missing = good.clone();
    missing.after = None;
    assert_eq!(
        refused(missing),
        SummaryError::RecordMissing {
            line,
            key: key.clone(),
            side: Side::After
        }
    );

    let mut unexpected = good.clone();
    unexpected.before = good.after.clone();
    assert_eq!(
        refused(unexpected),
        SummaryError::RecordUnexpected {
            line,
            key: key.clone(),
            side: Side::Before
        }
    );

    let mut other_sailing = good.clone();
    if let Some(record) = other_sailing.after.as_mut() {
        record.departure = date("2028-01-21");
    }
    assert_eq!(
        refused(other_sailing),
        SummaryError::RecordOfAnotherSailing {
            line,
            key: key.clone(),
            side: Side::After
        }
    );

    let mut other_line = good.clone();
    let mut record = good.after.clone().expect("A record");
    record.cruise_line = CruiseLine::Norwegian;
    other_line.change.key = record.key();
    other_line.after = Some(record.clone());
    assert_eq!(
        refused(other_line),
        SummaryError::RecordOfAnotherLine {
            line,
            key: record.key(),
            side: Side::After
        }
    );

    let changed_missing_before = {
        let mut change = changed(
            good.after.clone().expect("A record"),
            good.after.clone().expect("A record"),
        );
        change.before = None;
        change
    };
    assert_eq!(
        refused(changed_missing_before),
        SummaryError::RecordMissing {
            line,
            key,
            side: Side::Before
        }
    );
}
