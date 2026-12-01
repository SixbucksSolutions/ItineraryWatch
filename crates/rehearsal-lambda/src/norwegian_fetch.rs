//! The rehearsal's Norwegian [`Fetch`] (E0.6-T01-S04): the three requests the Norwegian adapter
//! makes for the rehearsal's search, answered from the step's derived responses, and no other.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **It MUST hold no HTTP client**: every response is compiled into the binary, from
//!   `fixtures/norwegian/rehearsal/`, with the status and headers of the recorded response it was
//!   derived from, `fixtures/norwegian/recorded-2026-11-30-*.meta.json`.
//! - **It MUST answer exactly the requests the adapter makes for the rehearsal's search, in the
//!   adapter's order, once each**: a `GET` of the search's request URL, then of Joy's sailings URL,
//!   then of Joy's events URL, each with no body and the market cookie, `ak_country=USA` (D33). A
//!   request that is any other, or is made out of its turn or a fourth time, MUST be refused, with
//!   a sentence saying what differs, and a refusal MUST NOT use up a turn. The adapter reads a
//!   refusal as a failed read (`unreachable`), so it is recorded as a failed check (D9).

use std::cell::Cell;

use sailing::{Fetch, FetchError, HttpRequest, HttpResponse};
use serde_json::Value;

use crate::Step;

/// The search request the adapter makes for [`crate::REHEARSAL_NORWEGIAN_URL`].
pub(crate) const SEARCH_REQUEST_URL: &str = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&filterConfig=search-filters-configuration&limit=24&offset=0";

/// Joy's sailings request, which carries the search's `dates`.
pub(crate) const SAILINGS_REQUEST_URL: &str =
    "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028";

/// Joy's events request, which has no query.
pub(crate) const EVENTS_REQUEST_URL: &str =
    "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624";

/// The value of the `Cookie` header every request carries (D33).
const MARKET_COOKIE: &str = "ak_country=USA";

/// The status and headers of the recorded search response.
const SEARCH_META: &str =
    include_str!("../../../fixtures/norwegian/recorded-2026-11-30-search.meta.json");

/// The status and headers of the recorded sailings response.
const SAILINGS_META: &str = include_str!(
    "../../../fixtures/norwegian/recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.meta.json"
);

/// The status and headers of the recorded events response.
const EVENTS_META: &str = include_str!(
    "../../../fixtures/norwegian/recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.meta.json"
);

/// The derived search, the same for every step.
const SEARCH: &[u8] =
    include_bytes!("../../../fixtures/norwegian/rehearsal/steps-1-to-4-search.json");

/// The derived sailings, the same for every step.
const SAILINGS: &[u8] = include_bytes!(
    "../../../fixtures/norwegian/rehearsal/steps-1-to-4-sailings-JOY9MIANASCBRORJWILFMHMIA.json"
);

/// The derived events of steps 1 and 2: as recorded.
const EVENTS_AS_RECORDED: &[u8] = include_bytes!(
    "../../../fixtures/norwegian/rehearsal/steps-1-and-2-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json"
);

/// The derived events of steps 3 and 4: one port's time changed.
const EVENTS_CHANGED: &[u8] = include_bytes!(
    "../../../fixtures/norwegian/rehearsal/steps-3-and-4-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json"
);

/// One request the fetch answers, and what answers it.
#[derive(Clone, Copy)]
pub(crate) struct Recording {
    /// The request's URL, exactly.
    pub(crate) url: &'static str,
    /// The status and headers, as a recorded `.meta.json` file holds them.
    meta: &'static str,
    /// The derived body.
    pub(crate) body: &'static [u8],
}

/// The step's three recordings, in the order the adapter makes the requests.
pub(crate) fn recordings(step: Step) -> [Recording; 3] {
    let events = if step.number() < 3 {
        EVENTS_AS_RECORDED
    } else {
        EVENTS_CHANGED
    };
    [
        Recording {
            url: SEARCH_REQUEST_URL,
            meta: SEARCH_META,
            body: SEARCH,
        },
        Recording {
            url: SAILINGS_REQUEST_URL,
            meta: SAILINGS_META,
            body: SAILINGS,
        },
        Recording {
            url: EVENTS_REQUEST_URL,
            meta: EVENTS_META,
            body: events,
        },
    ]
}

/// A [`Fetch`] that never reaches the network: it answers the Norwegian adapter's three requests
/// for the rehearsal's search, in order and once each, with a step's derived responses, and
/// refuses every other.
pub struct RecordedNorwegianFetch {
    step: Step,
    answered: Cell<usize>,
}

impl RecordedNorwegianFetch {
    /// The fetch for `step`, which has answered nothing yet.
    #[must_use]
    pub const fn new(step: Step) -> Self {
        Self {
            step,
            answered: Cell::new(0),
        }
    }
}

impl Fetch for RecordedNorwegianFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let turn = self.answered.get();
        let recordings = recordings(self.step);
        let Some(recording) = recordings.get(turn) else {
            return Err(FetchError(format!(
                "The rehearsal has a recording of {} Norwegian requests a step, and was asked for \
                 another; nothing was sent",
                recordings.len()
            )));
        };
        expected(&request, recording.url).map_err(|why| {
            FetchError(format!(
                "The rehearsal has no recording of this request, and sent nothing: {why}"
            ))
        })?;
        let response = response(recording)?;
        self.answered.set(turn + 1);
        Ok(response)
    }
}

/// Whether `request` is the one the recording at `url` answers: a `GET` of `url` with no body and
/// the market cookie. Its error says what differs.
fn expected(request: &HttpRequest, url: &str) -> Result<(), String> {
    if request.method() != http::Method::GET {
        return Err(format!("its method is {}, not GET", request.method()));
    }
    if request.uri() != url {
        return Err(format!("it is for {}, not {url}", request.uri()));
    }
    if !request.body().is_empty() {
        return Err("it has a body".to_owned());
    }
    if request
        .headers()
        .get(http::header::COOKIE)
        .map(http::HeaderValue::as_bytes)
        != Some(MARKET_COOKIE.as_bytes())
    {
        return Err(format!("its cookie is not {MARKET_COOKIE}"));
    }
    Ok(())
}

/// The response for `recording`: its recorded status and headers, and its derived body.
fn response(recording: &Recording) -> Result<HttpResponse, FetchError> {
    let broken = || FetchError("The recorded response could not be built".to_owned());
    let meta: Value = serde_json::from_str(recording.meta).map_err(|_| broken())?;
    let status = meta["status"]
        .as_u64()
        .and_then(|status| u16::try_from(status).ok())
        .ok_or_else(broken)?;
    let mut builder = http::Response::builder().status(status);
    for (name, value) in meta["headers"].as_object().ok_or_else(broken)? {
        builder = builder.header(name, value.as_str().ok_or_else(broken)?);
    }
    builder.body(recording.body.to_vec()).map_err(|_| broken())
}
