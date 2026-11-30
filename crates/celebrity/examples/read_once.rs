//! Reads one Celebrity search URL, given as the only argument, through the adapter with real
//! requests, and prints its sailings, with their days, as pretty JSON.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A read makes one request per page of the search, at most 5, one after another**, and
//!   **MUST NOT be run in a loop**: a request to a cruise line MUST stay as gentle as the epic's
//!   rules say, and only the dev lead authorises a live read.
//! - It prints the sailings and nothing else, or a failed read's reason and detail on stderr with
//!   a non-zero exit: no cookie and no header value.
//!
//! ```sh
//! cargo run --example read_once -p celebrity -- '<search URL>'
//! ```

use std::process::ExitCode;

use celebrity::{CelebrityAdapter, ReqwestFetch};
use sailing::{Adapter, ReadError};

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (Some(search_url), None) = (arguments.next(), arguments.next()) else {
        eprintln!("Usage: read_once <Celebrity search URL>");
        return ExitCode::from(2);
    };
    let fetch = match ReqwestFetch::new() {
        Ok(fetch) => fetch,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let sailings = match CelebrityAdapter.read(&search_url, &fetch) {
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
