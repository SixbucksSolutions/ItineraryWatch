//! Integration tests of the `watch` crate's public API: the records' checks, the contract's
//! alert state, and `MemoryWatchStore`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use history::{SearchId, UtcSeconds};
use report::CruiseLine;
use sailing::Date;
use serde_json::json;
use watch::{
    AlertState, Claim, DayResult, EmailAddress, MemoryWatchError, MemoryWatchStore, Outcome, Owner,
    OwnerClaim, Recipient, RecordError, ResultWrite, Search, SendResult, UnreadableWatch, Watch,
    WatchId, WatchStore, hide_addresses,
};

const CELEBRITY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11|visiting:CARI";
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028";

fn day(text: &str) -> Date {
    text.parse().expect("A real date")
}

fn id(text: &str) -> WatchId {
    WatchId::new(text).expect("A real id")
}

fn email(text: &str) -> EmailAddress {
    EmailAddress::new(text).expect("A real address")
}

fn recipient(text: &str, zone: Option<&str>) -> Recipient {
    Recipient::new(email(text), zone.map(str::to_owned)).expect("A recipient")
}

fn watch(name: &str) -> Watch {
    Watch::new(
        id(name),
        "Jan 2028 (Caribbean)",
        vec![
            Search::new(CruiseLine::Celebrity, CELEBRITY).expect("A search"),
            Search::new(CruiseLine::Norwegian, NORWEGIAN).expect("A search"),
        ],
        vec![
            recipient("one@example.com", Some("Europe/Berlin")),
            recipient("two@example.com", None),
        ],
    )
    .expect("A watch")
}

mod ids {
    use super::*;

