//! The probe Lambda's logic (E0.2-T04-S01): one fixed Celebrity search and one fixed Norwegian
//! search, each read once by its line's reader, and both reports returned together.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An invocation MUST read each search once**, within its reader's own limits: one request for
//!   Celebrity, and one search request and at most 3 sailings requests for Norwegian (D23), with no
//!   loop, no retry and no redirect followed. Nothing here calls a cruise line a second time.
//! - **The searches MUST be the fixed US-market ones below** ([`CELEBRITY_SEARCH_URL`] and
//!   [`NORWEGIAN_SEARCH_URL`]). The invocation's payload MUST be ignored, so that no caller can make
//!   the probe read another URL. The market is checked on every read by the readers (D33).
//! - **The readers are blocking** (D50), so each MUST run inside `tokio::task::spawn_blocking`,
//!   which is also where its HTTP client MUST be built and dropped. The two lines run at once.
//! - **A line that cannot be read at all MUST be an entry in `errors`, never a panic of the
//!   function**: a search URL its reader refuses, an HTTP client that cannot be built, or a read
//!   that panics. The other line's report still comes back.
//!
//! The response, as JSON:
//!
//! ```json
//! {
//!   "reports": [ { "line": "celebrity", "outcome": "read", "...": "..." } ],
//!   "errors": [ { "line": "norwegian", "searchUrl": "https://www.ncl.com/vacations?...", "error": "..." } ]
//! }
//! ```
//!
//! Each line is in exactly one of the two arrays, Celebrity before Norwegian. `reports` holds
//! [`report::ProbeReport`]s in the `report` crate's wire format, failed reads included: a failed
//! read is a report with its reason (D9), not an error. `errors` holds a [`LineError`] for each line
//! that has no report.

use std::time::SystemTime;

use report::{CruiseLine, ProbeReport};
use serde::Serialize;

/// The Celebrity search the probe reads: Terry's example search (D24), US market in US dollars,
/// Caribbean cruises of 9 to 11 or 12 and more nights sailing in January 2028. It is the search
/// E0.2-T03-S01 read live (D50). Its dates MUST be moved to a later month before January 2028.
pub const CELEBRITY_SEARCH_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The Norwegian search the probe reads: the same trip as [`CELEBRITY_SEARCH_URL`], Caribbean
/// cruises of 9 to 14 or 15 and more days in January 2028, from
/// `docs/research/norwegian-search.md`. It is the search E0.2-T03-S02 read live (D50), in the US
/// market that the reader states and checks (D33). Its dates MUST be moved to a later month before
/// January 2028.
pub const NORWEGIAN_SEARCH_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// What one invocation of the probe returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResponse {
    /// The report of each line that was read, or whose read failed, Celebrity first.
    pub reports: Vec<ProbeReport>,
    /// Each line that has no report, and why.
    pub errors: Vec<LineError>,
}

/// A line the probe could not read at all, so that it has no report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineError {
    /// The line.
    pub line: CruiseLine,
    /// The search URL it was to read.
    pub search_url: String,
    /// One sentence on why, which starts with a capital and holds no secret.
    pub error: String,
}

impl LineError {
    /// An error for `line`'s read of `search_url`.
    fn new(line: CruiseLine, search_url: &str, error: impl Into<String>) -> Self {
        Self {
            line,
            search_url: search_url.to_owned(),
            error: error.into(),
        }
    }
}

/// One line's outcome: its report, or why it has none.
pub type LineResult = Result<ProbeReport, LineError>;

/// Reads `search_url` with Celebrity's reader through `fetch`, the HTTP client or why it could not
/// be built.
///
/// # Errors
///
/// A [`LineError`] when the client could not be built or the reader refuses the search URL; then
/// nothing is fetched.
pub fn read_celebrity<F: celebrity::Fetch>(
    search_url: &str,
    fetch: Result<F, celebrity::FetchError>,
    fetched_at: SystemTime,
) -> LineResult {
    let line = CruiseLine::Celebrity;
    let fetch = fetch.map_err(|error| LineError::new(line, search_url, error.0))?;
    celebrity::read(search_url, &fetch, fetched_at)
        .map_err(|error| LineError::new(line, search_url, error.to_string()))
}

