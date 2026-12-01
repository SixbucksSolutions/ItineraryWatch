//! The vocabulary the crates share, and v0.1's probe report, ported from v0.1's `report.ts`
//! (removed with v0.1's Worker in E0.2-T02-S03) in E0.2-T01-S01 (the v0.1 epic,
//! `docs/epics/v0.1.md`). No crate makes a [`ProbeReport`] since E0.5-T03-S02, when the probe's
//! Norwegian half moved to the adapter: it is kept so that v0.1's wire format still reads.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A probe MUST report [`Outcome::Read`] only when it positively recognised the response as the
//!   search's results. Every other response MUST be [`Outcome::Failed`] with a [`FailureReason`]
//!   (D9). **A 200 alone MUST NOT count as a read.**
//! - A report's `reason` is null exactly when its `outcome` is `"read"`. [`Verdict`] holds the two
//!   together, so a read with a reason, or a failure without one, cannot be built and does not
//!   deserialise.
//! - A probe MUST load each search once, with no loops or retries: one plain request, or, in v0.1,
//!   one page load through Browser Rendering. Where the search's results carry no departure dates,
//!   a plain-fetch probe MAY also make one request for each of the first 3 results' sailings (D23),
//!   each recorded in `subrequests`.
//! - A plain-fetch report's `browser` MUST be null; a Browser Rendering report's MUST NOT be.
//!
//! The AWS backend reads every line with plain requests only (D32, D34). [`ProbeMethod`] keeps
//! `browser_rendering`, and [`BrowserFacts`] is kept, only so that v0.1's records still
//! deserialise.
//!
//! The JSON is v0.1's wire format: field names in camelCase, enum values in `snake_case`, and an
//! absent value written as `null`, never left out. Reading is more lenient, as serde is by
//! default: a field that can be null reads as null when it is missing, and an unknown field is
//! ignored. Serde's `deny_unknown_fields` does not work beside the `flatten` that [`Verdict`] is
//! written with, so it is not used.

mod redirect;

use serde::{Deserialize, Serialize};

pub use redirect::{MAX_LOCATION_CHARS, Redirect, redirect_sentence};

/// The cruise lines that have a probe. They order as they are declared here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CruiseLine {
    /// Celebrity Cruises.
    Celebrity,
    /// Norwegian Cruise Line.
    Norwegian,
}

/// How the probe loaded the search: one plain request, or one page load through Browser Rendering.
///
/// The AWS backend uses only [`ProbeMethod::PlainFetch`] (D32, D34).
/// [`ProbeMethod::BrowserRendering`] is kept so that v0.1's records still deserialise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeMethod {
    /// One plain HTTP request to the line's own API.
    PlainFetch,
    /// One page load through Cloudflare's Browser Rendering, in v0.1 only.
    BrowserRendering,
}

/// Whether a probe read the search's results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The probe positively recognised the response as the search's results. A 200 alone MUST
    /// NOT count as a read (D9).
    Read,
    /// The probe could not read the search's results, for the reason the report gives.
    Failed,
}

/// Why a read failed. Each names one kind of failure, so a run's record can be compared across
/// lines and methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureReason {
    /// The request threw before any response: DNS, TLS, a reset connection or a timeout.
    Unreachable,
    /// The site refused the request: a 401, 403 or 429, or a block page such as Akamai's "Access
    /// Denied".
    Refused,
    /// The site answered with a bot challenge or sensor page instead of the search.
    Challenge,
    /// The site answered with a maintenance page, such as Celebrity's 200 "Under Maintenance".
    MaintenancePage,
    /// Any other status than 200 that is not a refusal.
    HttpStatus,
    /// The body was meant to be JSON and did not parse as JSON.
    NotJson,
    /// The body parsed, but did not hold what the probe looks for where it looks for it.
    UnexpectedShape,
    /// The response did not echo the search's own filters, so it may be some other search's
    /// results.
    FiltersNotEchoed,
    /// The response said there are more results than it held, so the read is partial.
    Incomplete,
    /// The site answered for another market than the search's, or did not say which market it
    /// answered for where the line's reader checks it (D9, D33).
    OtherMarket,
    /// No results, and nothing in the response said the site itself found none (D9).
    EmptyUnconfirmed,
    /// The probe for this line is not written yet.
    NotImplemented,
    /// The Browser Rendering binding could not launch a browser, or the browser failed, before the
    /// site's answer could be judged. It is not the site's doing. Only v0.1's records hold it.
    BrowserError,
}

impl FailureReason {
    /// The reason's name on the wire, such as `"not_json"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Refused => "refused",
            Self::Challenge => "challenge",
            Self::MaintenancePage => "maintenance_page",
            Self::HttpStatus => "http_status",
            Self::NotJson => "not_json",
            Self::UnexpectedShape => "unexpected_shape",
            Self::FiltersNotEchoed => "filters_not_echoed",
            Self::Incomplete => "incomplete",
            Self::OtherMarket => "other_market",
            Self::EmptyUnconfirmed => "empty_unconfirmed",
            Self::NotImplemented => "not_implemented",
            Self::BrowserError => "browser_error",
        }
    }
}

