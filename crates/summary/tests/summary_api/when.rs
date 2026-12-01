//! When there is a summary (D7, D9): exactly when at least one search was read with at least one
//! change. A failure alone, a missing check, an unconfigured URL or a quiet read never makes one.

use sailing::{CruiseLine, FailureReason};
use summary::summarize;

use crate::common::{
    TITLE, celebrity, day, eclipse, failed, january, new_change, no_check, norwegian,
    not_configured, quiet, read, report_day, sea, summary_of,
};

fn a_new_sailing_change() -> summary::DayChange {
    new_change(
        report_day(),
        &celebrity("Celebrity Beyond", 20, vec![sea(20)]),
    )
}

#[test]
fn an_empty_watch_has_no_summary() {
    assert_eq!(summarize(TITLE, report_day(), &[]), Ok(None));
}

#[test]
fn a_quiet_day_has_no_summary() {
    let one = [quiet(CruiseLine::Celebrity)];
    assert_eq!(summarize(TITLE, report_day(), &one), Ok(None));
    let both = [quiet(CruiseLine::Celebrity), quiet(CruiseLine::Norwegian)];
    assert_eq!(summarize(TITLE, report_day(), &both), Ok(None));
}

#[test]
fn a_day_of_only_failures_has_no_summary_even_when_every_search_failed() {
    // A failure alone MUST NOT email a user (D9).
    let both = [
        failed(
            CruiseLine::Celebrity,
            FailureReason::Refused,
            "The site refused us",
        ),
        failed(
            CruiseLine::Norwegian,
            FailureReason::Unreachable,
            "No answer came",
        ),
    ];
    assert_eq!(summarize(TITLE, report_day(), &both), Ok(None));
    let one = [failed(
        CruiseLine::Norwegian,
        FailureReason::NotJson,
        "Not JSON",
    )];
    assert_eq!(summarize(TITLE, report_day(), &one), Ok(None));
}

#[test]
fn a_day_of_missing_checks_or_unconfigured_urls_has_no_summary() {
    let missing = [
        no_check(CruiseLine::Celebrity),
        no_check(CruiseLine::Norwegian),
    ];
    assert_eq!(summarize(TITLE, report_day(), &missing), Ok(None));
    let unconfigured = [
        not_configured(CruiseLine::Celebrity),
        not_configured(CruiseLine::Norwegian),
    ];
    assert_eq!(summarize(TITLE, report_day(), &unconfigured), Ok(None));
}

#[test]
fn mixed_quiet_and_unread_searches_have_no_summary() {
    for other in [
        failed(
            CruiseLine::Norwegian,
            FailureReason::Challenge,
            "A challenge",
        ),
        no_check(CruiseLine::Norwegian),
        not_configured(CruiseLine::Norwegian),
        quiet(CruiseLine::Norwegian),
    ] {
        let searches = [quiet(CruiseLine::Celebrity), other];
        assert_eq!(summarize(TITLE, report_day(), &searches), Ok(None));
    }
}

#[test]
fn one_changed_search_makes_a_summary_whatever_the_others_hold() {
    for other in [
        failed(
            CruiseLine::Norwegian,
            FailureReason::Challenge,
            "A challenge",
        ),
        no_check(CruiseLine::Norwegian),
        not_configured(CruiseLine::Norwegian),
        quiet(CruiseLine::Norwegian),
    ] {
        let searches = [
            read(CruiseLine::Celebrity, vec![a_new_sailing_change()]),
            other,
        ];
        assert!(
            summarize(TITLE, report_day(), &searches)
                .expect("The input holds together")
                .is_some()
        );
    }
}

#[test]
fn a_changed_search_listed_after_a_failed_one_still_makes_a_summary() {
    let searches = [
        failed(
            CruiseLine::Celebrity,
            FailureReason::Refused,
            "The site refused us",
        ),
        read(
            CruiseLine::Norwegian,
            vec![new_change(
                report_day(),
                &norwegian("Norwegian Prima", january(20), vec![sea(20)]),
            )],
        ),
    ];
    let summary = summary_of(&searches);
    assert!(summary.text.contains("Norwegian\n"));
    assert!(
        !summary.text.contains("Celebrity\nhttps://"),
        "A failed search has no section"
    );
}

#[test]
fn a_changed_sailing_alone_makes_a_summary() {
    let before = eclipse(vec![day(
        21,
        vec![crate::common::port("Oranjestad", None, None)],
    )]);
    let after = eclipse(vec![sea(21)]);
    let searches = [read(
        CruiseLine::Celebrity,
        vec![crate::common::changed_change(report_day(), &before, &after)],
    )];
    assert!(
        summarize(TITLE, report_day(), &searches)
            .expect("The input holds together")
            .is_some()
    );
}
