//! What `summarize` refuses: an `Err`, never a panic, for input that does not hold together, with
//! a `Display` text for a person that starts with a capital.

use history::{Change, ChangeKind};
use sailing::{CruiseLine, FailureReason, Sailing};
use summary::{DayChange, SearchDay, SummaryError, summarize};

use crate::common::{
    TITLE, at, celebrity, changed_change, date, day, failed, january, new_change, no_check,
    norwegian, port, quiet, read, removed_change, report_day, sea,
};

/// A Celebrity sailing the refusal tests change.
fn beyond() -> Sailing {
    celebrity(
        "Celebrity Beyond",
        20,
        vec![day(20, vec![port("Nassau", None, at(16, 0))])],
    )
}

/// The same sailing with another departure hour, so that a changed pair differs.
fn beyond_later() -> Sailing {
    celebrity(
        "Celebrity Beyond",
        20,
        vec![day(20, vec![port("Nassau", None, at(17, 0))])],
    )
}

fn refused(title: &str, searches: &[SearchDay]) -> SummaryError {
    match summarize(title, report_day(), searches) {
        Err(error) => error,
        Ok(summary) => panic!("Expected a refusal, got {summary:?}"),
    }
}

/// A refusal's text is for a person and starts with a capital.
fn assert_sentence(error: &SummaryError) {
    let text = error.to_string();
    let first = text.chars().next().expect("The text is not empty");
    assert!(first.is_uppercase(), "{text:?} starts with a capital");
}

fn refuse_celebrity(change: DayChange) {
    let error = refused(TITLE, &[read(CruiseLine::Celebrity, vec![change])]);
    assert_sentence(&error);
}

#[test]
fn two_searches_of_one_line_are_refused() {
    let error = refused(
        TITLE,
        &[
            read(
                CruiseLine::Celebrity,
                vec![new_change(report_day(), &beyond())],
            ),
            quiet(CruiseLine::Celebrity),
        ],
    );
    assert_sentence(&error);
    // Whatever their status, a line has at most one search (D2).
    let error = refused(
        TITLE,
        &[
            no_check(CruiseLine::Norwegian),
            failed(CruiseLine::Norwegian, FailureReason::Refused, "Refused"),
        ],
    );
    assert_sentence(&error);
}

#[test]
fn a_change_of_another_day_is_refused() {
    refuse_celebrity(new_change(date(2026, 12, 1), &beyond()));
    refuse_celebrity(removed_change(date(2026, 12, 3), &beyond()));
    refuse_celebrity(changed_change(
        date(2025, 12, 2),
        &beyond(),
        &beyond_later(),
    ));
}

#[test]
fn a_new_change_with_a_before_or_without_an_after_is_refused() {
    let mut with_before_record = new_change(report_day(), &beyond());
    with_before_record.before = Some(beyond());
    refuse_celebrity(with_before_record);

    let mut without_after_record = new_change(report_day(), &beyond());
    without_after_record.after = None;
    refuse_celebrity(without_after_record);

    // New has no before, by number or by record.
    let mut with_before_number = new_change(report_day(), &beyond());
    with_before_number.change.before = Some(1);
    with_before_number.before = Some(beyond());
    refuse_celebrity(with_before_number);
}

#[test]
fn a_removed_change_with_an_after_or_without_a_before_is_refused() {
    let mut with_after_record = removed_change(report_day(), &beyond());
    with_after_record.after = Some(beyond());
    refuse_celebrity(with_after_record);

    let mut without_before_record = removed_change(report_day(), &beyond());
    without_before_record.before = None;
    refuse_celebrity(without_before_record);

    let mut with_after_number = removed_change(report_day(), &beyond());
    with_after_number.change.after = Some(4);
    with_after_number.after = Some(beyond());
    refuse_celebrity(with_after_number);
}

#[test]
fn a_changed_change_missing_a_record_is_refused() {
    let mut without_before = changed_change(report_day(), &beyond(), &beyond_later());
    without_before.before = None;
    refuse_celebrity(without_before);

    let mut without_after = changed_change(report_day(), &beyond(), &beyond_later());
    without_after.after = None;
    refuse_celebrity(without_after);

    let mut without_either = changed_change(report_day(), &beyond(), &beyond_later());
    without_either.before = None;
    without_either.after = None;
    refuse_celebrity(without_either);
}

#[test]
fn a_record_present_where_its_version_number_is_not_is_refused() {
    // The version numbers say there is no after, and a record is there.
    let mut change = changed_change(report_day(), &beyond(), &beyond_later());
    change.change.after = None;
    refuse_celebrity(change);

    let mut change = changed_change(report_day(), &beyond(), &beyond_later());
    change.change.before = None;
    refuse_celebrity(change);
}

