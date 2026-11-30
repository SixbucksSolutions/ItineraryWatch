//! The sailing key's text (docs/history-table.md, "The sailing key"): `<line>|<ship>|<date>` with
//! `%`, `#` and `|` in the ship written `%25`, `%23` and `%7C`, one pass each way. These tests need
//! no `DynamoDB` Local, and always run.

use sailing::{CruiseLine, SailingKey};
use store::{decode_sailing_key, encode_sailing_key};

use crate::common::{january, key};

/// Every ship name of up to four characters over an alphabet of awkward ones: the three characters
/// the encoding changes, the characters its escapes are made of, a space, and two that take more
/// than one byte.
fn awkward_ships() -> Vec<String> {
    const ALPHABET: [char; 11] = ['%', '#', '|', '2', '5', '3', '7', 'C', ' ', 'é', '🚢'];
    let mut all: Vec<String> = Vec::new();
    let mut last: Vec<String> = vec![String::new()];
    for _ in 0..4 {
        let mut next = Vec::new();
        for ship in &last {
            for letter in ALPHABET {
                let mut longer = ship.clone();
                longer.push(letter);
                next.push(longer);
            }
        }
        all.extend(next.iter().cloned());
        last = next;
    }
    all
}

#[test]
fn the_documents_examples_are_written_as_it_gives_them() {
    for (ship, text) in [
        (
            "Celebrity Eclipse",
            "celebrity|Celebrity Eclipse|2028-01-17",
        ),
        ("Ship #1", "celebrity|Ship %231|2028-01-17"),
        ("Ship %23", "celebrity|Ship %2523|2028-01-17"),
        ("A|B", "celebrity|A%7CB|2028-01-17"),
        ("100%", "celebrity|100%25|2028-01-17"),
        ("Étoile 🚢", "celebrity|Étoile 🚢|2028-01-17"),
    ] {
        let sailing = SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure: crate::common::date(2028, 1, 17),
        };
        assert_eq!(encode_sailing_key(&sailing), text, "Ship {ship:?}");
        assert_eq!(decode_sailing_key(text), Ok(sailing), "Text {text:?}");
    }
    let norwegian = SailingKey {
        cruise_line: CruiseLine::Norwegian,
        ship: "Norwegian Prima".to_owned(),
        departure: january(3),
    };
    assert_eq!(
        encode_sailing_key(&norwegian),
        "norwegian|Norwegian Prima|2028-01-03"
    );
}

#[test]
fn every_awkward_ship_round_trips_in_one_pass() {
    for ship in awkward_ships() {
        let sailing = key(&ship, 9);
        let text = encode_sailing_key(&sailing);
        assert_eq!(
            decode_sailing_key(&text),
            Ok(sailing),
            "Ship {ship:?} written {text:?}"
        );
    }
}

#[test]
fn an_encoded_key_holds_no_hash_and_two_separators() {
    for ship in awkward_ships() {
        let text = encode_sailing_key(&key(&ship, 9));
        assert!(!text.contains('#'), "Ship {ship:?} written {text:?}");
        assert_eq!(
            text.matches('|').count(),
            2,
            "Ship {ship:?} written {text:?}"
        );
    }
}

#[test]
fn two_ships_never_share_a_text() {
    let ships = awkward_ships();
    let mut texts: Vec<String> = ships
        .iter()
        .map(|ship| encode_sailing_key(&key(ship, 9)))
        .collect();
    texts.sort();
    let before = texts.len();
    texts.dedup();
    assert_eq!(texts.len(), before, "Two ship names were written alike");
}

#[test]
fn text_that_is_not_a_sailing_key_is_refused() {
    for text in [
        "",
        "celebrity",
        "celebrity|Eclipse",
        "celebrity||2028-01-17",
        "celebrity|Eclipse|2028-01-17|extra",
        "celebrity|Eclipse|Apex|2028-01-17",
        "princess|Eclipse|2028-01-17",
        "celebrity|Eclipse|2028-13-40",
        "celebrity|Eclipse|",
        "celebrity|Eclipse|17-01-2028",
        "celebrity|Ship %|2028-01-17",
        "celebrity|Ship %2|2028-01-17",
        "celebrity|Ship %24|2028-01-17",
        "celebrity|Ship %2G|2028-01-17",
        "celebrity|Ship %%25|2028-01-17",
        "celebrity|Ship 100%|2028-01-17",
    ] {
        assert!(
            decode_sailing_key(text).is_err(),
            "Text {text:?} MUST be refused"
        );
    }
}

#[test]
fn a_percent_escape_decodes_once_never_twice() {
    // `%2523` is a `%` and `23`: decoding does not go on to turn it into a `#`.
    let decoded = decode_sailing_key("celebrity|Ship %2523|2028-01-17").expect("A real key");
    assert_eq!(decoded.ship, "Ship %23");
    let decoded = decode_sailing_key("celebrity|%257C|2028-01-17").expect("A real key");
    assert_eq!(decoded.ship, "%7C");
}

#[test]
fn the_text_of_ships_with_a_space_sorts_apart_from_the_sailing_keys_order() {
    // The document: `|` sorts after a space, so `Eclipse II` is written before `Eclipse`, while
    // `SailingKey`'s own order has `Eclipse` first. The reads' sorts in `reads` rest on this.
    let plain = key("Eclipse", 1);
    let numbered = key("Eclipse II", 1);
    assert!(plain < numbered);
    assert!(encode_sailing_key(&numbered) < encode_sailing_key(&plain));
}
