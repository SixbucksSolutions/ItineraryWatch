//! A watch's daily summary (E0.6-T01-S01; D6, D7, D9, D67, D96): from a watch's title, a UTC day
//! and, for each of the watch's searches, the day's check or its absence and the day's changes
//! with the records of the versions they name, the email to send, its subject and its plain text,
//! or none.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate is pure: [`summarize`] makes no request, reads no store, no clock and no environment,
//! and takes no time zone. Its caller, v0.6's notifier, reads the day's checks and changes, and
//! the versions they name, from the history (D66), and sends what it returns.
//!
//! # The design calls (D6, D7, D9, D96; docs/epics/v0.6.md, "The design calls in this epic")
//!
//! - **A summary is made only when at least one of the watch's searches was read that day and
//!   changed** (D6, D7). A day of reads with no change is quiet, and [`summarize`] returns `None`.
//! - **A failure alone MUST NOT email a user** (D9): a day on which every search failed, had no
//!   check, or is not one the checker checks, and nothing changed, is `None` too. The admins'
//!   alert (the `alert` crate, E0.6-T01-S02, E0.9-T02-S02) covers it.
//! - **A summary sent anyway lists every search of the watch that could not be checked, and why in
//!   a few words** (D9, D96): a failed check by its D9 reason, never its detail; a search with no
//!   check for the day; and a URL the checker does not check, so that none fails silently (D96).
//!   **A search with no check for the day whose cruise line is paused** (E0.9-T02-S03, D147, 5)
//!   is listed as `- Celebrity: not checked today (checks of this cruise line are paused).`
//!   ([`SearchStatus::Paused`]) in place of "no check ran today."; one that was checked that day
//!   is listed from its check as usual.
//! - **Each cruise line's section links to the watch's own search URL for that line, written out
//!   in full, and names each sailing in full**: its ship, its departure date, and its itinerary's
//!   title and code. **A summary MUST NOT carry a link to a sailing's page on a cruise line's
//!   site**, since neither line's answer gives one (D96, 6).
//! - **A summary says what changed in words**, from the two records a change names: a new or
//!   removed sailing with its dates and itinerary; for a changed one, its itinerary if that
//!   changed, then each day and each stop added or removed, each time changed with its old and new
//!   value, and stops reordered, a day of several stops (D59) stop by stop.
//! - **With a web origin, each sailing's line is followed by its history page's URL on a line of
//!   its own** (E0.8-T01-S03, D120): [`summarize_with_links`], `<origin>/sailings/<id>`, the
//!   sailing's id from [`SailingLinks`] (E0.8-T06-S01, D140), for a new, a changed and a removed
//!   sailing alike, since a removed sailing's history is kept (D10). **A sailing whose id the
//!   caller does not give gets no URL**, and the caller warns of it (D141, 4); **the crate never
//!   makes an id up.** **With no origin the text is exactly [`summarize`]'s.**
//! - **The email is plain text**, its links written out in full (D96).
//! - **Dates and times follow D67**: a date `YYYY-MM-DD`, a time `h:mm` then `am` or `pm`, with
//!   no leading zero and no space. A port's or a scenic cruising's time is the line's local time,
//!   with no zone (D57).
//! - **A summary shows no check's time, only the UTC day its checks are for**, headed
//!   `Changes found on <YYYY-MM-DD>, UTC.` A summary reports what changed on a day, which a
//!   check's time does not change, and D96, 5 would show a check's time in each recipient's own
//!   zone: without one, the crate takes no time zone, and one text serves every recipient of the
//!   watch. The admins' alert (the `alert` crate, E0.6-T01-S02) is where a check's time is shown,
//!   and that crate owns time zones: T02's notifier MAY add each check's time to a summary, in the
//!   recipient's own zone, through it; this crate never does.
//!
//! # The input it refuses
//!
//! [`summarize`] returns a [`SummaryError`], never a panic, when the input does not hold together:
//! the title is empty after trimming; the title, after trimming, or a search's URL holds a control
//! character, such as a newline, which would break the email's subject header or the text's
//! lines; two searches share a cruise line (D2); a change is dated
//! another day; a change's version numbers do not fit its kind; a change's record is missing
//! where it names a version, or present where it names none; or a record is of another sailing
//! than its change's, or of another line than its search's. Anything else is accepted.
//!
//! # The text
//!
//! ```text
//! Caribbean 2028
//! Changes found on 2026-12-02, UTC.
//!
//! Celebrity
//! https://www.celebritycruises.com/cruises?search=nights:9~11
//! Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)
//!   2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm
//!   2028-01-23: removed Kralendijk, Bonaire, arrives 8:00am, departs 5:00pm
//! New: Celebrity Beyond, 2028-01-20 to 2028-01-29: 9 Night Eastern Caribbean (BE09E001)
//!
//! Not checked today:
//! - Norwegian: couldn't be checked today (the site refused the request).
//!
//! ItineraryWatch checks each search once a day and writes only when something changed.
//! ```
//!
//! (The URL and the sailings are examples, not data.) With a web origin, such as
//! `https://example.com`, and the sailing's id, a line follows each sailing's own:
//!
//! ```text
//! Changed: Celebrity Eclipse, departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)
//! https://example.com/sailings/3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13
//!   2028-01-21: Oranjestad, Aruba: departs 10:00pm, was 11:00pm
//! ```

