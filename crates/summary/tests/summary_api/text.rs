//! The whole text of a summary, exactly, for three full summaries: one like the contract's
//! example, one whose second section reads "No changes.", and one with a not-checked block.

use sailing::{CruiseLine, FailureReason};
use summary::summarize;

use crate::common::{
    CELEBRITY_URL, FOOTER, NORWEGIAN_URL, at, celebrity, changed_change, date, day, failed,
    january, lines_text, new_change, norwegian, port, quiet, read, removed_change, report_day,
    sailing, scenic, sea,
};

/// The Eclipse as the contract's example has it before the day's change.
fn eclipse_before() -> sailing::Sailing {
    celebrity(
        "Celebrity Eclipse",
        17,
        vec![
            day(17, vec![port("Fort Lauderdale, Florida", None, at(16, 0))]),
            day(21, vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))]),
            day(
                23,
                vec![
                    port("Kralendijk, Bonaire", at(8, 0), at(17, 0)),
                    port("Willemstad, Curaçao", at(18, 0), None),
                ],
            ),
        ],
    )
}

/// The Eclipse after it: Oranjestad leaves at 10:00pm, and Kralendijk is no longer called at.
fn eclipse_after() -> sailing::Sailing {
    celebrity(
        "Celebrity Eclipse",
        17,
        vec![
            day(17, vec![port("Fort Lauderdale, Florida", None, at(16, 0))]),
            day(21, vec![port("Oranjestad, Aruba", at(8, 0), at(22, 0))]),
            day(23, vec![port("Willemstad, Curaçao", at(18, 0), None)]),
        ],
    )
}

fn beyond() -> sailing::Sailing {
    sailing(
        CruiseLine::Celebrity,
        "Celebrity Beyond",
        january(20),
        ("BE09E001", "9 Night Eastern Caribbean"),
        vec![
            day(20, vec![port("Fort Lauderdale, Florida", None, at(16, 0))]),
            sea(21),
            day(29, vec![port("Fort Lauderdale, Florida", at(6, 0), None)]),
        ],
    )
}

#[test]
fn a_summary_like_the_contracts_example_is_exactly_its_text() {
    let searches = [
        // The new sailing is given first: the text puts changed before new.
        read(
            CruiseLine::Celebrity,
            vec![
                new_change(report_day(), &beyond()),
                changed_change(report_day(), &eclipse_before(), &eclipse_after()),
            ],
        ),
        quiet(CruiseLine::Norwegian),
    ];
    let summary = summarize("Caribbean 2028", report_day(), &searches)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.subject,
        "ItineraryWatch: Caribbean 2028: 2 changes on 2026-12-02"
    );
    assert_eq!(
        summary.text,
        lines_text(&[
            "Caribbean 2028",
            "Changes found on 2026-12-02, UTC.",
            "",
            "Celebrity",
            CELEBRITY_URL,
            "Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)",
            "  2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm",
            "  2028-01-23: removed Kralendijk, Bonaire, arrives 8:00am, departs 5:00pm",
            "New: Celebrity Beyond, 2028-01-20 to 2028-01-29: 9 Night Eastern Caribbean (BE09E001)",
            "",
            "Norwegian",
            NORWEGIAN_URL,
            "No changes.",
            "",
            FOOTER,
        ])
    );
}

#[test]
fn a_summary_of_two_lines_with_a_quiet_section_is_exactly_its_text() {
    let prima = norwegian(
        "Norwegian Prima",
        january(3),
        vec![
            day(3, vec![port("Miami, Florida", None, at(16, 0))]),
            sea(4),
            day(10, vec![port("Miami, Florida", at(7, 0), None)]),
        ],
    );
    let searches = [
        read(
            CruiseLine::Norwegian,
            vec![removed_change(date(2030, 5, 7), &prima)],
        ),
        quiet(CruiseLine::Celebrity),
    ];
    let summary = summarize("Winter Escape", date(2030, 5, 7), &searches)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.subject,
        "ItineraryWatch: Winter Escape: 1 change on 2030-05-07"
    );
    assert_eq!(
        summary.text,
        lines_text(&[
            "Winter Escape",
            "Changes found on 2030-05-07, UTC.",
            "",
            "Norwegian",
            NORWEGIAN_URL,
            "Removed: Norwegian Prima, 2028-01-03 to 2028-01-10: 9 Day Western Caribbean (NCL9)",
            "",
            "Celebrity",
            CELEBRITY_URL,
            "No changes.",
            "",
            FOOTER,
        ])
    );
}

#[test]
fn a_summary_with_a_not_checked_block_is_exactly_its_text() {
    let canal = celebrity(
        "Celebrity Apex",
        5,
        vec![
            day(5, vec![port("Fort Lauderdale, Florida", None, at(16, 0))]),
            day(
                9,
                vec![
                    scenic("Panama Canal", at(6, 0), at(15, 0)),
                    port("Colón, Panama", at(17, 0), at(21, 0)),
                ],
            ),
        ],
    );
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![new_change(report_day(), &canal)],
        ),
        failed(
            CruiseLine::Norwegian,
            FailureReason::Refused,
            "The site refused the request with a 403 and a block page",
        ),
    ];
    let summary = summarize("Panama run", report_day(), &searches)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.subject,
        "ItineraryWatch: Panama run: 1 change on 2026-12-02"
    );
    assert_eq!(
        summary.text,
        lines_text(&[
            "Panama run",
            "Changes found on 2026-12-02, UTC.",
            "",
            "Celebrity",
            CELEBRITY_URL,
            "New: Celebrity Apex, 2028-01-05 to 2028-01-09: 12 Night Southern Caribbean (EC12D059)",
            "",
            "Not checked today:",
            "- Norwegian: couldn't be checked today (the site refused the request).",
            "",
            FOOTER,
        ])
    );
}

#[test]
fn the_text_uses_unix_line_ends_and_ends_with_one_newline() {
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![new_change(report_day(), &beyond())],
        ),
        quiet(CruiseLine::Norwegian),
    ];
    let text = crate::common::text_of(&searches);
    assert!(!text.contains('\r'));
    assert!(text.ends_with(&format!("{FOOTER}\n")));
    assert!(!text.ends_with("\n\n"));
    assert!(!text.starts_with('\n'));
}

#[test]
fn only_the_detail_lines_are_indented() {
    let searches = [
        read(
            CruiseLine::Celebrity,
            vec![changed_change(
                report_day(),
                &eclipse_before(),
                &eclipse_after(),
            )],
        ),
        quiet(CruiseLine::Norwegian),
    ];
    let text = crate::common::text_of(&searches);
    for line in text.lines() {
        if line.starts_with(' ') {
            assert!(
                line.starts_with("  20"),
                "An indented line is a detail line, with two spaces: {line:?}"
            );
        }
    }
    assert_eq!(
        text.lines().filter(|line| line.starts_with("  ")).count(),
        2
    );
}
