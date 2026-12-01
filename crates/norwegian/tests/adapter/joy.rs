//! The recorded Joy sailing end to end, and a read of two itineraries.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use norwegian::{NorwegianAdapter, ResponseCache};
use sailing::{Adapter, CruiseLine, Itinerary, Sailing};

use crate::common::{
    Ev, Fake, JOY_CODE, JOY_EVENTS_URL, JOY_SAILINGS_URL, JOY_URLS, PEARL_CODE, PEARL_EVENTS_URL,
    PEARL_PACKAGE, PEARL_SAILINGS_URL, Reply, SEARCH_URL, TERRY_URL, World, date, day, events_body,
    fixture_json, joy_days, joy_record, pair, plus, port, sailings_of, sea_day, search_of,
    sequence_of,
};

/// The recorded Joy sailing, served with the recorded responses' own status and headers.
fn recorded_joy() -> Fake {
    let world = World::joy();
    let fake = Fake::new();
    fake.route(
        SEARCH_URL,
        Reply::recorded("recorded-2026-11-30-search.meta.json", &world.search),
    );
    fake.route(
        JOY_SAILINGS_URL,
        Reply::recorded(
            "recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.meta.json",
            &world.sailings,
        ),
    );
    fake.route(
        JOY_EVENTS_URL,
        Reply::recorded(
            "recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.meta.json",
            &world.events,
        ),
    );
    fake
}

#[test]
fn the_recorded_joy_sailing_reads_as_the_contracts_day_table() {
    let fake = recorded_joy();
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record()],
        "The one sailing, day by day"
    );
    assert_eq!(read.dropped_outside_months, 0, "No sailing dropped");
    assert_eq!(fake.urls(), JOY_URLS, "Exactly 3 requests, in order");
}

#[test]
fn the_recorded_joy_sailing_holds_the_recorded_cache_values() {
    let fake = recorded_joy();
    let read = fake.read();
    let cache = |url: &str, desc: &str| ResponseCache {
        url: url.to_owned(),
        cdn_cache: Some(desc.to_owned()),
        upstream_service_time: None,
    };
    assert_eq!(
        read.responses,
        [
            cache(SEARCH_URL, "HIT"),
            cache(JOY_SAILINGS_URL, "REVALIDATE"),
            cache(JOY_EVENTS_URL, "REVALIDATE"),
        ],
        "The recorded responses' cache values, in request order"
    );
}

#[test]
fn a_joy_read_built_in_code_is_the_recorded_one() {
    let fake = World::joy_with_days(&joy_days()).fake();
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record()],
        "Events built from the day table read as the recorded sailing"
    );
    let recorded = World::joy();
    let built = World::joy_with_days(&joy_days());
    assert_eq!(
        sequence_of(&built.events),
        recorded.sailings["pricingStateRooms"][0]["sailingEventSequence"]
            .as_str()
            .expect("A sequence"),
        "The built events encode to the recorded sequence"
    );
}

#[test]
fn the_trait_read_gives_the_same_sailings_as_read_with_cache() {
    let world = World::joy();
    let with_cache = world.fake().read();
    let fake = world.fake();
    let read = NorwegianAdapter.read(TERRY_URL, &fake);
    assert_eq!(read, with_cache.result, "The same result");
    assert_eq!(read, Ok(vec![joy_record()]), "The recorded sailing");
    assert_eq!(fake.urls(), JOY_URLS, "The same 3 requests");
}

#[test]
fn the_adapter_reads_norwegian() {
    assert_eq!(NorwegianAdapter.cruise_line(), CruiseLine::Norwegian);
}

/// Pearl's ports of call, in order: code, title, arrival, departure.
const PEARL_PORTS: [(&str, &str, &str, &str); 6] = [
    ("PHI", "Philipsburg, St. Maarten", "07:00", "16:00"),
    ("SLU", "Castries, St. Lucia", "08:00", "17:00"),
    ("BGI", "Bridgetown, Barbados", "08:00", "17:00"),
    ("ANU", "St. John's, Antigua", "09:00", "18:00"),
    ("SJU", "San Juan, Puerto Rico", "07:00", "19:00"),
    ("POP", "Puerto Plata, Dominican Republic", "08:00", "16:00"),
];

