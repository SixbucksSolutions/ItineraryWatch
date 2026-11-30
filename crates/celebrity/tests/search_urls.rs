//! The shared table of search URL cases, `fixtures/celebrity/search-urls.json` (E0.4-T03-S01),
//! run through the adapter's `canonical_search`. `infra/tests/test_searches.py` runs the same
//! table through the Python check `cdk synth` makes, so that the two cannot drift without a test
//! failing. No test makes a request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each case's `canonical` MUST be the adapter's answer**: its canonical form, or `null` when
//!   it refuses the URL.
//! - **A case marked `"synth": "refused"` MUST be one the adapter accepts**: synth's check is the
//!   stricter side, and refuses it though the adapter would read it.

use std::path::PathBuf;

use celebrity::CelebrityAdapter;
use sailing::{Adapter, ReadError};
use serde_json::Value;

/// The table's cases.
fn cases() -> Vec<Value> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/celebrity/search-urls.json");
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
fn every_case_is_the_adapters_answer() {
    let cases = cases();
    assert!(cases.len() >= 50, "The table holds {} cases", cases.len());
    for case in &cases {
        let url = text(case, "url").expect("Each case has a URL");
        let expected = text(case, "canonical");
        match CelebrityAdapter.canonical_search(url) {
            Ok(canonical) => assert_eq!(Some(canonical.as_str()), expected, "{url}"),
            Err(ReadError::NotASearch(sentence)) => {
                assert_eq!(expected, None, "{url} is refused: {sentence}");
            }
            Err(ReadError::Failed(failure)) => {
                panic!("{url}: canonical_search never fails a read: {failure:?}")
            }
        }
    }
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
        assert_eq!(text(case, "synth"), Some("refused"), "{url}");
        assert!(
            text(case, "canonical").is_some(),
            "{url} is read by the adapter"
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
    }
}
