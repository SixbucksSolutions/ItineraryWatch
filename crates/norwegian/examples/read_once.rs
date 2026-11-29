//! Reads one Norwegian `/vacations` search URL, given as the only argument, with the real
//! transport, and prints its report as pretty JSON.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - It makes the reader's requests once: the search, then at most 3 sailings calls (D23). It
//!   MUST NOT be run in a loop, and a run is a live request to Norwegian that only the dev lead
//!   authorises.
//! - It prints the report and nothing else from the responses: no cookie and no header value
//!   beyond what the report holds.
//!
//! ```sh
//! cargo run --release -p norwegian --example read_once -- 'https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc'
//! ```

use std::process::ExitCode;
use std::time::SystemTime;

use norwegian::{ReqwestFetch, read};

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (Some(search_url), None) = (arguments.next(), arguments.next()) else {
        eprintln!("Usage: read_once <search URL>");
        return ExitCode::from(2);
    };
    let fetch = match ReqwestFetch::new() {
        Ok(fetch) => fetch,
        Err(error) => {
            eprintln!("{}", error.0);
            return ExitCode::FAILURE;
        }
    };
    let report = match read(&search_url, &fetch, SystemTime::now()) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    match serde_json::to_string_pretty(&report) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("The report could not be written as JSON: {error}");
            ExitCode::FAILURE
        }
    }
}