/// Pearl's sailing of 2028-01-15, 13 days, with the sequence the recorded sailings give it.
fn pearl_events() -> serde_json::Value {
    let mut days = vec![vec![Ev::Dep("PHL", "Philadelphia, Pennsylvania", "17:00")]];
    days.extend((0..3).map(|_| vec![Ev::Sea]));
    for (code, title, arrival, departure) in PEARL_PORTS {
        days.push(pair(code, title, arrival, departure));
    }
    days.extend((0..2).map(|_| vec![Ev::Sea]));
    days.push(vec![Ev::Arr("PHL", "Philadelphia, Pennsylvania", "06:00")]);
    events_body(PEARL_CODE, PEARL_PACKAGE, "2028-01-15", &days)
}

/// Pearl's sailing as a record.
fn pearl_record() -> Sailing {
    let mut days = vec![day(
        "2028-01-15",
        vec![port("Philadelphia, Pennsylvania", None, Some("17:00"))],
    )];
    days.extend(["2028-01-16", "2028-01-17", "2028-01-18"].map(sea_day));
    for (index, (_, title, arrival, departure)) in PEARL_PORTS.iter().enumerate() {
        let on = plus("2028-01-19", u16::try_from(index).expect("A few"));
        days.push(day(&on, vec![port(title, Some(arrival), Some(departure))]));
    }
    days.extend(["2028-01-25", "2028-01-26"].map(sea_day));
    days.push(day(
        "2028-01-27",
        vec![port("Philadelphia, Pennsylvania", Some("06:00"), None)],
    ));
    Sailing {
        cruise_line: CruiseLine::Norwegian,
        ship: "Norwegian Pearl".to_owned(),
        departure: date("2028-01-15"),
        itinerary: Itinerary {
            code: PEARL_CODE.to_owned(),
            title: "12-Day Caribbean Round-trip Philadelphia: San Juan & Dominican Republic"
                .to_owned(),
        },
        days,
    }
}

/// A transport for a search of Joy and Pearl in the order `codes`.
fn joy_and_pearl(codes: &[&str]) -> Fake {
    let joy = World::joy();
    let fake = joy.fake();
    fake.route(SEARCH_URL, Reply::json(&search_of(codes)));
    fake.route(
        PEARL_SAILINGS_URL,
        Reply::json(&fixture_json(
            "recorded-2026-11-30-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json",
        )),
    );
    fake.route(PEARL_EVENTS_URL, Reply::json(&pearl_events()));
    fake
}

#[test]
fn pearls_events_encode_to_the_recorded_sequence() {
    let recorded =
        fixture_json("recorded-2026-11-30-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json");
    assert_eq!(
        sequence_of(&pearl_events()),
        recorded["pricingStateRooms"][0]["sailingEventSequence"]
            .as_str()
            .expect("A sequence"),
        "The constructed events are the recorded sequence's"
    );
}

#[test]
fn two_itineraries_give_both_sailings_in_the_searchs_order() {
    let fake = joy_and_pearl(&[JOY_CODE, PEARL_CODE]);
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record(), pearl_record()],
        "Joy, then Pearl"
    );
    assert_eq!(
        fake.urls(),
        [
            SEARCH_URL,
            JOY_SAILINGS_URL,
            JOY_EVENTS_URL,
            PEARL_SAILINGS_URL,
            PEARL_EVENTS_URL
        ],
        "Each itinerary's sailings call, then its events call, one itinerary after the other"
    );
    assert_eq!(read.responses.len(), 5, "A cache entry for each response");
}

#[test]
fn the_searchs_order_is_the_reads_order() {
    let fake = joy_and_pearl(&[PEARL_CODE, JOY_CODE]);
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [pearl_record(), joy_record()],
        "Pearl, then Joy"
    );
    assert_eq!(
        fake.urls(),
        [
            SEARCH_URL,
            PEARL_SAILINGS_URL,
            PEARL_EVENTS_URL,
            JOY_SAILINGS_URL,
            JOY_EVENTS_URL
        ],
        "Pearl's calls come first"
    );
}
