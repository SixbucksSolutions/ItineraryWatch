//! The records the adapter reads from the recorded response with days (E0.3-T01-S01): six
//! sailings in response order, the Eclipse sailing of D5 in full, and what the older recording,
//! which has no days, is.

use celebrity::{CelebrityAdapter, MAX_PAGES, PAGE_SIZE};
use sailing::{
    Adapter, CruiseLine, Day, FailureReason, Itinerary, Sailing, SailingKey, ScenicCruising, Stop,
};

use crate::common::{
    FakeFetch, assert_fails, date, day, port, read_body, recorded_days, recorded_without_days,
    sea_day, time,
};

/// D5's example in full: the Eclipse sailing of 2028-01-17, 13 days.
fn eclipse() -> Sailing {
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: "Celebrity Eclipse".to_owned(),
        departure: date("2028-01-17"),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![
            day(
                "2028-01-17",
                vec![port("Fort Lauderdale, Florida", None, Some("16:00"))],
            ),
            sea_day("2028-01-18"),
            sea_day("2028-01-19"),
            day(
                "2028-01-20",
                vec![port("Oranjestad, Aruba", Some("08:00"), Some("23:00"))],
            ),
            day(
                "2028-01-21",
                vec![port("Willemstad, Curacao", Some("08:00"), Some("17:00"))],
            ),
            day(
                "2028-01-22",
                vec![port("Kralendijk, Bonaire", Some("08:00"), Some("17:00"))],
            ),
            sea_day("2028-01-23"),
            day(
                "2028-01-24",
                vec![port(
                    "Philipsburg, St. Maarten",
                    Some("07:00"),
                    Some("16:00"),
                )],
            ),
            day(
                "2028-01-25",
                vec![port("Castries, St. Lucia", Some("08:00"), Some("17:00"))],
            ),
            day(
                "2028-01-26",
                vec![port("St. Johns, Antigua", Some("08:00"), Some("17:00"))],
            ),
            sea_day("2028-01-27"),
            sea_day("2028-01-28"),
            day(
                "2028-01-29",
                vec![port("Fort Lauderdale, Florida", Some("07:00"), None)],
            ),
        ],
    }
}

fn read_recorded() -> Vec<Sailing> {
    read_body(&recorded_days())
}

fn every_stop(sailings: &[Sailing]) -> Vec<&Stop> {
    sailings
        .iter()
        .flat_map(|sailing| &sailing.days)
        .flat_map(Day::stops)
        .collect()
}

#[test]
fn the_adapter_is_celebritys() {
    assert_eq!(CelebrityAdapter.cruise_line(), CruiseLine::Celebrity);
    let first = CelebrityAdapter;
    let second = first;
    assert_eq!(
        format!("{first:?} {second:?}"),
        "CelebrityAdapter CelebrityAdapter"
    );
    #[expect(
        clippy::default_constructed_unit_structs,
        reason = "The contract says the adapter is Default, and the test says so"
    )]
    let by_default = CelebrityAdapter::default();
    assert_eq!(by_default.cruise_line(), CruiseLine::Celebrity);
}

#[test]
fn a_page_is_24_cruises_and_a_read_is_at_most_5_pages() {
    assert_eq!(PAGE_SIZE, 24);
    assert_eq!(MAX_PAGES, 5);
}

#[test]
fn terrys_search_reads_six_sailings_in_response_order() {
    let sailings = read_recorded();
    let read: Vec<(&str, String, &str, &str)> = sailings
        .iter()
        .map(|sailing| {
            (
                sailing.ship.as_str(),
                sailing.departure.to_string(),
                sailing.itinerary.code.as_str(),
                sailing.itinerary.title.as_str(),
            )
        })
        .collect();
    let expected = [
        (
            "Celebrity Eclipse",
            "2028-01-17",
            "EC12D059",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Eclipse",
            "2028-01-05",
            "EC12D058",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-24",
            "AT11D098",
            "Best of Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-03",
            "AT11C026",
            "Panama Canal & Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-14",
            "AT10D099",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Eclipse",
            "2028-01-29",
            "EC09D138",
            "Best of Southern Caribbean",
        ),
    ];
    assert_eq!(
        read,
        expected.map(|(ship, departure, code, title)| (ship, departure.to_owned(), code, title))
    );
    assert!(
        sailings
            .iter()
            .all(|sailing| sailing.cruise_line == CruiseLine::Celebrity)
    );
}

