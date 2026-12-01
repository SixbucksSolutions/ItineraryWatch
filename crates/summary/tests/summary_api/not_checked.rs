//! The "Not checked today:" block: the words for each way a search can go unread, and a failure's
//! `detail`, which MUST NOT be shown (D9).

use sailing::{CruiseLine, FailureReason};

use crate::common::{
    FOOTER, celebrity, failed, new_change, no_check, not_configured, read, report_day, sea,
    summary_of, text_of,
};

/// A Celebrity search with one change, so that the day has a summary.
fn changed_celebrity() -> sailing::Sailing {
    celebrity("Celebrity Beyond", 20, vec![sea(20)])
}

fn text_with_unread(unread: summary::SearchDay) -> String {
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![new_change(report_day(), &changed_celebrity())],
        ),
        unread,
    ];
    text_of(&searches)
}

/// The lines after the section: the block's own lines, up to the footer.
fn block_of(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|line| *line == "Not checked today:")
        .expect("The text holds the block");
    lines[start..].to_vec()
}

#[test]
fn an_unconfigured_search_is_listed_with_its_words() {
    let text = text_with_unread(not_configured(CruiseLine::Norwegian));
    assert_eq!(
        block_of(&text),
        [
            "Not checked today:",
            "- Norwegian: this search is not one ItineraryWatch checks yet.",
            "",
            FOOTER,
        ]
    );
}

#[test]
fn a_search_with_no_check_is_listed_with_its_words() {
    let text = text_with_unread(no_check(CruiseLine::Norwegian));
    assert_eq!(
        block_of(&text),
        [
            "Not checked today:",
            "- Norwegian: no check ran today.",
            "",
            FOOTER
        ]
    );
}

#[test]
fn a_failed_search_is_listed_with_words_for_its_reason() {
    let text = text_with_unread(failed(
        CruiseLine::Norwegian,
        FailureReason::Refused,
        "The site refused the request with a 403",
    ));
    assert_eq!(
        block_of(&text),
        [
            "Not checked today:",
            "- Norwegian: couldn't be checked today (the site refused the request).",
            "",
            FOOTER,
        ]
    );
    let text = text_with_unread(failed(
        CruiseLine::Norwegian,
        FailureReason::OtherMarket,
        "The site answered for the UK",
    ));
    assert_eq!(
        block_of(&text),
        [
            "Not checked today:",
            "- Norwegian: couldn't be checked today (the site answered for another market).",
            "",
            FOOTER,
        ]
    );
}

#[test]
fn the_names_are_those_of_the_line() {
    // Celebrity unread beside a changed Norwegian.
    let searches = [
        not_configured(CruiseLine::Celebrity),
        read(
            CruiseLine::Norwegian,
            vec![new_change(
                report_day(),
                &crate::common::norwegian(
                    "Norwegian Prima",
                    crate::common::january(20),
                    vec![sea(20)],
                ),
            )],
        ),
    ];
    let text = text_of(&searches);
    assert_eq!(
        block_of(&text),
        [
            "Not checked today:",
            "- Celebrity: this search is not one ItineraryWatch checks yet.",
            "",
            FOOTER,
        ]
    );
}

#[test]
fn every_reason_has_its_own_lowercase_words_and_never_the_detail() {
    const ALL: [FailureReason; 13] = [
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
    let detail = "Secret-detail-marker 4242 from the response body";
    let mut seen = Vec::new();
    for reason in ALL {
        let searches = [
            read(
                CruiseLine::Celebrity,
                vec![new_change(report_day(), &changed_celebrity())],
            ),
            failed(CruiseLine::Norwegian, reason, detail),
        ];
        let summary = summary_of(&searches);
        assert!(
            !summary.text.contains("Secret-detail-marker"),
            "{reason:?} shows its detail"
        );
        assert!(
            !summary.text.contains("4242"),
            "{reason:?} shows its detail"
        );
        assert!(!summary.subject.contains("Secret-detail-marker"));
        let line = block_of(&summary.text)[1].to_owned();
        let words = line
            .strip_prefix("- Norwegian: couldn't be checked today (")
            .and_then(|rest| rest.strip_suffix(")."))
            .unwrap_or_else(|| panic!("{reason:?} has the failed form: {line:?}"))
            .to_owned();
        assert!(!words.is_empty(), "{reason:?} has words");
        assert!(
            !words.chars().any(char::is_uppercase),
            "{reason:?}'s words are lowercase: {words:?}"
        );
        assert!(
            !words.contains(['(', ')', '\n']),
            "{reason:?}'s words are plain: {words:?}"
        );
        assert!(
            !seen.contains(&words),
            "{reason:?}'s words {words:?} repeat another reason's"
        );
        seen.push(words);
    }
    assert_eq!(seen.len(), ALL.len());
}

#[test]
fn a_day_with_every_search_read_has_no_block_and_no_extra_blank_line() {
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![new_change(report_day(), &changed_celebrity())],
        ),
        crate::common::quiet(CruiseLine::Norwegian),
    ];
    let text = text_of(&searches);
    assert!(!text.contains("Not checked today:"));
    assert!(!text.contains("\n\n\n"), "No two blank lines run together");
    assert!(text.ends_with(&format!("\n\n{FOOTER}\n")));
}
