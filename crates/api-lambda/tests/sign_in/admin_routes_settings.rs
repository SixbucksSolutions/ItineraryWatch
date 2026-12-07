//! `GET` and `PATCH /admin/settings` (E0.9-T02-S01; D147, 4 and 5, D150, D152): the defaults, the
//! stored values, a `PATCH` that replaces them whole, and a `400` of its own for each way a body is
//! refused.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **No item means the defaults**, `{"reminderDays": 7, "pausedLines": []}` (D147, 4).
//! - **A `PATCH` is the whole settings** and replaces the item whole; the answer is the stored
//!   settings, as `GET` gives them.
//! - **Each `store::SettingsError` has its own code** (D150): the answer's words are the API's, hold
//!   no part of the input, and are not the store's text.
//! - **An item the store cannot read is a `500`** on every route that reads the settings, for an
//!   admin; a non-admin still gets the one 404 (D113).

use aws_sdk_dynamodb::types::AttributeValue;
use serde_json::{Value, json};
use store::{MemorySettingsStore, SettingsStore};

use crate::admin_routes_support::{MARK, admin};
use crate::common::{Harness, Reply, Token, request};

/// The defaults, as `GET` answers them with no item.
fn defaults() -> Value {
    json!({"reminderDays": 7, "pausedLines": []})
}

/// A settings item with the keys and the two fields given, the way a hand-made one in the table
/// would be.
fn item(fields: &[(&str, AttributeValue)]) -> std::collections::HashMap<String, AttributeValue> {
    let mut item = std::collections::HashMap::from([
        ("pk".to_owned(), AttributeValue::S("SETTINGS".to_owned())),
        ("sk".to_owned(), AttributeValue::S("META".to_owned())),
    ]);
    item.extend(
        fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone())),
    );
    item
}

/// Items that break the layout: a field missing, a field of the wrong type, a line that is not
/// supported, a field the layout does not list.
fn malformed_items() -> Vec<std::collections::HashMap<String, AttributeValue>> {
    vec![
        item(&[]),
        item(&[("reminderDays", AttributeValue::Null(true))]),
        item(&[
            ("reminderDays", AttributeValue::S("seven".to_owned())),
            ("pausedLines", AttributeValue::L(vec![])),
        ]),
        item(&[
            ("reminderDays", AttributeValue::N("99".to_owned())),
            ("pausedLines", AttributeValue::L(vec![])),
        ]),
        item(&[
            ("reminderDays", AttributeValue::N("7".to_owned())),
            (
                "pausedLines",
                AttributeValue::L(vec![AttributeValue::S("royal".to_owned())]),
            ),
        ]),
        item(&[
            ("reminderDays", AttributeValue::N("7".to_owned())),
            ("pausedLines", AttributeValue::L(vec![])),
            ("extra", AttributeValue::S("x".to_owned())),
        ]),
    ]
}

// `GET`.

/// **D147, 4: no item is the defaults**, 7 days and no line paused, with `private, no-store`.
#[test]
fn get_with_no_item_answers_the_defaults() {
    let mut harness = Harness::new();

    let reply = harness.admin_get("/admin/settings");

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(reply.json(), defaults());
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    assert_eq!(harness.settings.item(), None, "A read stored an item");
}

/// **The stored settings are what `GET` answers**, the lines in `CruiseLine`'s order.
#[test]
fn get_answers_the_stored_settings() {
    let mut harness = Harness::new();
    harness.set_settings(None, &[sailing::CruiseLine::Norwegian]);

    let reply = harness.admin_get("/admin/settings");

    assert_eq!(
        reply.json(),
        json!({"reminderDays": null, "pausedLines": ["norwegian"]})
    );
}

// `PATCH`.