mod origin;
mod words;

use std::collections::BTreeMap;
use std::fmt;

pub use origin::{WebOrigin, WebOriginError};
pub use words::differences;

use history::{Change, ChangeKind, Uuid};
use report::CruiseLine;
use sailing::{Date, Failure, Sailing, SailingKey};

/// One of a watch's searches, and what the day holds for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchDay {
    /// The search's cruise line. A watch holds at most one search a line (D2).
    pub line: CruiseLine,
    /// The watch's own search URL for that line: the section's link.
    pub url: String,
    /// What the day holds for it.
    pub status: SearchStatus,
}

/// What a UTC day holds for one of a watch's searches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    /// The checker does not check this URL (D96): it is never checked.
    NotConfigured,
    /// The search has no check for the day (D96 counts it as not checked).
    NoCheck,
    /// The search has no check for the day **and its cruise line is paused** (E0.9-T02-S03, D147,
    /// 5, D152): the dispatcher did not queue it. **A paused line's search that was checked that
    /// day is [`SearchStatus::Read`] or [`SearchStatus::Failed`] from its check as usual**: it was
    /// queued before the pause.
    Paused,
    /// The day's check failed, with its D9 reason and detail.
    Failed(Failure),
    /// The day's check read the search; the day's changes, each with the versions it names.
    /// Empty when nothing changed.
    Read(Vec<DayChange>),
}

/// One change of the day, with the records of the versions it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayChange {
    /// The change, as `history` stores it.
    pub change: Change,
    /// The record of `change.before`: `None` exactly when `change.before` is.
    pub before: Option<Sailing>,
    /// The record of `change.after`: `None` exactly when `change.after` is.
    pub after: Option<Sailing>,
}

/// Where a summary's sailings link to (E0.8-T06-S01; D140, D141, D143): the web app's origin, and
/// each sailing's id, **as read from the data table's id item**, for a day's run and a rehearsal
/// step alike. A sailing `ids` does not hold gets no link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SailingLinks<'a> {
    /// The web app's origin.
    pub origin: &'a WebOrigin,
    /// Each sailing's id, by its key.
    pub ids: &'a BTreeMap<SailingKey, Uuid>,
}

impl SailingLinks<'_> {
    /// The URL of the sailing `key`'s page, `<origin>/sailings/<id>`, or `None` when `ids` holds
    /// no id for it.
    #[must_use]
    pub fn url(&self, key: &SailingKey) -> Option<String> {
        self.ids.get(key).map(|id| self.origin.sailing_url(*id))
    }
}

/// A summary to send: its subject and its plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The email's subject.
    pub subject: String,
    /// The email's plain-text body, lines ended by `\n`, ending with one `\n`.
    pub text: String,
}

/// Which of a change's two records a [`SummaryError`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The record of the version the search saw before: the change's `before`.
    Before,
    /// The record of the version the search sees now: the change's `after`.
    After,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Before => "before",
            Self::After => "after",
        })
    }
}

/// Which input a [`SummaryError::ControlCharacter`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The watch's title, after trimming.
    Title,
    /// The watch's search URL for this cruise line.
    Url(CruiseLine),
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Title => f.write_str("The watch's title"),
            Self::Url(line) => write!(f, "The watch's {} search URL", words::line_name(*line)),
        }
    }
}

