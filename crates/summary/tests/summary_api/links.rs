//! Sailing links (E0.8-T01-S03): with a web origin each sailing's line is followed by its history
//! page's URL on a line of its own, and with none the text is exactly what it was.

use sailing::CruiseLine;
use summary::{WebOrigin, WebOriginError, summarize, summarize_with_links};

use crate::common::{
    CELEBRITY_URL, FOOTER, NORWEGIAN_URL, TITLE, at, celebrity, changed_change, date, day, eclipse,
    january, lines_text, new_change, norwegian, port, quiet, read, removed_change, report_day, sea,
};

fn origin(text: &str) -> WebOrigin {
    WebOrigin::parse(text).expect("An https origin")
}

fn searches() -> [summary::SearchDay; 2] {
    let before = eclipse(vec![day(
        21,
        vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
    )]);
    let after = eclipse(vec![day(
        21,
        vec![port("Oranjestad, Aruba", at(8, 0), at(22, 0))],
    )]);
    let beyond = celebrity("Celebrity Beyond", 20, vec![sea(21)]);
    let prima = norwegian(
        "Norwegian Prima",
        january(3),
        vec![day(3, vec![port("Miami, Florida", None, at(16, 0))])],
    );
    [
        read(
            CruiseLine::Celebrity,
            vec![
                new_change(report_day(), &beyond),
                changed_change(report_day(), &before, &after),
            ],
        ),
        read(
            CruiseLine::Norwegian,
            vec![removed_change(report_day(), &prima)],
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
fn with_an_origin_each_sailing_is_followed_by_its_url_on_its_own_line() {
    let searches = searches();
    let origin = origin("https://example.com");
    let summary = summarize_with_links(TITLE, report_day(), &searches, Some(&origin))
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
            "https://example.com/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
            "  2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm",
            "New: Celebrity Beyond, 2028-01-20 to 2028-01-21: 12 Night Southern Caribbean (EC12D059)",
            "https://example.com/sailings/celebrity/Celebrity%20Beyond/2028-01-20",
            "",
            "Norwegian",
            NORWEGIAN_URL,
            "Removed: Norwegian Prima, 2028-01-03 to 2028-01-03: 9 Day Western Caribbean (NCL9)",
            "https://example.com/sailings/norwegian/Norwegian%20Prima/2028-01-03",
            "",
            FOOTER,
        ])
    );
}

#[test]
fn a_section_without_changes_has_no_link() {
    let searches = [quiet(CruiseLine::Norwegian), searches()[0].clone()];
    let origin = origin("https://example.com/");
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&origin))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    assert!(text.contains("No changes.\n\n"), "{text}");
    assert_eq!(text.matches("https://example.com/sailings/").count(), 2);
    assert!(!text.contains("example.com//"), "{text}");
}

#[test]
fn a_ships_name_is_one_percent_encoded_segment() {
    let ship = celebrity("Ñandú Star/Ω ~_-.", 5, vec![sea(5)]);
    let searches = [read(
        CruiseLine::Celebrity,
        vec![new_change(report_day(), &ship)],
    )];
    let origin = origin("https://example.com:8443");
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&origin))
        .expect("The input holds together")
        .expect("The day has a summary")
        .text;
    let url = "https://example.com:8443/sailings/celebrity/\
               %C3%91and%C3%BA%20Star%2F%CE%A9%20~_-./2028-01-05";
    assert!(text.lines().any(|line| line == url), "{text}");
}

#[test]
fn a_removed_sailings_line_is_followed_by_its_url() {
    let prima = norwegian("Norwegian Prima", january(3), vec![sea(3)]);
    let searches = [read(
        CruiseLine::Norwegian,
        vec![removed_change(date(2026, 12, 2), &prima)],
    )];
    let origin = origin("https://example.com");
    let text = summarize_with_links(TITLE, report_day(), &searches, Some(&origin))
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
        "https://example.com/sailings/norwegian/Norwegian%20Prima/2028-01-03"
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