/// **A valid body replaces the settings whole and answers them**; a later `GET` and the store hold
/// the same.
#[test]
fn a_valid_patch_replaces_the_settings_and_answers_them() {
    let mut harness = Harness::new();

    let reply = harness.admin_patch(r#"{"reminderDays": 14, "pausedLines": ["norwegian"]}"#);

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let expected = json!({"reminderDays": 14, "pausedLines": ["norwegian"]});
    assert_eq!(reply.json(), expected);
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    assert_eq!(harness.admin_get("/admin/settings").json(), expected);
    assert_eq!(
        harness
            .settings
            .settings()
            .expect("The store reads")
            .to_json(),
        expected
    );

    // A second whole body replaces the first: nothing of it is kept.
    let second = harness.admin_patch(r#"{"reminderDays": 2, "pausedLines": []}"#);
    assert_eq!(second.json(), json!({"reminderDays": 2, "pausedLines": []}));
    assert_eq!(
        harness.admin_get("/admin/settings").json(),
        json!({"reminderDays": 2, "pausedLines": []})
    );
}

/// **`null` is never, and 1 and 30 are the ends of the range**, all accepted.
#[test]
fn null_one_and_thirty_are_accepted() {
    let mut harness = Harness::new();
    for (sent, answered) in [
        (json!(null), json!(null)),
        (json!(1), json!(1)),
        (json!(30), json!(30)),
    ] {
        let body = json!({"reminderDays": sent, "pausedLines": []}).to_string();

        let reply = harness.admin_patch(&body);

        assert_eq!(reply.status(), 200, "{body} gave {}", reply.body());
        assert_eq!(reply.json()["reminderDays"], answered, "{body}");
    }
}

/// **Both lines may be paused, and the answer lists them in the lines' own order** whatever order
/// the body gave.
#[test]
fn both_lines_paused_are_answered_in_the_lines_order() {
    let mut harness = Harness::new();

    let reply =
        harness.admin_patch(r#"{"reminderDays": 7, "pausedLines": ["norwegian", "celebrity"]}"#);

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json()["pausedLines"],
        json!(["celebrity", "norwegian"])
    );
}

/// A body that `PATCH` refuses, the code it gets, and the text its words MUST name.
struct Refused {
    what: &'static str,
    body: Option<String>,
    code: &'static str,
    names: &'static [&'static str],
}

/// A refused body, made as [`refused_bodies`] lists them.
fn refused(
    what: &'static str,
    body: Option<&str>,
    code: &'static str,
    names: &'static [&'static str],
) -> Refused {
    Refused {
        what,
        body: body.map(str::to_owned),
        code,
        names,
    }
}

/// Each way a body is refused, with its code (D150) and what the words name. **Every input holds
/// [`MARK`]** where it can, so that an answer echoing it is found.
fn refused_bodies() -> Vec<Refused> {
    let mut all = not_an_object();
    all.extend(fields());
    all.extend(values());
    all
}