impl std::fmt::Display for FailureReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The outcome of a read together with its reason, so that the two cannot disagree.
///
/// On the wire it is two fields, `outcome` and `reason`, and `reason` is null exactly when
/// `outcome` is `"read"`. Deserialising any other pair fails with a [`VerdictError`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "VerdictWire", into = "VerdictWire")]
pub enum Verdict {
    /// The search's results were read.
    Read,
    /// The search's results could not be read, for this reason.
    Failed(FailureReason),
}

impl Verdict {
    /// Builds a verdict from its two wire fields.
    ///
    /// # Errors
    ///
    /// Returns a [`VerdictError`] unless `reason` is null exactly when `outcome` is a read: a read
    /// with a reason, or a failure without one, is refused.
    pub const fn from_parts(
        outcome: Outcome,
        reason: Option<FailureReason>,
    ) -> Result<Self, VerdictError> {
        match (outcome, reason) {
            (Outcome::Read, None) => Ok(Self::Read),
            (Outcome::Failed, Some(reason)) => Ok(Self::Failed(reason)),
            (Outcome::Read, Some(reason)) => Err(VerdictError::ReadWithReason(reason)),
            (Outcome::Failed, None) => Err(VerdictError::FailedWithoutReason),
        }
    }

    /// The verdict's outcome.
    #[must_use]
    pub const fn outcome(self) -> Outcome {
        match self {
            Self::Read => Outcome::Read,
            Self::Failed(_) => Outcome::Failed,
        }
    }

    /// The verdict's reason: null exactly when the outcome is a read.
    #[must_use]
    pub const fn reason(self) -> Option<FailureReason> {
        match self {
            Self::Read => None,
            Self::Failed(reason) => Some(reason),
        }
    }

    /// Whether the search's results were read.
    #[must_use]
    pub const fn is_read(self) -> bool {
        matches!(self, Self::Read)
    }
}

/// Why an `outcome` and a `reason` do not make a [`Verdict`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerdictError {
    /// The outcome was a read, but a reason was given.
    ReadWithReason(FailureReason),
    /// The outcome was a failure, but no reason was given.
    FailedWithoutReason,
}

impl std::fmt::Display for VerdictError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadWithReason(reason) => {
                write!(f, "A read has no reason, but this one has `{reason}`")
            }
            Self::FailedWithoutReason => {
                f.write_str("A failed read has a reason, but this one has none")
            }
        }
    }
}

impl std::error::Error for VerdictError {}

/// A [`Verdict`] as it is on the wire: two fields, which could disagree with each other.
#[derive(Serialize, Deserialize)]
struct VerdictWire {
    outcome: Outcome,
    reason: Option<FailureReason>,
}

impl TryFrom<VerdictWire> for Verdict {
    type Error = VerdictError;

    fn try_from(wire: VerdictWire) -> Result<Self, Self::Error> {
        Self::from_parts(wire.outcome, wire.reason)
    }
}

impl From<Verdict> for VerdictWire {
    fn from(verdict: Verdict) -> Self {
        Self {
            outcome: verdict.outcome(),
            reason: verdict.reason(),
        }
    }
}

/// What a count counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountUnit {
    /// Each result is an itinerary, which can have several sailings.
    Itineraries,
    /// Each result is one sailing.
    Sailings,
    /// The response does not say what it counted.
    Unknown,
}

/// The HTTP facts of the response the report is about. All are null when no response came back:
/// see [`HttpFacts::NO_RESPONSE`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpFacts {
    /// The response's status.
    pub status: Option<u16>,
    /// The response's `server` header.
    pub server: Option<String>,
    /// The response's `content-type` header.
    pub content_type: Option<String>,
    /// The cache's status for the response, such as `HIT`: Cloudflare's `cf-cache-status` in v0.1's
    /// records, and the `desc` of Akamai's `server-timing: cdn-cache` entry on AWS.
    pub cache_status: Option<String>,
    /// The response's `age` in seconds, as sent: how long a cache has held it.
    pub age: Option<String>,
}

impl HttpFacts {
    /// The HTTP facts when no response came back.
    pub const NO_RESPONSE: Self = Self {
        status: None,
        server: None,
        content_type: None,
        cache_status: None,
        age: None,
    };
}

/// How many results the search has, and what kind of thing it counted (D5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultCount {
    /// The number of results.
    pub value: u64,
    /// What each result is.
    pub unit: CountUnit,
}

/// Results on one ship.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShipCount {
    /// The ship's name, such as "Celebrity Eclipse", or its code when no name is known.
    pub ship: String,
    /// The line's own code for the ship, such as "EC", when known.
    pub ship_code: Option<String>,
    /// The number of results on the ship.
    pub count: u64,
}

/// One of the first few results, by ship and departure date (D5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultSummary {
    /// The ship's name, or its code when no name is known.
    pub ship: String,
    /// The sailing's departure date, `YYYY-MM-DD`, or null when the response does not give one.
    pub departure_date: Option<String>,
    /// The line's code for the itinerary, such as `EC12D059`, when known.
    pub itinerary_code: Option<String>,
    /// The itinerary's title as the line gives it, when known.
    pub title: Option<String>,
}