/// A date `offset` days after a January 2028 date, worked out apart from the adapter: January has
/// 31 days and the next month is February.
fn after(start: &str, offset: usize) -> String {
    let day_of_month: usize = start[8..].parse().expect("A day of the month");
    let number = day_of_month + offset;
    if number > 31 {
        format!("2028-02-{:02}", number - 31)
    } else {
        format!("2028-01-{number:02}")
    }
}

#[test]
fn each_sailings_days_are_numbered_from_its_departure_one_date_a_day() {
    let sailings = read_recorded();
    let counts: Vec<usize> = sailings.iter().map(|sailing| sailing.days.len()).collect();
    assert_eq!(counts, [13, 13, 12, 12, 11, 10]);
    for sailing in &sailings {
        let start = sailing.departure.to_string();
        for (offset, one) in sailing.days.iter().enumerate() {
            assert_eq!(
                one.date().to_string(),
                after(&start, offset),
                "{} day {}",
                sailing.itinerary.code,
                offset + 1,
            );
        }
    }
    assert_eq!(
        sailings[5].days[9].date(),
        date("2028-02-07"),
        "The last sailing ends in February"
    );
}

#[test]
fn the_eclipse_sailing_of_d5_reads_as_its_thirteen_days() {
    let sailings = read_recorded();
    assert_eq!(sailings[0], eclipse());
    assert_eq!(sailings[0].days.len(), 13);
    assert_eq!(sailings[0].key().ship, "Celebrity Eclipse");
}

#[test]
fn the_eclipse_sailings_key_is_its_line_ship_and_departure() {
    assert_eq!(
        read_recorded()[0].key(),
        SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
            departure: date("2028-01-17"),
        }
    );
}

#[test]
fn the_ascent_panama_day_is_two_stops_in_celebritys_order() {
    let sailings = read_recorded();
    let panama = &sailings[3];
    assert_eq!(panama.itinerary.code, "AT11C026");
    let seventh = &panama.days[6];
    assert_eq!(seventh.date(), date("2028-01-09"));
    assert_eq!(
        seventh.stops(),
        [
            Stop::ScenicCruising(ScenicCruising {
                name: "Panama Canal (Cruising)".to_owned(),
                start: Some(time("06:00")),
                end: Some(time("15:00")),
            }),
            port("Colon, Panama", Some("17:00"), Some("21:00")),
        ]
    );
}

#[test]
fn the_only_day_of_two_stops_is_the_panama_day() {
    let sailings = read_recorded();
    let long_days: Vec<(String, String)> = sailings
        .iter()
        .flat_map(|sailing| {
            sailing
                .days
                .iter()
                .filter(|one| one.stops().len() > 1)
                .map(|one| (sailing.itinerary.code.clone(), one.date().to_string()))
        })
        .collect();
    assert_eq!(
        long_days,
        [("AT11C026".to_owned(), "2028-01-09".to_owned())]
    );
}

#[test]
fn twenty_six_days_are_at_sea_and_no_stop_is_named_cruising() {
    let sailings = read_recorded();
    let stops = every_stop(&sailings);
    let at_sea = stops.iter().filter(|stop| ***stop == Stop::AtSea).count();
    assert_eq!(at_sea, 26, "Days at sea in all");
    for stop in stops {
        match stop {
            Stop::Port(one) => assert_ne!(one.name, "Cruising"),
            Stop::ScenicCruising(one) => assert_ne!(one.name, "Cruising"),
            Stop::AtSea => {}
        }
    }
}

#[test]
fn a_day_at_sea_is_never_beside_another_stop() {
    for sailing in read_recorded() {
        for one in &sailing.days {
            if one.stops().contains(&Stop::AtSea) {
                assert_eq!(one.stops().len(), 1, "{}", one.date());
            }
        }
    }
}

#[test]
fn the_two_tendered_stops_are_ports_with_both_times() {
    let sailings = read_recorded();
    let tendered: Vec<(&str, &Stop)> = sailings
        .iter()
        .flat_map(|sailing| {
            sailing
                .days
                .iter()
                .flat_map(Day::stops)
                .filter(
                    |stop| matches!(stop, Stop::Port(one) if one.name.starts_with("George Town")),
                )
                .map(|stop| (sailing.itinerary.code.as_str(), stop))
        })
        .collect();
    let george_town = port("George Town, Grand Cayman", Some("07:00"), Some("16:00"));
    assert_eq!(
        tendered,
        [("EC12D058", &george_town), ("AT11C026", &george_town)]
    );
}

#[test]
fn the_older_recording_has_no_days_and_is_an_unexpected_shape() {
    let fetch = FakeFetch::serving(&recorded_without_days());
    assert_fails(&fetch, FailureReason::UnexpectedShape);
}