/// Bodies that are no JSON object: `invalid_body`.
fn not_an_object() -> Vec<Refused> {
    vec![
        refused("no body", None, "invalid_body", &["object"]),
        refused("an empty body", Some(""), "invalid_body", &["object"]),
        refused(
            "text that is not JSON",
            Some("zz-marker not json {"),
            "invalid_body",
            &["object"],
        ),
        refused("an array", Some("[]"), "invalid_body", &["object"]),
        refused(
            "an array holding the marker",
            Some(r#"["zz-marker"]"#),
            "invalid_body",
            &["object"],
        ),
        refused(
            "a string",
            Some(r#""zz-marker""#),
            "invalid_body",
            &["object"],
        ),
        refused("a number", Some("7"), "invalid_body", &["object"]),
        refused("null", Some("null"), "invalid_body", &["object"]),
    ]
}

/// Bodies whose fields are missing, unknown or of the wrong type.
fn fields() -> Vec<Refused> {
    vec![
        refused(
            "no reminderDays",
            Some(r#"{"pausedLines": []}"#),
            "missing_field",
            &["reminderDays"],
        ),
        refused(
            "no pausedLines",
            Some(r#"{"reminderDays": 7}"#),
            "missing_field",
            &["pausedLines"],
        ),
        refused(
            "an unknown field",
            Some(r#"{"reminderDays": 7, "pausedLines": [], "zz-marker-field": 1}"#),
            "unknown_field",
            &["reminderDays", "pausedLines"],
        ),
        refused(
            "reminderDays as text",
            Some(r#"{"reminderDays": "zz-marker-days", "pausedLines": []}"#),
            "wrong_type",
            &["reminderDays"],
        ),
        refused(
            "reminderDays as a boolean",
            Some(r#"{"reminderDays": true, "pausedLines": []}"#),
            "wrong_type",
            &["reminderDays"],
        ),
        refused(
            "reminderDays as an array",
            Some(r#"{"reminderDays": [7], "pausedLines": []}"#),
            "wrong_type",
            &["reminderDays"],
        ),
        refused(
            "reminderDays with a fraction",
            Some(r#"{"reminderDays": 7.5, "pausedLines": []}"#),
            "wrong_type",
            &["reminderDays"],
        ),
        refused(
            "pausedLines as text",
            Some(r#"{"reminderDays": 7, "pausedLines": "zz-marker-lines"}"#),
            "wrong_type",
            &["pausedLines"],
        ),
        refused(
            "pausedLines as null",
            Some(r#"{"reminderDays": 7, "pausedLines": null}"#),
            "wrong_type",
            &["pausedLines"],
        ),
        refused(
            "pausedLines as an object",
            Some(r#"{"reminderDays": 7, "pausedLines": {"zz-marker": 1}}"#),
            "wrong_type",
            &["pausedLines"],
        ),
        refused(
            "a number among the lines",
            Some(r#"{"reminderDays": 7, "pausedLines": [1]}"#),
            "wrong_type",
            &["pausedLines"],
        ),
    ]
}

/// Bodies whose values are out of range, unsupported or repeated.
fn values() -> Vec<Refused> {
    vec![
        refused(
            "reminderDays 0",
            Some(r#"{"reminderDays": 0, "pausedLines": []}"#),
            "reminder_days_out_of_range",
            &["1", "30"],
        ),
        refused(
            "reminderDays 31",
            Some(r#"{"reminderDays": 31, "pausedLines": []}"#),
            "reminder_days_out_of_range",
            &["1", "30"],
        ),
        refused(
            "reminderDays -1",
            Some(r#"{"reminderDays": -1, "pausedLines": []}"#),
            "reminder_days_out_of_range",
            &["1", "30"],
        ),
        refused(
            "reminderDays 256",
            Some(r#"{"reminderDays": 256, "pausedLines": []}"#),
            "reminder_days_out_of_range",
            &["1", "30"],
        ),
        refused(
            "an unsupported line",
            Some(r#"{"reminderDays": 7, "pausedLines": ["zz-marker-line"]}"#),
            "unsupported_line",
            &["supported"],
        ),
        refused(
            "a supported line in another case",
            Some(r#"{"reminderDays": 7, "pausedLines": ["Celebrity"]}"#),
            "unsupported_line",
            &["supported"],
        ),
        refused(
            "an empty line",
            Some(r#"{"reminderDays": 7, "pausedLines": [""]}"#),
            "unsupported_line",
            &["supported"],
        ),
        refused(
            "a line twice",
            Some(r#"{"reminderDays": 7, "pausedLines": ["norwegian", "norwegian"]}"#),
            "duplicate_line",
            &["norwegian"],
        ),
        refused(
            "the other line twice",
            Some(r#"{"reminderDays": 7, "pausedLines": ["celebrity", "norwegian", "celebrity"]}"#),
            "duplicate_line",
            &["celebrity"],
        ),
    ]
}

/// What `PATCH /admin/settings` answers to `body`, as an admin.
fn patch(harness: &mut Harness, body: Option<&str>) -> Reply {
    harness.call("PATCH", "/admin/settings", Some(&admin()), body)
}

/// **D150: each refused body is a `400` with its own code**, and its words name what the table in
/// the story says.
#[test]
fn each_refused_body_is_a_400_with_its_own_code_and_words() {
    let mut harness = Harness::new();
    for refused in refused_bodies() {
        let reply = patch(&mut harness, refused.body.as_deref());

        reply.assert_error(400, refused.code);
        let message = reply.json()["message"]
            .as_str()
            .expect("A message")
            .to_owned();
        for name in refused.names {
            assert!(
                message.contains(name),
                "{}: the words `{message}` do not name `{name}`",
                refused.what
            );
        }
    }
}

/// **D150: the refused bodies' codes are all of the codes the story lists**, each of them tried,
/// so that no case is answered with another's code.
#[test]
fn the_codes_cover_every_case_of_the_table() {
    let mut codes: Vec<&str> = refused_bodies()
        .iter()
        .map(|refused| refused.code)
        .collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(
        codes,
        [
            "duplicate_line",
            "invalid_body",
            "missing_field",
            "reminder_days_out_of_range",
            "unknown_field",
            "unsupported_line",
            "wrong_type",
        ]
    );
}

/// **D150: no `400` echoes its input**, and none says the store's own text: not the marked field,
/// line or value, not the body's text, and not the layout's wording.
#[test]
fn no_400_echoes_its_input_or_the_stores_words() {
    let mut harness = Harness::new();
    for refused in refused_bodies() {
        let reply = patch(&mut harness, refused.body.as_deref());

        assert_eq!(reply.status(), 400, "{}", refused.what);
        assert!(
            !reply.body().contains(MARK),
            "{}: the answer echoes its input: {}",
            refused.what,
            reply.body()
        );
        assert!(
            !reply.body().contains("layout"),
            "{}: the answer is the store's text: {}",
            refused.what,
            reply.body()
        );
    }
}

/// **A body that is not text is a `400` `invalid_body`**, and says nothing of its bytes.
#[test]
fn a_body_of_bytes_that_are_not_text_is_invalid_body() {
    let mut harness = Harness::new();
    let mut request = request("PATCH", "/admin/settings", Some(&admin()), None);
    request.body = Some(vec![0xff, 0xfe, 0x7b, 0x7d]);

    let reply = harness.send(&request);

    reply.assert_error(400, "invalid_body");
}

/// **A refused `PATCH` changes nothing**: the settings stored before it are the settings after.
#[test]
fn a_refused_patch_leaves_the_settings_as_they_were() {
    let mut harness = Harness::new();
    harness.admin_patch(r#"{"reminderDays": 14, "pausedLines": ["norwegian"]}"#);
    let before = harness.settings.item().cloned();
    assert!(before.is_some(), "The first PATCH stored nothing");

    for refused in refused_bodies() {
        patch(&mut harness, refused.body.as_deref()).assert_error(400, refused.code);
    }

    assert_eq!(harness.settings.item().cloned(), before);
    assert_eq!(
        harness.admin_get("/admin/settings").json(),
        json!({"reminderDays": 14, "pausedLines": ["norwegian"]})
    );
}

/// **A `PATCH` that is the first write stores the item, and a refused first one stores none.**
#[test]
fn a_refused_first_patch_stores_no_item() {
    let mut harness = Harness::new();

    patch(
        &mut harness,
        Some(r#"{"reminderDays": 0, "pausedLines": []}"#),
    )
    .assert_error(400, "reminder_days_out_of_range");

    assert_eq!(harness.settings.item(), None);
}

// Unreadable settings.

/// **A settings item that breaks the layout is a `500` with no detail on every route that reads
/// it**, for an admin: the answer never falls back to the defaults, which would show a paused
/// line as running.
#[test]
fn an_unreadable_settings_item_is_a_500_on_every_route_that_reads_it() {
    for item in malformed_items() {
        let mut harness = Harness::new();
        harness.settings = MemorySettingsStore::with_item(item);
        for path in ["/admin/settings", "/admin/searches", "/admin/lines"] {
            let reply = harness.admin_get(path);

            reply.assert_error(500, "internal_error");
            assert!(
                !reply.body().contains("SETTINGS") && !reply.body().contains("META"),
                "{path} gave the item's keys: {}",
                reply.body()
            );
        }
    }
}

/// **D113: a non-admin still gets the one 404 over an unreadable item**, never the `500`, so that
/// no one else can tell the item or the routes exist.
#[test]
fn a_non_admin_gets_the_404_over_an_unreadable_item() {
    let mut harness = Harness::new();
    harness.settings = MemorySettingsStore::with_item(item(&[]));
    for path in ["/admin/settings", "/admin/searches", "/admin/lines"] {
        let unknown = harness.get("/nowhere", Some(&Token::alice()));
        let reply = harness.get(path, Some(&Token::alice()));

        assert_eq!(reply.0, unknown.0, "{path}");
        reply.assert_error(404, "not_found");
    }
}
