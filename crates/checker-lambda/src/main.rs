//! The checker Lambda function (E0.4-T03-S01), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST check every configured search once, one after another, and return
//!   each outcome** as the library's [`checker_lambda::CheckerResponse`]; the payload MUST be
//!   ignored, and a missing or malformed configuration MUST refuse the invocation before any check
//!   (the library's rules).
//! - **A log line MUST NOT hold a secret, a credential, a response's headers or body, or
//!   Celebrity's failure detail**: it names the search by its id, its outcome, the check's result
//!   and reason, and its counts of sailings, requests and changes, or an error's kind only. The
//!   detail and the error's sentence are in the answer, not the log.

use checker::SystemClock;
use checker_lambda::{CheckerResponse, SearchResult, check_searches, config_from, dynamodb_config};
use history::CheckResult;
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use serde::de::IgnoredAny;
use store::DynamoStore;

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing::init_default_subscriber();
    lambda_runtime::run(service_fn(handle)).await
}

/// One environment variable's value, if it is set and is Unicode.
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Handles one invocation. The payload is read as JSON and thrown away.
async fn handle(_event: LambdaEvent<IgnoredAny>) -> Result<CheckerResponse, Error> {
    let refused = |refusal: checker_lambda::Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = config_from(variable).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let store = DynamoStore::new(client, config.table, tokio::runtime::Handle::current());
    let response = check_searches(
        config.searches,
        store,
        celebrity::ReqwestFetch::new,
        SystemClock,
    )
    .await
    .map_err(refused)?;
    for search in &response.searches {
        log(search.search_id.as_str(), &search.result);
    }
    Ok(response)
}

/// Writes one search's log line, which holds no detail and no error sentence.
fn log(id: &str, result: &SearchResult) {
    let outcome = result.name();
    match result {
        SearchResult::Checked { check, changes } => match &check.result {
            CheckResult::Read { sailings } => tracing::info!(
                "Search {id}: outcome {outcome}, result read, sailings {sailings}, requests {}, \
                 changes {}",
                check.requests,
                changes.len(),
            ),
            CheckResult::Failed(failure) => tracing::warn!(
                "Search {id}: outcome {outcome}, result failed, reason {}, requests {}",
                failure.reason,
                check.requests,
            ),
        },
        SearchResult::AlreadyChecked | SearchResult::NotAfterLastSuccess { .. } => {
            tracing::info!("Search {id}: outcome {outcome}, nothing fetched");
        }
        SearchResult::Error { kind, .. } => {
            tracing::error!("Search {id}: outcome {outcome}, kind {}", kind.name());
        }
    }
}
