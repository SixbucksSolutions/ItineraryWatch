//! Reads one Norwegian `/vacations` search URL, given as the only argument, through the adapter
//! with real requests, and prints its sailings, with their days, as pretty JSON.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A read makes at most 49 requests, one after another** (D89): the search, a sailings call for
//!   each itinerary and an events call for each of its sailings in the search's months. It **MUST
//!   NOT be run in a loop**: a request to a cruise line MUST stay as gentle as the epic's rules
//!   say, and only the dev lead authorises a live read.
//! - It prints the sailings on stdout and nothing else there. On stderr it prints one line for each
//!   response, `<n> <cdn-cache or none> <upstream or none> <url>`, then the number of requests made,
//!   the number of sailings dropped for departing outside the search's months, and the seconds the
//!   read took. A failed read prints its reason and detail on stderr, with a non-zero exit. It
//!   prints no cookie and no other header value.
//!
//! ```sh
//! cargo run --release -p norwegian --example read_once -- 'https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc'
//! ```

use std::cell::Cell;
use std::process::ExitCode;

use norwegian::{Clock, MonotonicClock, NorwegianAdapter, ReqwestFetch};
use sailing::{Fetch, FetchError, HttpRequest, HttpResponse, ReadError};

/// The real transport, counting the requests made through it.
struct Counted {
    /// The real transport.
    fetch: ReqwestFetch,
    /// How many requests were made.
    made: Cell<usize>,
}

impl Fetch for Counted {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.made.set(self.made.get() + 1);
        Fetch::fetch(&self.fetch, request)
    }
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (Some(search_url), None) = (arguments.next(), arguments.next()) else {
        eprintln!("Usage: read_once <Norwegian search URL>");
        return ExitCode::from(2);
    };
    let fetch = match ReqwestFetch::new() {
        Ok(fetch) => Counted {
            fetch,
            made: Cell::new(0),
        },
        Err(error) => {
            eprintln!("{}", error.0);
            return ExitCode::FAILURE;
        }
    };
    let clock = MonotonicClock::new();
    let read = NorwegianAdapter.read_with_cache(&search_url, &fetch, &clock);
    let elapsed = clock.now();
    for (index, response) in read.responses.iter().enumerate() {
        eprintln!(
            "{} {} {} {}",
            index + 1,
            response.cdn_cache.as_deref().unwrap_or("none"),
            response.upstream_service_time.as_deref().unwrap_or("none"),
            response.url
        );
    }
    eprintln!("Requests made: {}", fetch.made.get());
    eprintln!(
        "Sailings dropped outside the search's months: {}",
        read.dropped_outside_months
    );
    eprintln!("Seconds elapsed: {:.1}", elapsed.as_secs_f64());
    let sailings = match read.result {
        Ok(sailings) => sailings,
        Err(ReadError::NotASearch(sentence)) => {
            eprintln!("{sentence}");
            return ExitCode::from(2);
        }
        Err(ReadError::Failed(failure)) => {
            eprintln!("The read failed ({}): {}", failure.reason, failure.detail);
            return ExitCode::FAILURE;
        }
    };
    match serde_json::to_string_pretty(&sailings) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("The sailings could not be written as JSON: {error}");
            ExitCode::FAILURE
        }
    }
}
