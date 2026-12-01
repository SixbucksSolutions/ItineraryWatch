//! The detail lines of a changed sailing: every difference between its two records, in the
//! contract's order, with a day's stops matched by kind and name (D59).

use crate::common::{
    assert_same_lines, at, day, details, details_of, eclipse, port, retitled, scenic, sea,
};

#[test]
fn a_ports_departure_time_changed() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(22, 0))],
        )],
    );
    assert_eq!(
        lines,
        ["2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm"]
    );
}

#[test]
fn a_ports_arrival_time_changed() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(9, 30), at(23, 0))],
        )],
    );
    assert_eq!(
        lines,
        ["2028-01-21: Oranjestad, Aruba: arrives 9:30am, was 8:00am"]
    );
}

#[test]
fn both_times_changed_is_a_line_for_each_arrival_first() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(7, 0), at(21, 15))],
        )],
    );
    assert_eq!(
        lines,
        [
            "2028-01-21: Oranjestad, Aruba: arrives 7:00am, was 8:00am",
            "2028-01-21: Oranjestad, Aruba: departs 9:15pm, was 11:00pm",
        ]
    );
}

#[test]
fn a_time_removed_is_not_listed() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![day(21, vec![port("Oranjestad, Aruba", None, at(23, 0))])],
    );
    assert_eq!(
        lines,
        ["2028-01-21: Oranjestad, Aruba: arrives not listed, was 8:00am"]
    );
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![day(21, vec![port("Oranjestad, Aruba", at(8, 0), None)])],
    );
    assert_eq!(
        lines,
        ["2028-01-21: Oranjestad, Aruba: departs not listed, was 11:00pm"]
    );
}

#[test]
fn a_time_added_was_not_listed() {
    let lines = details(
        vec![day(21, vec![port("Oranjestad, Aruba", None, None)])],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
    );
    assert_eq!(
        lines,
        [
            "2028-01-21: Oranjestad, Aruba: arrives 8:00am, was not listed",
            "2028-01-21: Oranjestad, Aruba: departs 11:00pm, was not listed",
        ]
    );
}

#[test]
fn scenic_cruisings_times_are_its_start_and_end() {
    let lines = details(
        vec![day(23, vec![scenic("Panama Canal", at(5, 0), at(14, 0))])],
        vec![day(23, vec![scenic("Panama Canal", at(6, 0), at(15, 30))])],
    );
    assert_eq!(
        lines,
        [
            "2028-01-23: Panama Canal: starts 6:00am, was 5:00am",
            "2028-01-23: Panama Canal: ends 3:30pm, was 2:00pm",
        ]
    );
    let lines = details(
        vec![day(23, vec![scenic("Panama Canal", at(5, 0), None)])],
        vec![day(23, vec![scenic("Panama Canal", None, at(14, 0))])],
    );
    assert_eq!(
        lines,
        [
            "2028-01-23: Panama Canal: starts not listed, was 5:00am",
            "2028-01-23: Panama Canal: ends 2:00pm, was not listed",
        ]
    );
}

#[test]
fn a_stop_added_is_written_as_a_stop() {
    let lines = details(
        vec![day(25, vec![port("Nassau, Bahamas", at(8, 0), at(17, 0))])],
        vec![day(
            25,
            vec![
                port("Nassau, Bahamas", at(8, 0), at(17, 0)),
                port("Cozumel, Mexico", at(18, 0), at(23, 30)),
            ],
        )],
    );
    assert_eq!(
        lines,
        ["2028-01-25: added Cozumel, Mexico, arrives 6:00pm, departs 11:30pm"]
    );
}

#[test]
fn a_stop_removed_is_written_as_a_stop() {
    let lines = details(
        vec![day(
            25,
            vec![
                port("Nassau, Bahamas", at(8, 0), at(17, 0)),
                port("Cozumel, Mexico", at(18, 0), at(23, 30)),
            ],
        )],
        vec![day(25, vec![port("Nassau, Bahamas", at(8, 0), at(17, 0))])],
    );
    assert_eq!(
        lines,
        ["2028-01-25: removed Cozumel, Mexico, arrives 6:00pm, departs 11:30pm"]
    );
}