#[test]
fn a_record_missing_where_its_version_number_is_there_is_refused() {
    let mut change = new_change(report_day(), &beyond());
    change.after = None;
    refuse_celebrity(change);
    let mut change = removed_change(report_day(), &beyond());
    change.before = None;
    refuse_celebrity(change);
}

#[test]
fn a_record_whose_key_is_not_the_changes_is_refused() {
    let other_ship = celebrity("Celebrity Apex", 20, vec![sea(20)]);
    let other_departure = celebrity("Celebrity Beyond", 21, vec![sea(21)]);
    for other in [other_ship, other_departure] {
        // The change's key is the sailing's; the record is another sailing's.
        let mut new = new_change(report_day(), &beyond());
        new.after = Some(other.clone());
        refuse_celebrity(new);

        let mut removed = removed_change(report_day(), &beyond());
        removed.before = Some(other.clone());
        refuse_celebrity(removed);

        let mut changed_before = changed_change(report_day(), &beyond(), &beyond_later());
        changed_before.before = Some(other.clone());
        refuse_celebrity(changed_before);

        let mut changed_after = changed_change(report_day(), &beyond(), &beyond_later());
        changed_after.after = Some(other);
        refuse_celebrity(changed_after);
    }
}

#[test]
fn a_change_whose_key_names_another_sailing_than_its_records_is_refused() {
    let mut change = new_change(report_day(), &beyond());
    change.change = Change {
        day: report_day(),
        key: celebrity("Celebrity Apex", 20, vec![sea(20)]).key(),
        kind: ChangeKind::New,
        before: None,
        after: Some(1),
    };
    refuse_celebrity(change);
}

#[test]
fn a_record_of_another_cruise_line_than_its_search_is_refused() {
    let prima = norwegian("Norwegian Prima", january(20), vec![sea(20)]);
    // The record and the change agree with each other, and not with the search they are under.
    let error = refused(
        TITLE,
        &[read(
            CruiseLine::Celebrity,
            vec![new_change(report_day(), &prima)],
        )],
    );
    assert_sentence(&error);
    let error = refused(
        TITLE,
        &[read(
            CruiseLine::Celebrity,
            vec![removed_change(report_day(), &prima)],
        )],
    );
    assert_sentence(&error);
    let error = refused(
        TITLE,
        &[read(
            CruiseLine::Norwegian,
            vec![new_change(report_day(), &beyond())],
        )],
    );
    assert_sentence(&error);
}

#[test]
fn a_title_empty_after_trimming_is_refused() {
    let searches = [read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &beyond())],
    )];
    for title in ["", " ", "   \t\n "] {
        let error = refused(title, &searches);
        assert_sentence(&error);
    }
    // Even when there would be no summary.
    assert_sentence(&refused("", &[]));
    assert_sentence(&refused(" ", &[quiet(CruiseLine::Celebrity)]));
}

#[test]
fn a_title_or_url_holding_a_control_character_is_refused() {
    // A newline in the subject would break the email's header; the text never names the character.
    let searches = [read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &beyond())],
    )];
    for title in ["Caribbean\nBcc: x", "Caribbean\r2028", "Caribbean\u{0}"] {
        let error = refused(title, &searches);
        assert_sentence(&error);
        assert!(!error.to_string().contains("Bcc"), "{error}");
        // Even when there would be no summary.
        assert_sentence(&refused(title, &[quiet(CruiseLine::Celebrity)]));
    }
    let mut url = no_check(CruiseLine::Norwegian);
    url.url.push('\n');
    let error = refused(TITLE, &[searches[0].clone(), url]);
    assert_sentence(&error);
    assert!(error.to_string().contains("Norwegian"), "{error}");
}

#[test]
fn a_refusal_in_one_search_is_a_refusal_whatever_the_others_hold() {
    let mut bad = new_change(report_day(), &beyond());
    bad.before = Some(beyond());
    let error = refused(
        TITLE,
        &[
            quiet(CruiseLine::Norwegian),
            read(
                CruiseLine::Celebrity,
                vec![new_change(report_day(), &beyond()), bad],
            ),
        ],
    );
    assert_sentence(&error);
}

#[test]
fn input_that_holds_together_is_accepted() {
    // The refusals are those the contract lists and no others: a sailing with no days, a title
    // with inner spaces, an unconfigured search beside a changed one.
    let bare = celebrity("Celebrity Beyond", 20, Vec::new());
    let searches = [
        read(CruiseLine::Celebrity, vec![new_change(report_day(), &bare)]),
        failed(CruiseLine::Norwegian, FailureReason::Incomplete, "Partial"),
    ];
    assert!(summarize("  A  B ", report_day(), &searches).is_ok());
}
