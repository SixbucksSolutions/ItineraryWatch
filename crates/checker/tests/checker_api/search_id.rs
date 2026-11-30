//! A search's id is the SHA-256 of its canonical form, as 64 lowercase hex digits and no `#`, and
//! two URLs that read the same search share one id and one history.

use checker::{CheckError, search_id};
use history::{MemoryStore, Store};

use crate::common::{FakeFetch, TERRY, canonical, check, check_ok, id_of};

/// `printf %s 'abc' | sha256sum`.
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

/// `printf %s '' | sha256sum`.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A text of four lines whose last has a non-ASCII letter, which is hashed as UTF-8 bytes:
/// `printf %s 'celebrity:\nsearch=nights:7|visiting:CARI\nmarket=USA/USD\ncafé' | sha256sum`.
const LINES: &str = "celebrity:\nsearch=nights:7|visiting:CARI\nmarket=USA/USD\ncafé";
const LINES_SHA: &str = "7e0d1fcaf1c55d0a98181a87080f30422048c29a1b7e19728c93acf9cee42442";

/// The id of Terry's search's canonical form, which the adapter's rustdoc quotes:
/// `printf %s 'celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI' | sha256sum`.
/// Stored histories are keyed by it, so a change here splits them.
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

const STEP_1: &str = "rehearsal/step-1-baseline.json";

#[test]
fn the_id_is_the_sha256_of_the_text_in_lowercase_hex() {
    assert_eq!(search_id("abc").as_str(), ABC);
    assert_eq!(search_id("").as_str(), EMPTY);
    assert_eq!(search_id(LINES).as_str(), LINES_SHA);
}

#[test]
fn terrys_search_has_the_id_its_canonical_form_hashes_to() {
    assert_eq!(id_of(TERRY).as_str(), TERRY_ID);
}

#[test]
fn the_id_is_64_lowercase_hex_digits_and_holds_no_hash() {
    for text in ["abc", "", LINES, "a#b", "###", &canonical(TERRY)] {
        let id = search_id(text);
        let hex = id.as_str();
        assert_eq!(hex.len(), 64, "{text:?}");
        assert!(
            hex.bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
            "{hex} is lowercase hex"
        );
        assert!(!hex.contains('#'));
    }
}

#[test]
fn different_texts_have_different_ids_and_the_same_text_the_same() {
    assert_eq!(search_id("abc"), search_id("abc"));
    assert_ne!(search_id("abc"), search_id("abd"));
    assert_ne!(search_id("abc"), search_id("abc\n"));
    assert_ne!(search_id("abc"), search_id("ABC"));
}

#[test]
fn a_check_gives_the_search_id_of_its_canonical_form() {
    let mut store = MemoryStore::new();

    let checked = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 1);

    assert_eq!(checked.canonical, canonical(TERRY));
    assert_eq!(checked.search, search_id(&checked.canonical));
    assert_eq!(checked.search.as_str().len(), 64);
    assert_eq!(
        store
            .checks(&checked.search)
            .expect("The checks read")
            .len(),
        1
    );
}

#[test]
fn tracking_parameters_do_not_make_another_search() {
    let tracked = format!("{TERRY}&utm_source=x&gclid=y");
    let mut store = MemoryStore::new();
    let first = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 1);
    let writes = store.writes();
    let never = FakeFetch::never();

    let result = check(&mut store, &tracked, &never, 1);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { .. })),
        "The tracked URL is the same search, checked that day: {result:?}"
    );
    assert_eq!(never.calls(), 0);
    assert_eq!(store.writes(), writes);
    assert_eq!(id_of(&tracked), first.search);
}

#[test]
fn another_order_of_the_parameters_is_the_same_search() {
    let reordered = "https://www.celebritycruises.com/cruises?currency=USD&country=USA&sort=by:NIGHTS|order:DESC&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";
    let mut store = MemoryStore::new();
    let first = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 1);
    let writes = store.writes();
    let never = FakeFetch::never();

    let result = check(&mut store, reordered, &never, 1);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { .. })),
        "{result:?}"
    );
    assert_eq!(store.writes(), writes);
    assert_eq!(id_of(reordered), first.search);
}

#[test]
fn a_tracked_url_checked_first_shares_its_history_with_the_plain_one() {
    let tracked = TERRY.replacen("cruises?", "cruises?utm_medium=mail&", 1);
    let mut store = MemoryStore::new();
    let first = check_ok(&mut store, &tracked, &FakeFetch::serving_fixture(STEP_1), 1);

    let second = check_ok(
        &mut store,
        TERRY,
        &FakeFetch::serving_fixture("rehearsal/step-2-changed-added-removed.json"),
        2,
    );

    assert_eq!(second.search, first.search);
    assert_eq!(
        second.changes.len(),
        3,
        "One history, so step 2 is compared with step 1"
    );
    assert_eq!(
        store.checks(&first.search).expect("The checks read").len(),
        2
    );
}

#[test]
fn another_filter_is_another_search_with_its_own_history() {
    let other = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:ALAS&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";
    let mut store = MemoryStore::new();
    let first = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 1);

    // The same day: not refused as checked, since it is not the same search. The fixture echoes
    // other filters, so this read fails, and a failed read is a stored check all the same.
    let second = check_ok(&mut store, other, &FakeFetch::serving_fixture(STEP_1), 1);

    assert_ne!(second.search, first.search);
    assert_ne!(second.canonical, first.canonical);
    assert_eq!(
        store.checks(&first.search).expect("The checks read").len(),
        1
    );
    assert_eq!(
        store.checks(&second.search).expect("The checks read").len(),
        1
    );
}