#[test]
fn a_stop_leaves_out_a_time_clause_when_its_time_is_absent() {
    let base = vec![day(25, vec![port("Nassau, Bahamas", at(8, 0), at(17, 0))])];
    for (stop, written) in [
        (port("Cozumel", None, at(17, 0)), "Cozumel, departs 5:00pm"),
        (port("Cozumel", at(8, 0), None), "Cozumel, arrives 8:00am"),
        (port("Cozumel", None, None), "Cozumel"),
        (
            scenic("Panama Canal", at(6, 0), at(15, 0)),
            "Panama Canal (scenic cruising), starts 6:00am, ends 3:00pm",
        ),
        (
            scenic("Panama Canal", None, at(15, 0)),
            "Panama Canal (scenic cruising), ends 3:00pm",
        ),
        (
            scenic("Panama Canal", at(6, 0), None),
            "Panama Canal (scenic cruising), starts 6:00am",
        ),
        (
            scenic("Panama Canal", None, None),
            "Panama Canal (scenic cruising)",
        ),
    ] {
        let after = vec![day(
            25,
            vec![port("Nassau, Bahamas", at(8, 0), at(17, 0)), stop],
        )];
        assert_eq!(
            details(base.clone(), after),
            [format!("2028-01-25: added {written}")]
        );
    }
}

#[test]
fn stops_reordered_names_the_afters_order() {
    let a = port("Nassau, Bahamas", at(8, 0), at(12, 0));
    let b = port("Cozumel", at(14, 0), at(18, 0));
    let c = scenic("Panama Canal", at(19, 0), at(22, 0));
    let lines = details(
        vec![day(25, vec![a.clone(), b.clone(), c.clone()])],
        vec![day(25, vec![c, a, b])],
    );
    assert_eq!(
        lines,
        ["2028-01-25: stops reordered: Panama Canal, Nassau, Bahamas, Cozumel"]
    );
}

#[test]
fn stops_reordered_names_two_ports_by_name() {
    let a = port("Nassau", at(8, 0), at(12, 0));
    let b = port("Cozumel", at(14, 0), at(18, 0));
    let lines = details(
        vec![day(25, vec![a.clone(), b.clone()])],
        vec![day(25, vec![b, a])],
    );
    assert_eq!(lines, ["2028-01-25: stops reordered: Cozumel, Nassau"]);
}

#[test]
fn the_reorder_line_comes_after_the_days_other_lines() {
    let before = vec![day(
        25,
        vec![
            port("Nassau", at(8, 0), at(12, 0)),
            port("Cozumel", at(14, 0), at(18, 0)),
        ],
    )];
    let after = vec![day(
        25,
        vec![
            port("Cozumel", at(14, 0), at(19, 0)),
            port("Nassau", at(8, 0), at(11, 0)),
        ],
    )];
    let lines = details(before, after);
    assert_eq!(lines.len(), 3, "Two time lines and the reorder: {lines:?}");
    assert_eq!(lines[2], "2028-01-25: stops reordered: Cozumel, Nassau");
    assert_same_lines(
        &lines[..2],
        &[
            "2028-01-25: Cozumel: departs 7:00pm, was 6:00pm",
            "2028-01-25: Nassau: departs 11:00am, was 12:00pm",
        ],
    );
}

#[test]
fn a_day_added_lists_its_stops_joined_by_semicolons() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![
            day(21, vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))]),
            day(
                23,
                vec![
                    scenic("Panama Canal", at(6, 0), at(15, 0)),
                    port("Colón, Panama", at(17, 0), at(21, 0)),
                ],
            ),
        ],
    );
    assert_eq!(
        lines,
        [
            "Day added, 2028-01-23: Panama Canal (scenic cruising), starts 6:00am, ends 3:00pm; \
             Colón, Panama, arrives 5:00pm, departs 9:00pm"
        ]
    );
}