/// Reads `search_url` with Norwegian's reader through `fetch`, the HTTP client or why it could not
/// be built.
///
/// # Errors
///
/// A [`LineError`] when the client could not be built or the reader refuses the search URL; then
/// nothing is fetched.
pub fn read_norwegian<F: norwegian::Fetch>(
    search_url: &str,
    fetch: Result<F, norwegian::FetchError>,
    fetched_at: SystemTime,
) -> LineResult {
    let line = CruiseLine::Norwegian;
    let fetch = fetch.map_err(|error| LineError::new(line, search_url, error.0))?;
    norwegian::read(search_url, &fetch, fetched_at)
        .map_err(|error| LineError::new(line, search_url, error.to_string()))
}

/// Runs the two reads at once, each on the blocking pool, and gathers their outcomes, Celebrity
/// first. A read that panics becomes a [`LineError`] for its line's fixed search URL.
pub async fn read_both<C, N>(celebrity: C, norwegian: N) -> ProbeResponse
where
    C: FnOnce() -> LineResult + Send + 'static,
    N: FnOnce() -> LineResult + Send + 'static,
{
    let (celebrity, norwegian) = tokio::join!(
        tokio::task::spawn_blocking(celebrity),
        tokio::task::spawn_blocking(norwegian),
    );
    let mut response = ProbeResponse {
        reports: Vec::new(),
        errors: Vec::new(),
    };
    for (line, name, search_url, joined) in [
        (
            CruiseLine::Celebrity,
            "Celebrity",
            CELEBRITY_SEARCH_URL,
            celebrity,
        ),
        (
            CruiseLine::Norwegian,
            "Norwegian",
            NORWEGIAN_SEARCH_URL,
            norwegian,
        ),
    ] {
        match joined {
            Ok(Ok(report)) => response.reports.push(report),
            Ok(Err(error)) => response.errors.push(error),
            Err(error) => response.errors.push(LineError::new(
                line,
                search_url,
                format!("The {name} read stopped before it returned a report: {error}"),
            )),
        }
    }
    response
}

