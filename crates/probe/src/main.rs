//! The probe Lambda function (E0.2-T04-S01), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST read the two fixed searches once each and return both outcomes** as
//!   the library's [`probe::ProbeResponse`]; the payload MUST be ignored (the library's rules).
//! - **A log line MUST NOT hold a secret**: it names the line, its outcome and reason, and its
//!   count, and nothing from a response's headers or body.

use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use probe::{ProbeResponse, read_live};
use serde::de::IgnoredAny;

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing::init_default_subscriber();
    lambda_runtime::run(service_fn(handle)).await
}

/// Handles one invocation. The payload is read as JSON and thrown away.
async fn handle(_event: LambdaEvent<IgnoredAny>) -> Result<ProbeResponse, Error> {
    let response = read_live().await;
    for report in &response.reports {
        let reason = report
            .reason()
            .map_or_else(|| "none".to_owned(), |reason| reason.to_string());
        let count = report
            .count
            .map_or_else(|| "none".to_owned(), |count| count.value.to_string());
        tracing::info!(
            "Report: line {:?}, outcome {:?}, reason {reason}, count {count}",
            report.line,
            report.outcome(),
        );
    }
    for error in &response.errors {
        tracing::error!("No report: line {:?}: {}", error.line, error.error);
    }
    Ok(response)
}
