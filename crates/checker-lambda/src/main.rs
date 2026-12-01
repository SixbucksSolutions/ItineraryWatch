//! The checker Lambda function (E0.4-T03-S01, E0.5-T03-S01), for the `provided.al2023` runtime on
//! arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST check the one configured search its payload, `{"search": n}`, names,
//!   and return its outcome** as the library's [`checker_lambda::CheckerResponse`]; any other
//!   payload, and a missing or malformed configuration, MUST refuse the invocation before any
//!   check (the library's rules, [`checker_lambda::search_index`]).
//! - **A log line MUST NOT hold a secret, a credential, a response's headers or body, a line's
//!   failure detail, or the payload**: it names the search by its index and id, its outcome, the
//!   check's result and reason, and its counts of sailings, requests, changes and, for Norwegian,
//!   responses, or an error's kind only. The detail, the error's sentence and the cache values
//!   are in the answer, not the log.

use checker::SystemClock;
use checker_lambda::{
    CheckerResponse, LineFetch, SearchOutcome, SearchResult, check_search_at, config_from,
    dynamodb_config, search_index,
};
use history::CheckResult;
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use serde_json::Value;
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

/// Handles one invocation: the configuration, then the payload, are checked before anything else.
async fn handle(event: LambdaEvent<Value>) -> Result<CheckerResponse, Error> {
    let refused = |refusal: checker_lambda::Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = config_from(variable).map_err(refused)?;
    let index = search_index(&event.payload, config.searches.len()).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let store = DynamoStore::new(client, config.table, tokio::runtime::Handle::current());
    let response = check_search_at(config.searches, index, store, LineFetch::new, SystemClock)
        .await
        .map_err(refused)?;
    for search in &response.searches {
        log(index, search);
    }
    Ok(response)
}

/// Writes the search's log line, which holds no detail, no error sentence and no cache value.
fn log(index: usize, search: &SearchOutcome) {
    let id = search.search_id.as_str();
    let result = &search.result;
    let outcome = result.name();
    let responses = search.cache.as_ref().map_or_else(String::new, |cache| {
        format!(", responses {}", cache.responses.len())
    });
    match result {
        SearchResult::Checked { check, changes } => match &check.result {
            CheckResult::Read { sailings } => tracing::info!(
                "Search {index} {id}: outcome {outcome}, result read, sailings {sailings}, \
                 requests {}, changes {}{responses}",
                check.requests,
                changes.len(),
            ),
            CheckResult::Failed(failure) => tracing::warn!(
                "Search {index} {id}: outcome {outcome}, result failed, reason {}, requests \
                 {}{responses}",
                failure.reason,
                check.requests,
            ),
        },
        SearchResult::AlreadyChecked | SearchResult::NotAfterLastSuccess { .. } => {
            tracing::info!("Search {index} {id}: outcome {outcome}, nothing fetched");
        }
        SearchResult::Error { kind, .. } => {
            tracing::error!(
                "Search {index} {id}: outcome {outcome}, kind {}{responses}",
                kind.name()
            );
        }
    }
}
