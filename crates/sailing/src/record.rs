//! The common sailing record (D5): a sailing, its itinerary and its days, in no cruise line's
//! terms.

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

/// A port day's port and its times, each absent when the line does not list it, never guessed.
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

/// What a day is: a port, or a day at sea (D5).
///
/// On the wire it is flat in its [`Day`], tagged by `kind`: `"port"` with the port's fields beside
/// it, or `"at_sea"` alone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stop {
    /// A day in port.
    Port(Port),
    /// A day at sea.
    AtSea,
}

/// One day of a sailing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// The day's date.
    pub date: Date,
    /// Where the ship is that day: its `kind` and, for a port, the port's fields, on the wire.
    #[serde(flatten)]
    pub stop: Stop,
}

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