/// One request made after the search itself, such as a sailings request (D23).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subrequest {
    /// The URL requested.
    pub url: String,
    /// Whether it was read, and why not when it was not: its `outcome` and `reason` on the wire.
    #[serde(flatten)]
    pub verdict: Verdict,
    /// The HTTP facts of its response.
    pub http: HttpFacts,
}

/// The market the site served, when it says (Norwegian's `x-nclh-country`, a `currencyCode`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Market {
    /// The country the site served, as it names it.
    pub country: Option<String>,
    /// The currency the site priced in, as it names it.
    pub currency: Option<String>,
}

/// What the browser saw on a Browser Rendering load. Only v0.1's records hold it (D34).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserFacts {
    /// The URL the page ended on, or null when the load never got that far.
    pub final_url: Option<String>,
    /// The page's `<title>`, or null.
    pub title: Option<String>,
    /// `navigator.webdriver` as the page saw it; null when it was not read.
    pub webdriver: Option<bool>,
    /// `navigator.userAgent` as the page saw it; null when it was not read.
    pub user_agent: Option<String>,
    /// How many responses the page fetched that the line's reader watches.
    pub watched_responses: u64,
}

/// What one probe run read from one search, or exactly why it could not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeReport {
    /// The cruise line searched.
    pub line: CruiseLine,
    /// How the probe loaded the search.
    pub method: ProbeMethod,
    /// The search URL a user would use on the line's site (D2).
    pub search_url: String,
    /// The URL the probe fetched for it, which can differ, such as Norwegian's search API.
    pub request_url: String,
    /// When the search was fetched, ISO 8601 in UTC.
    pub fetched_at: String,
    /// Whether the search was read, and why not when it was not: its `outcome` and `reason` on
    /// the wire, with `reason` null exactly when `outcome` is `"read"`.
    #[serde(flatten)]
    pub verdict: Verdict,
    /// The HTTP facts of the search's response.
    pub http: HttpFacts,
    /// One sentence on what was seen, for a person reading the report.
    pub detail: String,
    /// Null when the count could not be read.
    pub count: Option<ResultCount>,
    /// Null when the response does not give counts per ship.
    pub per_ship: Option<Vec<ShipCount>>,
    /// Null when the response does not give results by ship and departure date.
    pub results: Option<Vec<ResultSummary>>,
    /// The market the site served, or null when it does not say.
    pub market: Option<Market>,
    /// The requests made after the search itself, in the order they were made.
    pub subrequests: Vec<Subrequest>,
    /// What the report cannot say and why, such as a results request that is not known.
    pub notes: Vec<String>,
    /// What the browser saw, on a Browser Rendering report; null on every plain-fetch report.
    pub browser: Option<BrowserFacts>,
}

impl ProbeReport {
    /// The report's outcome.
    #[must_use]
    pub const fn outcome(&self) -> Outcome {
        self.verdict.outcome()
    }

    /// The report's reason: null exactly when the outcome is a read.
    #[must_use]
    pub const fn reason(&self) -> Option<FailureReason> {
        self.verdict.reason()
    }
}

#[cfg(test)]
mod tests {
    use super::{FailureReason, HttpFacts, Outcome, Verdict, VerdictError};

    #[test]
    fn a_read_has_no_reason() {
        assert_eq!(Verdict::from_parts(Outcome::Read, None), Ok(Verdict::Read));
        assert_eq!(Verdict::Read.reason(), None);
        assert_eq!(Verdict::Read.outcome(), Outcome::Read);
        assert!(Verdict::Read.is_read());
    }

    #[test]
    fn a_failure_has_its_reason() {
        let verdict = Verdict::from_parts(Outcome::Failed, Some(FailureReason::Refused));
        assert_eq!(verdict, Ok(Verdict::Failed(FailureReason::Refused)));
        let verdict = Verdict::Failed(FailureReason::Refused);
        assert_eq!(verdict.outcome(), Outcome::Failed);
        assert_eq!(verdict.reason(), Some(FailureReason::Refused));
        assert!(!verdict.is_read());
    }

    #[test]
    fn a_read_with_a_reason_is_refused() {
        assert_eq!(
            Verdict::from_parts(Outcome::Read, Some(FailureReason::NotJson)),
            Err(VerdictError::ReadWithReason(FailureReason::NotJson)),
        );
    }

    #[test]
    fn a_failure_without_a_reason_is_refused() {
        assert_eq!(
            Verdict::from_parts(Outcome::Failed, None),
            Err(VerdictError::FailedWithoutReason),
        );
    }

    #[test]
    fn no_response_has_every_fact_null() {
        assert_eq!(HttpFacts::NO_RESPONSE, HttpFacts::default());
        assert_eq!(HttpFacts::NO_RESPONSE.status, None);
        assert_eq!(HttpFacts::NO_RESPONSE.server, None);
        assert_eq!(HttpFacts::NO_RESPONSE.content_type, None);
        assert_eq!(HttpFacts::NO_RESPONSE.cache_status, None);
        assert_eq!(HttpFacts::NO_RESPONSE.age, None);
    }
}
