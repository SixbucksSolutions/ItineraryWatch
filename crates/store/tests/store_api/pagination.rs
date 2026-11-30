//! A query that spans more than one page of `DynamoDB`'s 1 MB limit is read whole: a sailing's
//! versions, and a search's listings, each written until the partition holds well over 1 MB. These
//! tests run against `DynamoDB` Local, and skip without it.

use std::collections::BTreeMap;

use history::{Span, Store, Write};
use sailing::SailingKey;
use store::encode_sailing_key;

use crate::common::{january, key, listing, sailing, search, version, with_long_title};

#[test]
fn versions_over_more_than_a_page_are_read_whole() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("pagination");
    let eclipse = sailing("Celebrity Eclipse", 10);
    // Fourteen records of 100 KB make 1.4 MB, each far under DynamoDB's limit of 400 KB an item.
    let versions: Vec<_> = ('a'..='n')
        .zip(1_u32..)
        .map(|(filler, number)| {
            version(
                &with_long_title(eclipse.clone(), 100_000, filler),
                number,
                2,
            )
        })
        .collect();
    for each in &versions {
        store
            .put(&id, &Write::Version(each.clone()))
            .expect("The version is stored");
    }
    assert!(
        harness.spans_pages(
            &table,
            &format!("SAILING#{}", encode_sailing_key(&eclipse.key()))
        ),
        "The versions MUST hold more than DynamoDB's 1 MB page, or this test proves nothing"
    );

    let read = store.versions(&eclipse.key()).expect("The versions read");
    assert_eq!(read.len(), versions.len(), "Every version is read");
    assert_eq!(read, versions);
    let latest = store
        .latest_versions(&[eclipse.key()])
        .expect("The latest versions read");
    assert_eq!(latest[&eclipse.key()], versions[13]);
}

#[test]
fn listings_over_more_than_a_page_are_read_whole() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("pagination");
    // Ten listings of 4,000 spans make about 1.8 MB, each about 180 KB.
    let spans: Vec<Span> = (0..4_000_u16)
        .map(|index| Span {
            first: january(1)
                .add_days(2 * index)
                .expect("The test's days are real"),
            last: january(1)
                .add_days(2 * index + 1)
                .expect("The test's days are real"),
        })
        .collect();
    let listings: BTreeMap<SailingKey, _> = (0..10_u32)
        .map(|index| {
            let each = key(&format!("Pager {index:02}"), 10);
            (
                each.clone(),
                listing(&each, 1 + index, spans.clone(), index % 2 == 0, None),
            )
        })
        .collect();
    for each in listings.values() {
        store
            .put(&id, &Write::Listing(each.clone()))
            .expect("The listing is stored");
    }
    assert!(
        harness.spans_pages(&table, "SEARCH#pagination"),
        "The listings MUST hold more than DynamoDB's 1 MB page, or this test proves nothing"
    );

    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(
        state.listings.len(),
        listings.len(),
        "Every listing is read"
    );
    assert_eq!(state.listings, listings);
}