/// Why a summary cannot be made. Its `Display` text is for a person, and starts with a capital.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SummaryError {
    /// The watch's title is empty after trimming.
    EmptyTitle,
    /// The watch's title, after trimming, or one of its search URLs holds a control character
    /// ([`char::is_control`]), such as a newline: one in the title would break the email's subject
    /// header, and one in either would break the text's lines. The character is not named.
    ControlCharacter(Field),
    /// Two of the watch's searches are for this cruise line: a watch holds at most one search a
    /// line (D2).
    LineRepeated(CruiseLine),
    /// A change is dated another day than the summary's.
    ChangeOnAnotherDay {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
        /// The change's own day.
        change_day: Date,
    },
    /// A change's version numbers do not fit its kind: a new sailing names an `after` version and
    /// no `before`, a removed one a `before` and no `after`, and a changed one both.
    VersionsDoNotFitKind {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
    },
    /// A change names a version on this side and holds no record of it.
    RecordMissing {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
        /// The side with no record.
        side: Side,
    },
    /// A change holds a record on this side and names no version there.
    RecordUnexpected {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
        /// The side with a record.
        side: Side,
    },
    /// A change's record on this side is of another sailing than the change's: its key differs.
    RecordOfAnotherSailing {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
        /// The side whose record is another sailing's.
        side: Side,
    },
    /// A change's record on this side is of another cruise line than its search's.
    RecordOfAnotherLine {
        /// The search's cruise line.
        line: CruiseLine,
        /// The change's sailing.
        key: SailingKey,
        /// The side whose record is another line's.
        side: Side,
    },
}

impl fmt::Display for SummaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// The change's sailing and search, as a sentence's subject.
        fn change(f: &mut fmt::Formatter<'_>, line: CruiseLine, key: &SailingKey) -> fmt::Result {
            write!(
                f,
                "The change to {}, departing {}, in the {} search",
                key.ship,
                key.departure,
                words::line_name(line)
            )
        }
        match self {
            Self::EmptyTitle => f.write_str("The watch's title is empty"),
            Self::ControlCharacter(field) => write!(f, "{field} holds a control character"),
            Self::LineRepeated(line) => write!(
                f,
                "Two of the watch's searches are for {}, and a watch holds at most one a line",
                words::line_name(*line)
            ),
            Self::ChangeOnAnotherDay {
                line,
                key,
                change_day,
            } => {
                change(f, *line, key)?;
                write!(f, " is dated another day, {change_day}")
            }
            Self::VersionsDoNotFitKind { line, key } => {
                change(f, *line, key)?;
                f.write_str(" names versions that do not fit its kind")
            }
            Self::RecordMissing { line, key, side } => {
                change(f, *line, key)?;
                write!(f, " names a {side} version and holds no record of it")
            }
            Self::RecordUnexpected { line, key, side } => {
                change(f, *line, key)?;
                write!(f, " holds a {side} record and names no {side} version")
            }
            Self::RecordOfAnotherSailing { line, key, side } => {
                change(f, *line, key)?;
                write!(f, " holds a {side} record of another sailing")
            }
            Self::RecordOfAnotherLine { line, key, side } => {
                change(f, *line, key)?;
                write!(f, " holds a {side} record of another cruise line")
            }
        }
    }
}

impl std::error::Error for SummaryError {}

/// The last line of every summary.
const FOOTER: &str =
    "ItineraryWatch checks each search once a day and writes only when something changed.";

/// The day's summary for a watch, or `None` when no search of it changed (D7, D9).
///
/// `title` is the watch's title, trimmed for the summary; `day` is the UTC day the summary is for;
/// `searches` are the watch's searches, in the order their sections and their lines under "Not
/// checked today:" are written. The crate's documentation gives the text.
///
/// It is `Some` exactly when at least one search is [`SearchStatus::Read`] with at least one
/// change. A day of only failed, missing or unconfigured searches, or of reads with no change, is
/// `None`, even when every search failed: a failure alone MUST NOT email a user (D9).
///
/// # Errors
///
/// A [`SummaryError`] when the input does not hold together, as the crate's documentation lists,
/// whether or not anything changed.
pub fn summarize(
    title: &str,
    day: Date,
    searches: &[SearchDay],
) -> Result<Option<Summary>, SummaryError> {
    summarize_with_links(title, day, searches, None)
}

