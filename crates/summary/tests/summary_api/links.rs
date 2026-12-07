//! Sailing links (E0.8-T01-S03, E0.8-T06-S01): with a web origin each sailing's line is followed by
//! its page's URL, `<origin>/sailings/<id>`, on a line of its own; a sailing with no id gets none;
//! and with no origin the text is exactly what it was.

use std::collections::BTreeMap;

use history::Uuid;
use sailing::{CruiseLine, Sailing, SailingKey};
use summary::{SailingLinks, WebOrigin, WebOriginError, summarize, summarize_with_links};

use crate::common::{
    CELEBRITY_URL, FOOTER, NORWEGIAN_URL, TITLE, at, celebrity, changed_change, date, day, eclipse,
    january, lines_text, new_change, norwegian, port, quiet, read, removed_change, report_day, sea,
};

/// The ids the tests' sailings are given, as the data table's id items would name them.
const ECLIPSE_ID: &str = "3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13";
const BEYOND_ID: &str = "6f1c9a52-3b7e-4d08-8c41-0a5e2b9d7f13";
const PRIMA_ID: &str = "0b8e4d2a-7c1f-4a3e-b5d6-9e2f1a7c3b80";

fn origin(text: &str) -> WebOrigin {
    WebOrigin::parse(text).expect("An https origin")
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).expect("A UUID")
}

fn before() -> Sailing {
    eclipse(vec![day(
        21,
        vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
    )])
}

fn beyond() -> Sailing {
    celebrity("Celebrity Beyond", 20, vec![sea(21)])
}

fn prima() -> Sailing {
    norwegian(
        "Norwegian Prima",
        january(3),
        vec![day(3, vec![port("Miami, Florida", None, at(16, 0))])],
    )
}

/// Every test sailing's id.
fn all_ids() -> BTreeMap<SailingKey, Uuid> {
    BTreeMap::from([
        (before().key(), uuid(ECLIPSE_ID)),
        (beyond().key(), uuid(BEYOND_ID)),
        (prima().key(), uuid(PRIMA_ID)),
    ])
}

fn searches() -> [summary::SearchDay; 2] {
    let after = eclipse(vec![day(
        21,
        vec![port("Oranjestad, Aruba", at(8, 0), at(22, 0))],
    )]);
    [
        read(
            CruiseLine::Celebrity,
            vec![
                new_change(report_day(), &beyond()),
                changed_change(report_day(), &before(), &after),
            ],
        ),
        read(
            CruiseLine::Norwegian,
            vec![removed_change(report_day(), &prima())],
        ),
    ]
}

#[test]
fn with_no_origin_the_text_has_no_link() {
    let searches = searches();
    let summary = summarize_with_links(TITLE, report_day(), &searches, None)
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.text,
        lines_text(&[
            TITLE,
            "Changes found on 2026-12-02, UTC.",
            "",
            "Celebrity",
            CELEBRITY_URL,
            "Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)",
            "  2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm",
            "New: Celebrity Beyond, 2028-01-20 to 2028-01-21: 12 Night Southern Caribbean (EC12D059)",
            "",
            "Norwegian",
            NORWEGIAN_URL,
            "Removed: Norwegian Prima, 2028-01-03 to 2028-01-03: 9 Day Western Caribbean (NCL9)",
            "",
            FOOTER,
        ])
    );
    assert_eq!(Ok(Some(summary)), summarize(TITLE, report_day(), &searches));
}

#[test]
fn with_an_origin_each_sailing_is_followed_by_its_url_by_id_on_its_own_line() {
    let searches = searches();
    let origin = origin("https://example.com");
    let ids = all_ids();
    let by_id = SailingLinks {
        origin: &origin,
        ids: &ids,
    };
    let summary = summarize_with_links(TITLE, report_day(), &searches, Some(&by_id))
        .expect("The input holds together")
        .expect("The day has a summary");
    assert_eq!(
        summary.text,
        lines_text(&[
            TITLE,
            "Changes found on 2026-12-02, UTC.",
            "",
            "Celebrity",
            CELEBRITY_URL,
            "Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)",
            &format!("https://example.com/sailings/{ECLIPSE_ID}"),
            "  2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm",
            "New: Celebrity Beyond, 2028-01-20 to 2028-01-21: 12 Night Southern Caribbean (EC12D059)",
            &format!("https://example.com/sailings/{BEYOND_ID}"),
            "",
            "Norwegian",
            NORWEGIAN_URL,
            "Removed: Norwegian Prima, 2028-01-03 to 2028-01-03: 9 Day Western Caribbean (NCL9)",
            &format!("https://example.com/sailings/{PRIMA_ID}"),
            "",
            FOOTER,
        ])
    );
}

