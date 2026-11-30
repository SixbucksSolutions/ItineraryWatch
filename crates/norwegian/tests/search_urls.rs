//! The shared table of search URL cases, `fixtures/norwegian/search-urls.json` (E0.5-T01-S02),
//! run through `canonical_search`. `infra/tests/test_searches.py` runs the same table through the
//! Python check `cdk synth` makes, so that the two cannot drift without a test failing. No test
//! makes a request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each case's `canonical` MUST be `canonical_search`'s answer**: its canonical form, or `null`
//!   when it refuses the URL.
//! - **Each case MUST also be `search_request`'s answer**: the request is built for exactly the
//!   URLs that have a form, and its three filters are the form's values.
//! - **A case marked `"synth": "refused"` MUST be one the adapter accepts**: synth's check is the
//!   stricter side, and refuses it though the reader would read it.

use std::path::PathBuf;

use norwegian::{canonical_search, search_request};
use serde_json::Value;

/// The table's cases.
fn cases() -> Vec<Value> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/norwegian/search-urls.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()));
    let table: Value = serde_json::from_str(&text).expect("The table is JSON");
    table["cases"]
        .as_array()
        .expect("The table has cases")
        .clone()
}

/// A case's string field.
fn text<'a>(case: &'a Value, field: &str) -> Option<&'a str> {
    case.get(field).and_then(Value::as_str)
}

#[test]
fn every_case_is_canonical_searchs_answer() {
    let cases = cases();
    assert!(cases.len() >= 50, "The table holds {} cases", cases.len());
    for case in &cases {
        let url = text(case, "url").expect("Each case has a URL");
        let expected = text(case, "canonical");
        match canonical_search(url) {
            Ok(canonical) => assert_eq!(Some(canonical.as_str()), expected, "{url:?}"),
            Err(error) => assert_eq!(expected, None, "{url:?} is refused: {error}"),
        }
    }
}

#[test]
fn every_case_is_search_requests_answer_too() {
    for case in &cases() {
        let url = text(case, "url").expect("Each case has a URL");
        let request = search_request(url);
        assert_eq!(
            request.is_ok(),
            text(case, "canonical").is_some(),
            "{url:?}: {:?}",
            request.map(|request| request.uri().to_string())
        );
    }
}

#[test]
fn the_forms_values_are_the_search_requests_filters() {
    let mut compared = 0;
    for case in &cases() {
        let url = text(case, "url").expect("Each case has a URL");
        let Some(canonical) = text(case, "canonical") else {
            continue;
        };
        let request = search_request(url).unwrap_or_else(|error| panic!("{url:?}: {error}"));
        let uri = request.uri().to_string();
        let (_, query) = uri.split_once('?').expect("The request has a query");
        // The request carries the filters in the site's order: destinations, dates, durations,
        // then the sort when the URL has one, then the reader's own parameters.
        let filters: Vec<&str> = query.split('&').take(3).collect();
        assert_eq!(
            canonical,
            format!("norwegian:{}", filters.join("&")),
            "{url:?}"
        );
        compared += 1;
    }
    assert!(compared >= 20, "Only {compared} cases were compared");
}

#[test]
fn the_cases_synth_refuses_are_ones_the_adapter_accepts() {
    let stricter: Vec<Value> = cases()
        .into_iter()
        .filter(|case| text(case, "synth").is_some())
        .collect();
    assert!(
        !stricter.is_empty(),
        "The table shows where synth is stricter"
    );
    for case in &stricter {
        let url = text(case, "url").expect("Each case has a URL");
        assert_eq!(text(case, "synth"), Some("refused"), "{url:?}");
        assert!(
            text(case, "canonical").is_some(),
            "{url:?} is read by the adapter"
        );
    }
}

#[test]
fn the_table_holds_both_answers_and_a_reason_for_each() {
    let cases = cases();
    let accepted = cases
        .iter()
        .filter(|case| text(case, "canonical").is_some());
    let refused = cases.iter().filter(|case| case["canonical"].is_null());
    assert!(accepted.count() >= 20);
    assert!(refused.count() >= 20);
    for case in &cases {
        let why = text(case, "why").expect("Each case says why");
        assert!(why.starts_with(char::is_uppercase), "{why}");
        let fields: Vec<&String> = case
            .as_object()
            .expect("A case is an object")
            .keys()
            .collect();
        assert!(
            fields
                .iter()
                .all(|field| ["url", "canonical", "why", "synth"].contains(&field.as_str())),
            "{fields:?}"
        );
    }
}

#[test]
fn every_canonical_form_in_the_table_is_in_the_documented_shape() {
    for case in &cases() {
        let Some(canonical) = text(case, "canonical") else {
            continue;
        };
        let rest = canonical
            .strip_prefix("norwegian:destinations=")
            .unwrap_or_else(|| panic!("{canonical}"));
        let (destinations, rest) = rest.split_once("&dates=").expect(canonical);
        let (dates, durations) = rest.split_once("&durations=").expect(canonical);
        for value in [destinations, dates, durations] {
            assert!(!value.is_empty(), "{canonical}");
            assert!(
                value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._~,%".contains(&byte)),
                "{canonical}"
            );
        }
        assert!(!canonical.contains("sort"), "{canonical}");
    }
}

#[test]
fn the_table_has_no_secret_looking_words() {
    // The fixtures README's check before a commit, run on this table.
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/norwegian/search-urls.json");
    let text = std::fs::read_to_string(path)
        .expect("The table is readable")
        .to_lowercase();
    for word in ["key", "token", "cookie", "secret"] {
        assert!(!text.contains(word), "The table holds `{word}`");
    }
}
