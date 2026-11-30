//! The common sailing record (D5, D59): a sailing, its itinerary and its days, each with its
//! stops, in no cruise line's terms.

use std::fmt;

use report::CruiseLine;
use serde::{Deserialize, Serialize};

use crate::{Date, TimeOfDay};

/// An itinerary, as the cruise line names it (D5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Itinerary {
    /// The line's own code for the itinerary, such as `EC12D059`.
    pub code: String,
    /// The itinerary's title as the line gives it, such as "12 Night Ultimate Southern Caribbean".
    pub title: String,
}

/// A port and its times, each absent when the line does not list it, never guessed.
///
/// Each time is the port's local time of day as the line lists it, with no time zone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    /// The port's name, as the line gives it, such as "Oranjestad, Aruba".
    pub name: String,
    /// When the ship arrives, or `None` when the line does not list it, such as on the day a
    /// sailing departs.
    pub arrival: Option<TimeOfDay>,
    /// When the ship departs, or `None` when the line does not list it, such as on the day a
    /// sailing ends.
    pub departure: Option<TimeOfDay>,
}

/// Scenic cruising (D59), such as a canal transit or a glacier: its name and the times it starts
/// and ends, each absent when the line does not list it, never guessed.
///
/// Each time is the local time of day as the line lists it, with no time zone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenicCruising {
    /// What the ship cruises, as the line names it, such as "Panama Canal".
    pub name: String,
    /// When the cruising starts, or `None` when the line does not list it.
    pub start: Option<TimeOfDay>,
    /// When the cruising ends, or `None` when the line does not list it.
    pub end: Option<TimeOfDay>,
}

/// One stop of a day (D5, D59): a port, scenic cruising, or a day at sea.
///
/// On the wire it is tagged by `kind`: `"port"` or `"scenic_cruising"` with its fields beside it,
/// or `"at_sea"` alone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stop {
    /// A port, with its times.
    Port(Port),
    /// Scenic cruising, with its times.
    ScenicCruising(ScenicCruising),
    /// A day at sea, which MUST be its day's only stop.
    AtSea,
}

/// One day of a sailing (D59): its date and an ordered list of one or more stops, in the order
/// the line lists them.
///
/// **A day at sea MUST be the day's only stop.** The fields are private, so that every [`Day`],
/// whether built or deserialised, holds at least one stop and never a day at sea beside another
/// stop. Two days are equal when their dates and stops are, in the same order (D10).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "RawDay")]
pub struct Day {
    date: Date,
    stops: Vec<Stop>,
}

impl Day {
    /// The day, with its stops in the line's order.
    ///
    /// # Errors
    ///
    /// [`DayError::NoStops`] when `stops` is empty, and [`DayError::AtSeaNotAlone`] when it holds
    /// [`Stop::AtSea`] beside any other stop, another [`Stop::AtSea`] included.
    pub fn new(date: Date, stops: Vec<Stop>) -> Result<Self, DayError> {
        if stops.is_empty() {
            return Err(DayError::NoStops);
        }
        if stops.len() > 1 && stops.contains(&Stop::AtSea) {
            return Err(DayError::AtSeaNotAlone);
        }
        Ok(Self { date, stops })
    }

    /// A day at sea: [`Stop::AtSea`] alone.
    #[must_use]
    pub fn at_sea(date: Date) -> Self {
        Self {
            date,
            stops: vec![Stop::AtSea],
        }
    }

    /// A day with one stop, the port.
    #[must_use]
    pub fn port(date: Date, port: Port) -> Self {
        Self {
            date,
            stops: vec![Stop::Port(port)],
        }
    }

    /// The day's date.
    #[must_use]
    pub const fn date(&self) -> Date {
        self.date
    }

    /// The day's stops, one or more, in the line's order.
    #[must_use]
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }
}

/// A day as it is read, before [`Day::new`] checks its stops.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDay {
    date: Date,
    stops: Vec<Stop>,
}

impl TryFrom<RawDay> for Day {
    type Error = DayError;

    fn try_from(raw: RawDay) -> Result<Self, Self::Error> {
        Self::new(raw.date, raw.stops)
    }
}

/// Why a list of stops cannot be a [`Day`]. Its text is for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayError {
    /// The list is empty: a day MUST hold at least one stop.
    NoStops,
    /// The list holds a day at sea beside another stop: a day at sea MUST be the day's only stop.
    AtSeaNotAlone,
}

impl fmt::Display for DayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoStops => "A day holds no stops",
            Self::AtSeaNotAlone => "A day at sea is not the day's only stop",
        })
    }
}

impl std::error::Error for DayError {}

/// One departure on an itinerary (D5): its cruise line, ship and departure date identify it (D11),
/// and [`Sailing::key`] gives them.
///
/// Two sailings with the same fields and the same days, in the same order, are equal (D10). The
/// derived order sorts by cruise line, ship and departure date, then by the rest, so the fields'
/// order MUST NOT change.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sailing {
    /// The cruise line.
    pub cruise_line: CruiseLine,
    /// The ship's name, such as "Celebrity Eclipse".
    pub ship: String,
    /// The departure date.
    pub departure: Date,
    /// The itinerary the sailing is on.
    pub itinerary: Itinerary,
    /// Each day of the sailing, in the order the line lists them.
    pub days: Vec<Day>,
}

impl Sailing {
    /// What identifies the sailing (D11): its cruise line, ship and departure date.
    #[must_use]
    pub fn key(&self) -> SailingKey {
        SailingKey {
            cruise_line: self.cruise_line,
            ship: self.ship.clone(),
            departure: self.departure,
        }
    }
}

/// What identifies a sailing (D11): its cruise line, ship and departure date.
///
/// A sailing has one history, shared by every search that lists it (D10, D11).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SailingKey {
    /// The cruise line.
    pub cruise_line: CruiseLine,
    /// The ship's name.
    pub ship: String,
    /// The departure date.
    pub departure: Date,
}
