//! Reads one Celebrity search URL, given as the only argument, with one real request, and prints
//! its report as pretty JSON.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - It makes exactly one request to Celebrity, and MUST NOT be run in a loop: a request to a
//!   cruise line MUST stay as gentle as the epic's rules say, and only the dev lead authorises one.
//! - It prints the report and nothing else: no cookie and no header value beyond what the report
//!   holds.
//!
//! ```sh
//! cargo run --example read_once -p celebrity -- '<search URL>'
//! ```

use std::process::ExitCode;
use std::time::SystemTime;

use celebrity::{ReqwestFetch, read};

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (Some(search_url), None) = (arguments.next(), arguments.next()) else {
        eprintln!("Usage: read_once <Celebrity search URL>");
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