    #[test]
    fn a_slug_of_one_to_sixty_four_lowercase_characters_is_an_id() {
        for text in ["a", "jan-2028", "0", "-", &"a".repeat(64)] {
            assert_eq!(WatchId::new(text).expect(text).as_str(), text);
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for text in [
            "",
            "A",
            "jan 2028",
            "jan_2028",
            "a#b",
            "a/b",
            "é",
            "a\n",
            &"a".repeat(65),
        ] {
            assert!(WatchId::new(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn an_id_is_checked_when_read() {
        assert!(serde_json::from_value::<WatchId>(json!("ok-1")).is_ok());
        assert!(serde_json::from_value::<WatchId>(json!("No")).is_err());
        assert_eq!(
            serde_json::to_value(id("ok-1")).expect("JSON"),
            json!("ok-1")
        );
    }
}

mod addresses {
    use super::*;

    #[test]
    fn a_plain_address_is_accepted_and_read_only_through_expose() {
        assert_eq!(
            email("a.b+c@mail.example.com").expose(),
            "a.b+c@mail.example.com"
        );
    }

    #[test]
    fn a_malformed_address_is_refused() {
        for text in [
            "",
            "a",
            "@example.com",
            "a@",
            "a@example",
            "a@@example.com",
            "a@b@example.com",
            "a b@example.com",
            "a@exa mple.com",
            "a@.example.com",
            "a@example.com.",
            " a@example.com",
            "a@example.com\n",
        ] {
            assert!(EmailAddress::new(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn no_text_of_an_address_or_its_error_shows_it() {
        let address = email("secret@example.com");
        assert_eq!(format!("{address:?}"), "EmailAddress(..)");
        assert_eq!(format!("{address:#?}"), "EmailAddress(..)");
        let recipient = recipient("secret@example.com", Some("Europe/Berlin"));
        assert!(!format!("{recipient:?}").contains("secret"));
        let owner = Owner::new(address, None).expect("An owner");
        assert!(!format!("{owner:?}").contains("secret"));
        let error = EmailAddress::new("secret@nodot").expect_err("Refused");
        assert!(!error.to_string().contains("secret"));
        assert!(!format!("{error:?}").contains("secret"));
        let error =
            serde_json::from_value::<EmailAddress>(json!("secret@nodot")).expect_err("Refused");
        assert!(!error.to_string().contains("secret"), "{error}");
    }

    #[test]
    fn serde_writes_and_reads_a_plain_string() {
        let address = email("a@example.com");
        assert_eq!(
            serde_json::to_string(&address).expect("JSON"),
            "\"a@example.com\""
        );
        let read: EmailAddress = serde_json::from_str("\"a@example.com\"").expect("An address");
        assert_eq!(read, address);
    }

    #[test]
    fn an_address_in_a_text_is_hidden() {
        assert_eq!(
            hide_addresses(
                "Email address is not verified. The following identities failed the check: \
                 one@example.com, <two@example.com>, \"three@example.com\"."
            ),
            "Email address is not verified. The following identities failed the check: \
             <address>, <<address>>, \"<address>\"."
        );
        // A sentence's full stop after an address is kept; the address's own dots are not.
        assert_eq!(
            hide_addresses("Email address is not verified: one@example.com."),
            "Email address is not verified: <address>."
        );
        assert_eq!(hide_addresses("To a.b@example.com..."), "To <address>...");
        assert_eq!(hide_addresses("Throttled"), "Throttled");
        assert_eq!(hide_addresses(""), "");
    }
}

mod watches {
    use super::*;

    #[test]
    fn a_watch_is_written_and_read_as_json() {
        let watch = watch("jan-2028");
        let json = serde_json::to_value(&watch).expect("JSON");
        assert_eq!(
            json,
            json!({
                "id": "jan-2028",
                "title": "Jan 2028 (Caribbean)",
                "searches": [
                    {"cruiseLine": "celebrity", "url": CELEBRITY},
                    {"cruiseLine": "norwegian", "url": NORWEGIAN},
                ],
                "recipients": [
                    {"email": "one@example.com", "timeZone": "Europe/Berlin"},
                    {"email": "two@example.com", "timeZone": null},
                ],
            })
        );
        assert_eq!(
            serde_json::from_value::<Watch>(json).expect("A watch"),
            watch
        );
    }

    #[test]
    fn an_absent_time_zone_reads_as_none_and_an_unknown_field_is_refused() {
        let mut json = serde_json::to_value(watch("w")).expect("JSON");
        json["recipients"][1]
            .as_object_mut()
            .expect("An object")
            .remove("timeZone");
        let read: Watch = serde_json::from_value(json.clone()).expect("A watch");
        assert_eq!(read.recipients()[1].time_zone(), None);
        json["recipients"][1]["timezone"] = json!("Europe/Berlin");
        assert!(serde_json::from_value::<Watch>(json).is_err());
    }

    #[test]
    fn a_watch_that_breaks_a_rule_is_refused_on_build_and_on_read() {
        let good = serde_json::to_value(watch("w")).expect("JSON");
        let cases: Vec<(&str, serde_json::Value)> = vec![
            ("title", json!("")),
            ("title", json!("  ")),
            ("searches", json!([])),
            (
                "searches",
                json!([
                    {"cruiseLine": "celebrity", "url": CELEBRITY},
                    {"cruiseLine": "celebrity", "url": CELEBRITY},
                ]),
            ),
            ("recipients", json!([])),
            ("id", json!("Bad Id")),
        ];
        for (field, value) in cases {
            let mut json = good.clone();
            json[field] = value;
            assert!(serde_json::from_value::<Watch>(json).is_err(), "{field}");
        }
        assert_eq!(
            Watch::new(id("w"), "", vec![], vec![]),
            Err(RecordError::EmptyTitle)
        );
        let search = Search::new(CruiseLine::Celebrity, CELEBRITY).expect("A search");
        assert_eq!(
            Watch::new(id("w"), "T", vec![search.clone()], vec![]),
            Err(RecordError::NoRecipients)
        );
        assert_eq!(
            Watch::new(id("w"), "T", vec![], vec![recipient("a@example.com", None)]),
            Err(RecordError::NoSearches)
        );
        assert_eq!(
            Watch::new(
                id("w"),
                "T",
                vec![search.clone(), search],
                vec![recipient("a@example.com", None)]
            ),
            Err(RecordError::TwoSearchesForOneLine(CruiseLine::Celebrity))
        );
    }

    #[test]
    fn a_search_url_must_be_https_on_its_lines_own_site() {
        assert!(Search::new(CruiseLine::Celebrity, CELEBRITY).is_ok());
        assert!(Search::new(CruiseLine::Norwegian, NORWEGIAN).is_ok());
        for (line, url) in [
            (CruiseLine::Celebrity, NORWEGIAN),
            (CruiseLine::Norwegian, CELEBRITY),
            (
                CruiseLine::Celebrity,
                "http://www.celebritycruises.com/cruises",
            ),
            (
                CruiseLine::Celebrity,
                "https://celebritycruises.com/cruises",
            ),
            (
                CruiseLine::Celebrity,
                "https://www.celebritycruises.com.example.com/cruises",
            ),
            (
                CruiseLine::Celebrity,
                "https://user@www.celebritycruises.com/cruises",
            ),
            (
                CruiseLine::Celebrity,
                "https://www.celebritycruises.com:8443/cruises",
            ),
            (CruiseLine::Norwegian, "https://www.ncl.com@example.com/"),
            (CruiseLine::Norwegian, "not a url"),
            (CruiseLine::Norwegian, ""),
        ] {
            assert_eq!(
                Search::new(line, url),
                Err(RecordError::BadSearchUrl(line)),
                "{url}"
            );
        }
    }

    #[test]
    fn a_time_zone_is_stored_as_text_and_only_an_empty_one_is_refused() {
        let zone = |text: &str| Recipient::new(email("a@example.com"), Some(text.to_owned()));
        assert!(zone("Europe/Berlin").is_ok());
        assert!(zone("Not/AZone").is_ok());
        assert_eq!(zone(""), Err(RecordError::EmptyTimeZone));
        assert_eq!(zone(" "), Err(RecordError::EmptyTimeZone));
        assert_eq!(
            Owner::new(email("a@example.com"), Some(String::new())),
            Err(RecordError::EmptyTimeZone)
        );
    }

    #[test]
    fn the_owner_is_written_and_read_as_json() {
        let owner = Owner::new(email("owner@example.com"), Some("Asia/Tokyo".to_owned()))
            .expect("An owner");
        let json = serde_json::to_value(&owner).expect("JSON");
        assert_eq!(
            json,
            json!({"email": "owner@example.com", "timeZone": "Asia/Tokyo"})
        );
        assert_eq!(
            serde_json::from_value::<Owner>(json).expect("An owner"),
            owner
        );
        assert!(
            serde_json::from_value::<Owner>(json!({"email": "owner@example.com", "zone": "x"}))
                .is_err()
        );
    }
}

mod results {
    use super::*;

    #[test]
    fn a_result_is_written_as_json_with_each_send_by_position() {
        let result = DayResult::new(
            Outcome::Sent,
            Some("Subject".to_owned()),
            vec![
                SendResult::succeeded(1),
                SendResult::failed(2, "Not verified: two@example.com."),
            ],
        )
        .expect("A result");
        let json = serde_json::to_value(&result).expect("JSON");
        assert_eq!(
            json,
            json!({
                "outcome": "sent",
                "subject": "Subject",
                "sends": [
                    {"recipient": 1, "ok": true, "error": null},
                    {"recipient": 2, "ok": false, "error": "Not verified: <address>."},
                ],
            })
        );
        assert_eq!(
            serde_json::from_value::<DayResult>(json).expect("A result"),
            result
        );
        for (outcome, text) in [
            (Outcome::Quiet, "quiet"),
            (Outcome::FailuresOnly, "failures_only"),
        ] {
            assert_eq!(serde_json::to_value(outcome).expect("JSON"), json!(text));
        }
    }

    #[test]
    fn a_result_with_a_bad_send_is_refused() {
        assert_eq!(
            DayResult::new(Outcome::Sent, None, vec![SendResult::succeeded(0)]),
            Err(RecordError::RecipientPositionZero)
        );
        assert_eq!(
            DayResult::new(
                Outcome::Sent,
                None,
                vec![SendResult::succeeded(1), SendResult::failed(1, "x")]
            ),
            Err(RecordError::RecipientPositionTwice(1))
        );
        let json = json!({"outcome": "sent", "subject": null,
            "sends": [{"recipient": 1, "ok": true, "error": "oops"}]});
        assert!(serde_json::from_value::<DayResult>(json).is_err());
        let json = json!({"outcome": "sent", "subject": null, "sends": [], "body": "x"});
        assert!(serde_json::from_value::<DayResult>(json).is_err());
    }
}

mod alert_states {
    use super::*;

    const FAILING: &str = r#"{"failing":true,"reason":"other_market","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#;
    const HEALTHY: &str =
        r#"{"failing":false,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-04"}"#;

    #[test]
    fn the_contracts_examples_read_and_write_byte_for_byte() {
        let failing: AlertState = serde_json::from_str(FAILING).expect("A failing state");
        assert_eq!(
            failing,
            AlertState::failing(
                "other_market",
                day("2026-12-03"),
                day("2026-12-03"),
                day("2026-12-03")
            )
            .expect("A state")
        );
        assert_eq!(serde_json::to_string(&failing).expect("JSON"), FAILING);
        let healthy: AlertState = serde_json::from_str(HEALTHY).expect("A healthy state");
        assert_eq!(healthy, AlertState::healthy(day("2026-12-04")));
        assert_eq!(serde_json::to_string(&healthy).expect("JSON"), HEALTHY);
    }

    #[test]
    fn absent_fields_of_a_healthy_state_read_as_null() {
        let state: AlertState =
            serde_json::from_str(r#"{"failing":false,"lastDay":"2026-12-04"}"#).expect("A state");
        assert_eq!(state, AlertState::healthy(day("2026-12-04")));
        assert!(!state.is_failing());
        assert_eq!(state.reason(), None);
    }

    #[test]
    fn any_other_combination_is_refused_on_read() {
        for text in [
            r#"{"failing":true,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"refused","since":"2026-12-03","lastTold":null,"lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"refused","since":null,"lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"lastDay":"2026-12-03"}"#,
            // A reason the alert crate does not know, nor no_check.
            r#"{"failing":true,"reason":"on_fire","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"Refused","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":false,"reason":"refused","since":null,"lastTold":null,"lastDay":"2026-12-03"}"#,
            r#"{"failing":false,"reason":null,"since":"2026-12-03","lastTold":null,"lastDay":"2026-12-03"}"#,
            r#"{"failing":false,"reason":null,"since":null,"lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":false,"reason":null,"since":null,"lastTold":null}"#,
            r#"{"failing":false,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-4"}"#,
            r#"{"failing":false,"lastDay":"2026-12-04","extra":1}"#,
            // Days that run backwards.
            r#"{"failing":true,"reason":"refused","since":"2026-12-04","lastTold":"2026-12-03","lastDay":"2026-12-05"}"#,
            r#"{"failing":true,"reason":"refused","since":"2026-12-03","lastTold":"2026-12-05","lastDay":"2026-12-04"}"#,
        ] {
            assert!(serde_json::from_str::<AlertState>(text).is_err(), "{text}");
        }
        assert_eq!(
            AlertState::failing("", day("2026-12-03"), day("2026-12-03"), day("2026-12-03")),
            Err(RecordError::FailingStateIncomplete)
        );
        assert_eq!(
            AlertState::failing(
                "on_fire",
                day("2026-12-03"),
                day("2026-12-03"),
                day("2026-12-03")
            ),
            Err(RecordError::UnknownAlertReason)
        );
        let (a, b, c) = (day("2026-12-03"), day("2026-12-04"), day("2026-12-05"));
        assert_eq!(
            AlertState::failing("refused", b, a, c),
            Err(RecordError::FailingStateDaysBackwards)
        );
        assert_eq!(
            AlertState::failing("refused", a, c, b),
            Err(RecordError::FailingStateDaysBackwards)
        );
    }

    #[test]
    fn days_that_are_equal_or_in_order_are_accepted() {
        let (a, b, c) = (day("2026-12-03"), day("2026-12-04"), day("2026-12-05"));
        for (since, told, last) in [(a, a, a), (a, a, c), (a, b, c), (a, c, c)] {
            assert!(AlertState::failing("refused", since, told, last).is_ok());
        }
        // Every D9 reason's name, and no_check, is a reason.
        for reason in [
            "no_check",
            "unreachable",
            "refused",
            "other_market",
            "browser_error",
        ] {
            assert!(AlertState::failing(reason, a, a, a).is_ok(), "{reason}");
        }
    }
}

mod memory {
    use super::*;

    #[test]
    fn watches_come_back_in_the_order_of_their_ids_and_the_owner_is_optional() {
        let mut store = MemoryWatchStore::new();
        assert_eq!(store.watches(), Ok(vec![]));
        assert_eq!(store.owner(), Ok(None));
        store.put_watch(watch("b"));
        store.put_watch(watch("a"));
        let ids: Vec<_> = store
            .watches()
            .expect("Watches")
            .iter()
            .map(|watch| watch.as_ref().expect("A watch").id().as_str().to_owned())
            .collect();
        assert_eq!(ids, ["a", "b"]);
        let owner = Owner::new(email("owner@example.com"), None).expect("An owner");
        store.set_owner(owner.clone());
        assert_eq!(store.owner(), Ok(Some(owner)));
    }

    #[test]
    fn an_unreadable_item_is_read_in_its_place_beside_the_good_ones_with_no_address() {
        let mut store = MemoryWatchStore::new();
        store.put_watch(watch("c"));
        store.put_watch(watch("a"));
        store.put_unreadable_watch("b", "Its recipient one@example.com is malformed");
        let watches = store.watches().expect("Watches");
        assert_eq!(watches.len(), 3);
        assert_eq!(
            watches[0].as_ref().map(|watch| watch.id().as_str()),
            Ok("a")
        );
        assert_eq!(
            watches[1],
            Err(UnreadableWatch {
                id: "b".to_owned(),
                why: "Its recipient <address> is malformed".to_owned(),
            })
        );
        assert_eq!(
            watches[2].as_ref().map(|watch| watch.id().as_str()),
            Ok("c")
        );
        // An unreadable item replaces the watch with its id, and a watch the unreadable item.
        store.put_unreadable_watch("a", "Broken");
        store.put_watch(watch("b"));
        let readable: Vec<bool> = store
            .watches()
            .expect("Watches")
            .iter()
            .map(Result::is_ok)
            .collect();
        assert_eq!(readable, [false, true, true]);
        let hidden = UnreadableWatch::new("x@example.com", "y");
        assert_eq!(hidden.id, "<address>");
        assert!(!hidden.to_string().contains("example.com"));
    }

    #[test]
    fn the_owners_day_is_claimed_once_and_its_result_written_once() {
        let mut store = MemoryWatchStore::new();
        let d = day("2026-12-03");
        let sent = DayResult::new(
            Outcome::Sent,
            Some("S".to_owned()),
            vec![SendResult::succeeded(1)],
        )
        .expect("A result");
        assert_eq!(
            store.record_owner_result(d, &sent),
            Ok(ResultWrite::NoClaim)
        );
        assert_eq!(
            store.claim_owner_day(d, UtcSeconds(5)),
            Ok(OwnerClaim::Claimed)
        );
        let Ok(OwnerClaim::AlreadyClaimed(record)) = store.claim_owner_day(d, UtcSeconds(6)) else {
            panic!("The day was claimed");
        };
        assert_eq!(
            (record.day, record.claimed_at, record.result),
            (d, UtcSeconds(5), None)
        );
        assert_eq!(
            store.record_owner_result(d, &sent),
            Ok(ResultWrite::Written)
        );
        assert_eq!(
            store.record_owner_result(d, &sent),
            Ok(ResultWrite::AlreadyRecorded)
        );
        assert_eq!(
            store
                .owner_day_record(d)
                .and_then(|record| record.result.clone()),
            Some(sent)
        );
        // A watch's day and the owner's are apart.
        assert_eq!(
            store.claim_day(&id("w"), d, UtcSeconds(7)),
            Ok(Claim::Claimed)
        );
        assert_eq!(
            store.claim_owner_day(day("2026-12-04"), UtcSeconds(8)),
            Ok(OwnerClaim::Claimed)
        );
        store.cut_off_after(0);
        assert_eq!(
            store.claim_owner_day(day("2026-12-05"), UtcSeconds(9)),
            Err(MemoryWatchError::CutOff)
        );
    }

    #[test]
    fn a_day_is_claimed_once_and_the_second_claim_sees_the_first() {
        let mut store = MemoryWatchStore::new();
        let (w, d) = (id("w"), day("2026-12-03"));
        assert_eq!(store.claim_day(&w, d, UtcSeconds(100)), Ok(Claim::Claimed));
        let stored = DayRecordCheck::of(&store, &w, d);
        assert_eq!(
            (stored.claimed_at, stored.has_result),
            (UtcSeconds(100), false)
        );
        let Ok(Claim::AlreadyClaimed(record)) = store.claim_day(&w, d, UtcSeconds(200)) else {
            panic!("The day was claimed");
        };
        assert_eq!((record.claimed_at, record.result), (UtcSeconds(100), None));
        assert_eq!(
            store.claim_day(&w, day("2026-12-04"), UtcSeconds(300)),
            Ok(Claim::Claimed)
        );
        assert_eq!(
            store.claim_day(&id("other"), d, UtcSeconds(300)),
            Ok(Claim::Claimed)
        );
    }

    struct DayRecordCheck {
        claimed_at: UtcSeconds,
        has_result: bool,
    }

    impl DayRecordCheck {
        fn of(store: &MemoryWatchStore, watch: &WatchId, day: Date) -> Self {
            let record = store.day_record(watch, day).expect("A claim");
            Self {
                claimed_at: record.claimed_at,
                has_result: record.result.is_some(),
            }
        }
    }

    #[test]
    fn a_result_is_written_once_and_only_on_a_claim() {
        let mut store = MemoryWatchStore::new();
        let (w, d) = (id("w"), day("2026-12-03"));
        let quiet = DayResult::new(Outcome::Quiet, None, vec![]).expect("A result");
        let sent = DayResult::new(
            Outcome::Sent,
            Some("S".to_owned()),
            vec![SendResult::succeeded(1)],
        )
        .expect("A result");
        assert_eq!(store.record_result(&w, d, &quiet), Ok(ResultWrite::NoClaim));
        assert!(store.day_record(&w, d).is_none());
        store.claim_day(&w, d, UtcSeconds(1)).expect("Claimed");
        assert_eq!(store.record_result(&w, d, &quiet), Ok(ResultWrite::Written));
        assert_eq!(
            store.record_result(&w, d, &sent),
            Ok(ResultWrite::AlreadyRecorded)
        );
        let Ok(Claim::AlreadyClaimed(record)) = store.claim_day(&w, d, UtcSeconds(2)) else {
            panic!("The day was claimed");
        };
        assert_eq!(record.result, Some(quiet));
    }

    #[test]
    fn an_alert_state_is_none_until_put_and_is_replaced_whole() {
        let mut store = MemoryWatchStore::new();
        let (a, b) = (
            SearchId::new("a").expect("An id"),
            SearchId::new("b").expect("An id"),
        );
        assert_eq!(store.alert_state(&a), Ok(None));
        let healthy = AlertState::healthy(day("2026-12-03"));
        store.put_alert_state(&a, &healthy).expect("Put");
        assert_eq!(store.alert_state(&a), Ok(Some(healthy)));
        assert_eq!(store.alert_state(&b), Ok(None));
        let failing = AlertState::failing(
            "refused",
            day("2026-12-04"),
            day("2026-12-04"),
            day("2026-12-04"),
        )
        .expect("A state");
        store.put_alert_state(&a, &failing).expect("Put");
        assert_eq!(store.alert_state(&a), Ok(Some(failing)));
    }

    #[test]
    fn a_cut_off_store_refuses_writes_and_stores_nothing() {
        let mut store = MemoryWatchStore::new();
        let (w, d) = (id("w"), day("2026-12-03"));
        let quiet = DayResult::new(Outcome::Quiet, None, vec![]).expect("A result");
        store.cut_off_after(1);
        assert_eq!(store.claim_day(&w, d, UtcSeconds(1)), Ok(Claim::Claimed));
        assert_eq!(
            store.record_result(&w, d, &quiet),
            Err(MemoryWatchError::CutOff)
        );
        assert_eq!(
            store.claim_day(&w, day("2026-12-04"), UtcSeconds(1)),
            Err(MemoryWatchError::CutOff)
        );
        let search = SearchId::new("a").expect("An id");
        assert_eq!(
            store.put_alert_state(&search, &AlertState::healthy(d)),
            Err(MemoryWatchError::CutOff)
        );
        assert_eq!(store.alert_state(&search), Ok(None));
        store.reconnect();
        assert_eq!(store.record_result(&w, d, &quiet), Ok(ResultWrite::Written));
    }
}