#[test]
fn a_day_removed_lists_its_stops() {
    let lines = details(
        vec![
            day(21, vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))]),
            day(22, vec![port("Nassau", at(8, 0), None)]),
        ],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
    );
    assert_eq!(lines, ["Day removed, 2028-01-22: Nassau, arrives 8:00am"]);
}

#[test]
fn a_day_at_sea_added_or_removed_is_at_sea() {
    let with_sea = vec![
        sea(20),
        day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))]),
    ];
    let without = vec![day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))])];
    assert_eq!(
        details(without.clone(), with_sea.clone()),
        ["Day added, 2028-01-20: At sea"]
    );
    assert_eq!(
        details(with_sea, without),
        ["Day removed, 2028-01-20: At sea"]
    );
}

#[test]
fn days_are_taken_in_date_order_whatever_their_kind() {
    let lines = details(
        vec![
            day(19, vec![port("A", at(8, 0), at(9, 0))]),
            day(21, vec![port("B", at(8, 0), at(23, 0))]),
            day(24, vec![port("C", at(8, 0), at(9, 0))]),
        ],
        vec![
            day(20, vec![port("D", at(8, 0), at(9, 0))]),
            day(21, vec![port("B", at(8, 0), at(22, 0))]),
            day(23, vec![port("E", at(8, 0), at(9, 0))]),
            day(25, vec![port("F", None, at(9, 0))]),
        ],
    );
    assert_eq!(
        lines,
        [
            "Day removed, 2028-01-19: A, arrives 8:00am, departs 9:00am",
            "Day added, 2028-01-20: D, arrives 8:00am, departs 9:00am",
            "2028-01-21: B: departs 10:00pm, was 11:00pm",
            "Day added, 2028-01-23: E, arrives 8:00am, departs 9:00am",
            "Day removed, 2028-01-24: C, arrives 8:00am, departs 9:00am",
            "Day added, 2028-01-25: F, departs 9:00am",
        ]
    );
}

#[test]
fn an_unchanged_day_has_no_line() {
    let same = |departs| {
        vec![
            day(17, vec![port("Fort Lauderdale", None, at(16, 0))]),
            sea(18),
            day(19, vec![port("Oranjestad", at(8, 0), departs)]),
            sea(20),
        ]
    };
    let lines = details(same(at(23, 0)), same(at(22, 0)));
    assert_eq!(
        lines,
        ["2028-01-19: Oranjestad: departs 10:00pm, was 11:00pm"]
    );
}

#[test]
fn an_itinerary_title_change_is_the_first_line() {
    let before = eclipse(vec![day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))])]);
    let mut after = retitled(&before, "EC12D059", "12 Night Ultimate Southern Caribbean");
    after.days = vec![day(21, vec![port("Oranjestad", at(8, 0), at(22, 0))])];
    let lines = details_of(&before, &after);
    assert_eq!(
        lines,
        [
            "Itinerary: 12 Night Ultimate Southern Caribbean (EC12D059), was 12 Night Southern Caribbean (EC12D059)",
            "2028-01-21: Oranjestad: departs 10:00pm, was 11:00pm",
        ]
    );
}

#[test]
fn an_itinerary_code_change_alone_is_a_line() {
    let before = eclipse(vec![sea(18)]);
    let after = retitled(&before, "EC12D060", "12 Night Southern Caribbean");
    assert_eq!(
        details_of(&before, &after),
        [
            "Itinerary: 12 Night Southern Caribbean (EC12D060), was 12 Night Southern Caribbean (EC12D059)"
        ]
    );
}

#[test]
fn a_day_at_sea_becoming_a_port_is_a_stop_removed_and_a_stop_added() {
    // The contract does not fix the order of the two lines.
    let lines = details(
        vec![sea(21)],
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
    );
    assert_same_lines(
        &lines,
        &[
            "2028-01-21: removed At sea",
            "2028-01-21: added Oranjestad, Aruba, arrives 8:00am, departs 11:00pm",
        ],
    );
}