/// Reads both fixed searches once, live, each with its reader's real transport.
pub async fn read_live() -> ProbeResponse {
    read_both(
        || {
            read_celebrity(
                CELEBRITY_SEARCH_URL,
                celebrity::ReqwestFetch::new(),
                SystemTime::now(),
            )
        },
        || {
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                norwegian::ReqwestFetch::new(),
                SystemTime::now(),
            )
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, SystemTime};

    use report::{CruiseLine, FailureReason, Verdict};
    use serde_json::Value;

    use super::{
        CELEBRITY_SEARCH_URL, LineError, NORWEGIAN_SEARCH_URL, read_both, read_celebrity,
        read_norwegian,
    };

    /// 2026-11-29T15:54:07Z.
    fn fetched_at() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_967_647)
    }

    /// A transport for both readers on which every request fails before any response, counting
    /// the requests made.
    #[derive(Clone, Default)]
    struct Unreachable {
        calls: Arc<AtomicUsize>,
    }

    impl Unreachable {
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl celebrity::Fetch for Unreachable {
        fn fetch(
            &self,
            _request: celebrity::HttpRequest,
        ) -> Result<celebrity::HttpResponse, celebrity::FetchError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(celebrity::FetchError(
                "The fake network is down.".to_owned(),
            ))
        }
    }

    impl norwegian::Fetch for Unreachable {
        fn fetch(
            &self,
            _request: norwegian::HttpRequest,
        ) -> Result<norwegian::HttpResponse, norwegian::FetchError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(norwegian::FetchError(
                "The fake network is down.".to_owned(),
            ))
        }
    }

    #[test]
    fn the_celebrity_search_is_a_us_market_search_its_reader_accepts() {
        let request = celebrity::search_request(CELEBRITY_SEARCH_URL)
            .expect("The fixed Celebrity search is one the reader can read");
        assert_eq!(
            request.uri().to_string(),
            "https://www.celebritycruises.com/cruises/graph"
        );
        assert!(CELEBRITY_SEARCH_URL.contains("&country=USA&currency=USD"));
        let body: Value = serde_json::from_slice(request.body()).expect("The body is JSON");
        assert_eq!(
            body.pointer("/variables/currency"),
            Some(&Value::from("USD"))
        );
    }

    #[test]
    fn the_norwegian_search_is_a_us_market_search_its_reader_accepts() {
        let request = norwegian::search_request(NORWEGIAN_SEARCH_URL)
            .expect("The fixed Norwegian search is one the reader can read");
        assert!(
            request
                .uri()
                .to_string()
                .starts_with("https://www.ncl.com/api/v2/vacations/search?")
        );
        let cookie = request
            .headers()
            .get("cookie")
            .and_then(|value| value.to_str().ok());
        assert_eq!(cookie, Some("ak_country=USA"));
    }

    #[tokio::test]
    async fn both_lines_are_read_once_and_reported_in_order() {
        let celebrity = Unreachable::default();
        let norwegian = Unreachable::default();
        let (celebrity_fetch, norwegian_fetch) = (celebrity.clone(), norwegian.clone());
        let response = read_both(
            move || read_celebrity(CELEBRITY_SEARCH_URL, Ok(celebrity_fetch), fetched_at()),
            move || read_norwegian(NORWEGIAN_SEARCH_URL, Ok(norwegian_fetch), fetched_at()),
        )
        .await;

        assert_eq!(response.errors, []);
        let lines: Vec<CruiseLine> = response.reports.iter().map(|r| r.line).collect();
        assert_eq!(lines, [CruiseLine::Celebrity, CruiseLine::Norwegian]);
        for report in &response.reports {
            assert_eq!(report.verdict, Verdict::Failed(FailureReason::Unreachable));
            assert_eq!(report.subrequests, []);
        }
        assert_eq!(response.reports[0].search_url, CELEBRITY_SEARCH_URL);
        assert_eq!(response.reports[1].search_url, NORWEGIAN_SEARCH_URL);
        // The search is made once, and an unreachable Norwegian search makes no sailings call.
        assert_eq!(celebrity.calls(), 1);
        assert_eq!(norwegian.calls(), 1);
    }

    #[tokio::test]
    async fn the_response_is_written_as_reports_and_errors() {
        let response = read_both(
            || {
                read_celebrity(
                    CELEBRITY_SEARCH_URL,
                    Ok(Unreachable::default()),
                    fetched_at(),
                )
            },
            || {
                read_norwegian::<Unreachable>(
                    NORWEGIAN_SEARCH_URL,
                    Err(norwegian::FetchError(
                        "The client could not be built: no TLS.".to_owned(),
                    )),
                    fetched_at(),
                )
            },
        )
        .await;
        let json = serde_json::to_value(&response).expect("The response is JSON");
        let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
        assert_eq!(keys, ["errors", "reports"]);
        assert_eq!(
            json.pointer("/reports/0/line"),
            Some(&Value::from("celebrity"))
        );
        assert_eq!(
            json.pointer("/reports/0/outcome"),
            Some(&Value::from("failed"))
        );
        assert_eq!(
            json.pointer("/reports/0/reason"),
            Some(&Value::from("unreachable"))
        );
        assert_eq!(
            json.pointer("/reports/0/fetchedAt"),
            Some(&Value::from("2026-11-29T15:54:07Z"))
        );
        assert_eq!(
            json.pointer("/errors/0"),
            Some(&serde_json::json!({
                "line": "norwegian",
                "searchUrl": NORWEGIAN_SEARCH_URL,
                "error": "The client could not be built: no TLS.",
            }))
        );
    }

    #[test]
    fn a_search_url_the_reader_refuses_is_an_error_and_fetches_nothing() {
        let fetch = Unreachable::default();
        let celebrity = read_celebrity(
            "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
            Ok(fetch.clone()),
            fetched_at(),
        );
        let norwegian = read_norwegian(
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=10-14",
            Ok(fetch.clone()),
            fetched_at(),
        );
        for (result, line) in [
            (celebrity, CruiseLine::Celebrity),
            (norwegian, CruiseLine::Norwegian),
        ] {
            let error: LineError = result.expect_err("The reader refuses the URL");
            assert_eq!(error.line, line);
            assert!(
                error.error.starts_with(char::is_uppercase),
                "{}",
                error.error
            );
        }
        assert_eq!(fetch.calls(), 0);
    }

    #[tokio::test]
    async fn a_read_that_panics_is_an_error_and_the_other_line_still_reports() {
        let response = read_both(
            || panic!("A fake read that panics"),
            || {
                read_norwegian(
                    NORWEGIAN_SEARCH_URL,
                    Ok(Unreachable::default()),
                    fetched_at(),
                )
            },
        )
        .await;
        assert_eq!(response.reports.len(), 1);
        assert_eq!(response.reports[0].line, CruiseLine::Norwegian);
        assert_eq!(response.errors.len(), 1);
        let error = &response.errors[0];
        assert_eq!(error.line, CruiseLine::Celebrity);
        assert_eq!(error.search_url, CELEBRITY_SEARCH_URL);
        assert!(
            error
                .error
                .starts_with("The Celebrity read stopped before it returned a report: "),
            "{}",
            error.error
        );
    }
}