/// [`summarize`], with each sailing's line followed by its history page's URL when `page_links`
/// is given (E0.8-T01-S03, D120; E0.8-T06-S01, D140).
///
/// **The URL is on a line of its own, `<origin>/sailings/<id>`** ([`SailingLinks::url`]), after
/// the sailing's heading line and before a changed sailing's differences, for a new, a changed and
/// a removed sailing alike: a removed sailing's history is kept (D10). **A sailing whose id
/// `page_links` does not hold gets no URL** (D141, 4). Each section keeps its search URL (D96).
/// **With `page_links` `None` the text is exactly [`summarize`]'s**, and the summary stays plain
/// text.
///
/// # Errors
///
/// The same as [`summarize`].
pub fn summarize_with_links(
    title: &str,
    day: Date,
    searches: &[SearchDay],
    page_links: Option<&SailingLinks<'_>>,
) -> Result<Option<Summary>, SummaryError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(SummaryError::EmptyTitle);
    }
    if has_control(title) {
        return Err(SummaryError::ControlCharacter(Field::Title));
    }
    check(day, searches)?;

    let changes: usize = searches
        .iter()
        .map(|search| match &search.status {
            SearchStatus::Read(changes) => changes.len(),
            _ => 0,
        })
        .sum();
    if changes == 0 {
        return Ok(None);
    }

    let subject = format!(
        "ItineraryWatch: {title}: {changes} {} on {day}",
        if changes == 1 { "change" } else { "changes" }
    );

    let mut lines: Vec<String> = vec![
        title.to_owned(),
        format!("Changes found on {day}, UTC."),
        String::new(),
    ];
    for search in searches {
        let SearchStatus::Read(changes) = &search.status else {
            continue;
        };
        lines.push(words::line_name(search.line).to_owned());
        lines.push(search.url.clone());
        if changes.is_empty() {
            lines.push("No changes.".to_owned());
        } else {
            let mut ordered: Vec<&DayChange> = changes.iter().collect();
            ordered.sort_by_key(|change| {
                (
                    kind_rank(change.change.kind),
                    change.change.key.departure,
                    change.change.key.ship.as_str(),
                )
            });
            for change in ordered {
                words::change_lines_with(change, page_links, &mut lines);
            }
        }
        lines.push(String::new());
    }

    let not_checked: Vec<String> = searches
        .iter()
        .filter_map(|search| {
            let why = match &search.status {
                SearchStatus::Read(_) => return None,
                SearchStatus::NotConfigured => {
                    "this search is not one ItineraryWatch checks yet.".to_owned()
                }
                SearchStatus::NoCheck => "no check ran today.".to_owned(),
                SearchStatus::Paused => {
                    "not checked today (checks of this cruise line are paused).".to_owned()
                }
                SearchStatus::Failed(failure) => format!(
                    "couldn't be checked today ({}).",
                    words::failure_words(failure.reason)
                ),
            };
            Some(format!("- {}: {why}", words::line_name(search.line)))
        })
        .collect();
    if !not_checked.is_empty() {
        lines.push("Not checked today:".to_owned());
        lines.extend(not_checked);
        lines.push(String::new());
    }
    lines.push(FOOTER.to_owned());

    let mut text = lines.join("\n");
    text.push('\n');
    Ok(Some(Summary { subject, text }))
}

/// Where a change's kind sorts in its section: changed, then new, then removed.
const fn kind_rank(kind: ChangeKind) -> u8 {
    match kind {
        ChangeKind::Changed => 0,
        ChangeKind::New => 1,
        ChangeKind::Removed => 2,
    }
}

/// Whether `text` holds a control character, such as a newline or a carriage return.
fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// Every refusal [`summarize`] makes but the title's, in the order the searches and their
/// changes are given.
fn check(day: Date, searches: &[SearchDay]) -> Result<(), SummaryError> {
    for (index, search) in searches.iter().enumerate() {
        if searches[..index]
            .iter()
            .any(|earlier| earlier.line == search.line)
        {
            return Err(SummaryError::LineRepeated(search.line));
        }
        if has_control(&search.url) {
            return Err(SummaryError::ControlCharacter(Field::Url(search.line)));
        }
        let SearchStatus::Read(changes) = &search.status else {
            continue;
        };
        for change in changes {
            check_change(day, search.line, change)?;
        }
    }
    Ok(())
}

/// The refusals for one change of the search of `line`.
fn check_change(day: Date, line: CruiseLine, day_change: &DayChange) -> Result<(), SummaryError> {
    let change = &day_change.change;
    let key = || change.key.clone();
    if change.day != day {
        return Err(SummaryError::ChangeOnAnotherDay {
            line,
            key: key(),
            change_day: change.day,
        });
    }
    let fits = match change.kind {
        ChangeKind::New => change.before.is_none() && change.after.is_some(),
        ChangeKind::Removed => change.before.is_some() && change.after.is_none(),
        ChangeKind::Changed => change.before.is_some() && change.after.is_some(),
    };
    if !fits {
        return Err(SummaryError::VersionsDoNotFitKind { line, key: key() });
    }
    for (side, version, record) in [
        (Side::Before, change.before, &day_change.before),
        (Side::After, change.after, &day_change.after),
    ] {
        match (version, record) {
            (Some(_), None) => {
                return Err(SummaryError::RecordMissing {
                    line,
                    key: key(),
                    side,
                });
            }
            (None, Some(_)) => {
                return Err(SummaryError::RecordUnexpected {
                    line,
                    key: key(),
                    side,
                });
            }
            (None, None) => {}
            (Some(_), Some(record)) => {
                if record.key() != change.key {
                    return Err(SummaryError::RecordOfAnotherSailing {
                        line,
                        key: key(),
                        side,
                    });
                }
                if record.cruise_line != line {
                    return Err(SummaryError::RecordOfAnotherLine {
                        line,
                        key: key(),
                        side,
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