#[test]
fn a_port_becoming_a_day_at_sea_is_a_stop_removed_and_a_stop_added() {
    let lines = details(
        vec![day(
            21,
            vec![port("Oranjestad, Aruba", at(8, 0), at(23, 0))],
        )],
        vec![sea(21)],
    );
    assert_same_lines(
        &lines,
        &[
            "2028-01-21: removed Oranjestad, Aruba, arrives 8:00am, departs 11:00pm",
            "2028-01-21: added At sea",
        ],
    );
}

#[test]
fn a_day_of_several_stops_matches_each_by_kind_and_name() {
    let before = vec![day(
        23,
        vec![
            scenic("Panama Canal", at(6, 0), at(15, 0)),
            port("Colón, Panama", at(17, 0), at(21, 0)),
        ],
    )];
    let after = vec![day(
        23,
        vec![
            scenic("Panama Canal", at(6, 0), at(15, 0)),
            port("Colón, Panama", at(17, 0), at(22, 0)),
        ],
    )];
    assert_eq!(
        details(before, after),
        ["2028-01-23: Colón, Panama: departs 10:00pm, was 9:00pm"]
    );
}

#[test]
fn a_scenic_cruising_and_a_port_of_one_name_are_not_the_same_stop() {
    let lines = details(
        vec![day(23, vec![port("Glacier Bay", at(8, 0), at(17, 0))])],
        vec![day(23, vec![scenic("Glacier Bay", at(8, 0), at(17, 0))])],
    );
    assert_same_lines(
        &lines,
        &[
            "2028-01-23: removed Glacier Bay, arrives 8:00am, departs 5:00pm",
            "2028-01-23: added Glacier Bay (scenic cruising), starts 8:00am, ends 5:00pm",
        ],
    );
}

#[test]
fn two_stops_of_one_name_on_a_day_match_in_order() {
    let first = port("Nassau", at(8, 0), at(10, 0));
    let second = port("Nassau", at(14, 0), at(16, 0));
    let later_second = port("Nassau", at(14, 0), at(17, 0));
    let lines = details(
        vec![day(25, vec![first.clone(), second.clone()])],
        vec![day(25, vec![first.clone(), later_second])],
    );
    assert_eq!(lines, ["2028-01-25: Nassau: departs 5:00pm, was 4:00pm"]);

    // A second call at the same port taken away leaves the second one removed, not the first.
    let lines = details(
        vec![day(25, vec![first.clone(), second])],
        vec![day(25, vec![first])],
    );
    assert_eq!(
        lines,
        ["2028-01-25: removed Nassau, arrives 2:00pm, departs 4:00pm"]
    );
}

#[test]
fn a_second_stop_of_one_name_added_is_the_second_one() {
    let first = port("Nassau", at(8, 0), at(10, 0));
    let second = port("Nassau", at(14, 0), at(16, 0));
    let lines = details(
        vec![day(25, vec![first.clone()])],
        vec![day(25, vec![first, second])],
    );
    assert_eq!(
        lines,
        ["2028-01-25: added Nassau, arrives 2:00pm, departs 4:00pm"]
    );
}

#[test]
fn the_sailings_record_changed_when_only_the_order_of_its_days_differs() {
    // Every day is in both records and none differs, so no line above names the difference.
    let a = day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))]);
    let b = day(22, vec![port("Nassau", at(8, 0), at(17, 0))]);
    let lines = details(vec![a.clone(), b.clone()], vec![b, a]);
    assert_eq!(lines, ["The sailing's record changed."]);
}

#[test]
fn the_sailings_record_changed_line_is_not_added_when_a_difference_was_found() {
    let lines = details(
        vec![day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))])],
        vec![day(21, vec![port("Oranjestad", at(8, 0), at(22, 0))])],
    );
    assert!(!lines.contains(&"The sailing's record changed.".to_owned()));
}

#[test]
fn identical_records_have_no_detail_line() {
    let days = vec![day(21, vec![port("Oranjestad", at(8, 0), at(23, 0))])];
    assert_eq!(details(days.clone(), days), Vec::<String>::new());
}
