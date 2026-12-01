//! The probe Lambda function (E0.2-T04-S01), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST read the two fixed searches once each and return both outcomes** as
//!   the library's [`probe::ProbeResponse`]; the payload MUST be ignored (the library's rules).
//! - **A log line MUST NOT hold a secret**: it names the line, its outcome and reason, its number
//!   of sailings and its number of requests. It MUST hold nothing from a response's headers or
//!   body, so a failure's detail is not logged.

use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use probe::{LineRead, ProbeResponse, read_live};
use serde::de::IgnoredAny;

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing::init_default_subscriber();
    lambda_runtime::run(service_fn(handle)).await
}

/// Handles one invocation. The payload is read as JSON and thrown away.
async fn handle(_event: LambdaEvent<IgnoredAny>) -> Result<ProbeResponse, Error> {
    let response = read_live().await;
    if let Some(read) = &response.celebrity {
        log_read("Celebrity", read);
    }
    if let Some(read) = &response.norwegian {
        log_read("Norwegian", read);
    }
    for error in &response.errors {
        tracing::error!("No outcome: line {:?}: {}", error.line, error.error);
    }
    Ok(response)
}

/// Logs one line's outcome: what it was, why if it failed, how many sailings and requests.
fn log_read<E>(line: &str, read: &LineRead<E>) {
    let reason = read
        .outcome
        .reason()
        .map_or_else(|| "none".to_owned(), |reason| reason.to_string());
    let sailings = read
        .outcome
        .sailings()
        .map_or_else(|| "none".to_owned(), |sailings| sailings.len().to_string());
    tracing::info!(
        "{line}: outcome {}, reason {reason}, sailings {sailings}, requests {}",
        read.outcome.name(),
        read.requests,
    );
}