#[test]
fn a_sailing_with_no_id_gets_no_link_and_the_others_keep_theirs() {
    let searches = searches();
    let origin = origin("https://example.com");
    let mut ids = all_ids();
    ids.remove(&beyond().key());
    let by_id = SailingLinks {
        origin: &origin,
        ids: &ids,
    };
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&by_id))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    let lines: Vec<&str> = text.lines().collect();
    let at_new = lines
        .iter()
        .position(|line| line.starts_with("New: Celebrity Beyond"))
        .expect("The new sailing's line");
    assert_eq!(lines[at_new + 1], "", "{text}");
    assert_eq!(text.matches("https://example.com/sailings/").count(), 2);
    // With no id at all, the text is the one with no origin.
    let none = BTreeMap::new();
    let unlinked = SailingLinks {
        origin: &origin,
        ids: &none,
    };
    assert_eq!(
        summarize_with_links(TITLE, report_day(), &searches, Some(&unlinked)),
        summarize(TITLE, report_day(), &searches)
    );
}

#[test]
fn a_section_without_changes_has_no_link() {
    let searches = [quiet(CruiseLine::Norwegian), searches()[0].clone()];
    let origin = origin("https://example.com/");
    let ids = all_ids();
    let by_id = SailingLinks {
        origin: &origin,
        ids: &ids,
    };
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&by_id))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    assert!(text.contains("No changes.\n\n"), "{text}");
    assert_eq!(text.matches("https://example.com/sailings/").count(), 2);
    assert!(!text.contains("example.com//"), "{text}");
}

#[test]
fn no_link_holds_a_ships_name_or_a_date() {
    let ship = celebrity("Ñandú Star/Ω ~_-.", 5, vec![sea(5)]);
    let searches = [read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &ship)],
    )];
    let origin = origin("https://example.com:8443");
    let ids = BTreeMap::from([(ship.key(), uuid(ECLIPSE_ID))]);
    let by_id = SailingLinks {
        origin: &origin,
        ids: &ids,
    };
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&by_id))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    let url = format!("https://example.com:8443/sailings/{ECLIPSE_ID}");
    assert!(text.lines().any(|line| line == url), "{text}");
    assert!(!text.contains("/sailings/celebrity"), "{text}");
}

#[test]
fn a_removed_sailings_line_is_followed_by_its_url() {
    let searches = [read(
        CruiseLine::Norwegian,
        vec![removed_change(date(2026, 12, 2), &prima())],
    )];
    let origin = origin("https://example.com");
    let ids = all_ids();
    let by_id = SailingLinks {
        origin: &origin,
        ids: &ids,
    };
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&by_id))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    let lines: Vec<&str> = text.lines().collect();
    let at_removed = lines
        .iter()
        .position(|line| line.starts_with("Removed: "))
        .expect("A removed line");
    assert_eq!(
        lines[at_removed + 1],
        format!("https://example.com/sailings/{PRIMA_ID}")
    );
}

#[test]
fn an_origin_is_an_https_origin_and_a_trailing_slash_is_dropped() {
    for (text, want) in [
        ("https://example.com", "https://example.com"),
        ("https://example.com/", "https://example.com"),
        (
            "https://www.example.com:8443",
            "https://www.example.com:8443",
        ),
        ("https://example.com:443/", "https://example.com:443"),
    ] {
        assert_eq!(origin(text).as_str(), want, "{text}");
    }
    for (text, why) in [
        ("", WebOriginError::Empty),
        ("http://example.com", WebOriginError::NotHttps),
        ("example.com", WebOriginError::NotHttps),
        ("HTTPS://example.com", WebOriginError::NotHttps),
        (
            "https://example.com/app",
            WebOriginError::PathQueryOrFragment,
        ),
        ("https://example.com//", WebOriginError::PathQueryOrFragment),
        (
            "https://example.com?x=1",
            WebOriginError::PathQueryOrFragment,
        ),
        (
            "https://example.com/?x=1",
            WebOriginError::PathQueryOrFragment,
        ),
        (
            "https://example.com#top",
            WebOriginError::PathQueryOrFragment,
        ),
        ("https://user@example.com", WebOriginError::Userinfo),
        ("https://user:pass@example.com", WebOriginError::Userinfo),
        ("https://", WebOriginError::Host),
        ("https:///", WebOriginError::Host),
        ("https://exa mple.com", WebOriginError::Host),
        ("https://example.com ", WebOriginError::Host),
        ("https://127.0.0.1", WebOriginError::Host),
        ("https://10.0.0.1:8443/", WebOriginError::Host),
        ("https://[::1]", WebOriginError::Host),
        ("https://-example.com", WebOriginError::Host),
        ("https://example..com", WebOriginError::Host),
        ("https://example.com:", WebOriginError::Port),
        ("https://example.com:0", WebOriginError::Port),
        ("https://example.com:65536", WebOriginError::Port),
        ("https://example.com:80a", WebOriginError::Port),
        ("https://example.com:+80", WebOriginError::Port),
    ] {
        assert_eq!(WebOrigin::parse(text), Err(why), "{text}");
    }
}
