//! The subject: `ItineraryWatch: <title>: <n> change(s) on <YYYY-MM-DD>`, singular for one change
//! and plural otherwise, over every search's changes, with the title trimmed.

use sailing::{CruiseLine, FailureReason};
use summary::summarize;

use crate::common::{
    TITLE, celebrity, date, failed, january, new_change, norwegian, read, removed_change,
    report_day, sea, summary_of,
};

fn one_new(ship: &str, departs: u8) -> summary::DayChange {
    new_change(report_day(), &celebrity(ship, departs, vec![sea(departs)]))
}

#[test]
fn one_change_is_singular() {
    let searches = [read(
        CruiseLine::Celebrity,
        vec![one_new("Celebrity Beyond", 20)],
    )];
    assert_eq!(
        summary_of(&searches).subject,
        "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-02"
    );
}

#[test]
fn several_changes_are_plural() {
    let two = [read(
        CruiseLine::Celebrity,
        vec![
            one_new("Celebrity Beyond", 20),
            one_new("Celebrity Apex", 21),
        ],
    )];
    assert_eq!(
        summary_of(&two).subject,
        "ItineraryWatch: Caribbean 2028: 2 changes on 2026-12-02"
    );
}

#[test]
fn the_count_is_over_every_search() {
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![
                one_new("Celebrity Beyond", 20),
                one_new("Celebrity Apex", 21),
            ],
        ),
        read(
            CruiseLine::Norwegian,
            vec![removed_change(
                report_day(),
                &norwegian("Norwegian Prima", january(22), vec![sea(22)]),
            )],
        ),
    ];
    assert_eq!(
        summary_of(&searches).subject,
        "ItineraryWatch: Caribbean 2028: 3 changes on 2026-12-02"
    );
}

#[test]
fn a_failed_search_adds_no_change_to_the_count() {
    let searches = [
        read(CruiseLine::Celebrity, vec![one_new("Celebrity Beyond", 20)]),
        failed(
            CruiseLine::Norwegian,
            FailureReason::Refused,
            "The site refused us",
        ),
    ];
    assert_eq!(
        summary_of(&searches).subject,
        "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-02"
    );
}

#[test]
fn the_title_is_trimmed() {
    let searches = [read(
        CruiseLine::Celebrity,
        vec![one_new("Celebrity Beyond", 20)],
    )];
    for padded in [
        "  Caribbean 2028",
        "Caribbean 2028  ",
        "\t Caribbean 2028 \n",
    ] {
        let summary = summarize(padded, report_day(), &searches)
            .expect("The input holds together")
            .expect("The day has a summary");
        assert_eq!(
            summary.subject, "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-02",
            "For {padded:?}"
        );
        assert_eq!(
            summary.text.lines().next().map(str::trim),
            Some(TITLE),
            "The text opens with the title, for {padded:?}"
        );
    }
}

#[test]
fn the_date_is_the_days_with_its_zeros() {
    let searches = [read(
        CruiseLine::Celebrity,
        vec![new_change(
            date(2030, 5, 7),
            &celebrity("Celebrity Beyond", 20, vec![sea(20)]),
        )],
    )];
    let summary = summarize(TITLE, date(2030, 5, 7), &searches)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.subject,
        "ItineraryWatch: Caribbean 2028: 1 change on 2030-05-07"
    );
    assert_eq!(
        summary.text.lines().nth(1),
        Some("Changes found on 2030-05-07, UTC.")
    );
}

#[test]
fn a_title_with_inner_spaces_and_punctuation_is_kept_whole() {
    let searches = [read(
        CruiseLine::Celebrity,
        vec![one_new("Celebrity Beyond", 20)],
    )];
    let summary = summarize("  Mom's  50th: Aruba & back ", report_day(), &searches)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.subject,
        "ItineraryWatch: Mom's  50th: Aruba & back: 1 change on 2026-12-02"
    );
}
