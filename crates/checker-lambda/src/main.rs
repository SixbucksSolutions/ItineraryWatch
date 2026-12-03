//! The checker Lambda function (E0.4-T03-S01, E0.5-T03-S01), for the `provided.al2023` runtime on
//! arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST check the one search its payload names, and return its outcome.** The
//!   payload is **either the schedules' `{"search": n}`**, naming a configured search by its index,
//!   whose answer is the library's [`checker_lambda::CheckerResponse`] and which MUST work exactly
//!   as before E0.7 until E0.7-T04-S01 replaces the schedules (D110), **or an SQS event**, one
//!   message naming a search by its id, whose answer is [`checker_lambda::QueuedResponse`]. Any
//!   other payload, and a missing or malformed configuration, MUST refuse the invocation before
//!   any check (the library's rules, [`checker_lambda::search_index`] and
//!   [`checker_lambda::queued_search`]).
//! - **Only `{"search": n}` needs `ITINERARYWATCH_SEARCHES`**; an SQS event needs the table's name
//!   and, optionally, the notifier's (`ITINERARYWATCH_NOTIFIER`).
//! - **An SQS invocation whose check ends in an error MUST return an error**, so that its message
//!   goes to the dead-letter queue (D104); every other outcome is an answer.
//! - **A log line MUST NOT hold a secret, a credential, a response's headers or body, a line's
//!   failure detail, or the payload**: it names the search by its index (for `{"search": n}`) and
//!   id, its outcome, the check's result and reason, and its counts of sailings, requests,
//!   changes and, for Norwegian, responses, or an error's kind only; for an SQS message also what
//!   became of the notifier's start, with a failed call's AWS error code. The detail, the error's
//!   sentence and the cache values are in the answer, not the log.

use checker::SystemClock;
use checker_lambda::{
    CheckerResponse, LambdaInvoker, LineFetch, NotifierStep, QueuedResponse, SearchOutcome,
    SearchResult, check_queued_at, check_search_at, config_from, dynamodb_config, is_queue_event,
    lambda_config, queue_config_from, queued_search, search_index,
};
use history::CheckResult;
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use serde::Serialize;
use serde_json::Value;
use store::DynamoStore;

/// What an invocation answers: the schedules' answer, or the queue's.
#[derive(Serialize)]
#[serde(untagged)]
enum Answer {
    /// `{"search": n}`'s answer, as before E0.7.
    Search(CheckerResponse),
    /// An SQS message's answer.
    Queued(QueuedResponse),
}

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
async fn handle(event: LambdaEvent<Value>) -> Result<Answer, Error> {
    if is_queue_event(&event.payload) {
        return handle_queued(&event.payload).await.map(Answer::Queued);
    }
    handle_search(&event.payload).await.map(Answer::Search)
}

/// Handles `{"search": n}`, exactly as before E0.7 (D110).
async fn handle_search(payload: &Value) -> Result<CheckerResponse, Error> {
    let refused = |refusal: checker_lambda::Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = config_from(variable).map_err(refused)?;
    let index = search_index(payload, config.searches.len()).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let store = DynamoStore::new(client, config.table, tokio::runtime::Handle::current());
    let response = check_search_at(config.searches, index, store, LineFetch::new, SystemClock)
        .await
        .map_err(refused)?;
    for search in &response.searches {
        log_search(
            &format!("Search {index} {}", search.search_id.as_str()),
            search,
        );
    }
    Ok(response)
}

/// Handles one SQS message: one search, named by its id, checked from the watches.
async fn handle_queued(payload: &Value) -> Result<QueuedResponse, Error> {
    let refused = |refusal: checker_lambda::Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = queue_config_from(variable).map_err(refused)?;
    let search = queued_search(payload).map_err(refused)?;
    let dynamodb = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let runtime = tokio::runtime::Handle::current();
    let invoker = match config.notifier {
        None => None,
        Some(function) => {
            let lambda =
                aws_sdk_lambda::Client::from_conf(lambda_config(variable).map_err(refused)?);
            Some(LambdaInvoker::new(lambda, function, runtime.clone()))
        }
    };
    let watches = DynamoStore::new(dynamodb.clone(), config.table.clone(), runtime.clone());
    let store = DynamoStore::new(dynamodb, config.table, runtime);
    let response = check_queued_at(watches, store, search, LineFetch::new, SystemClock, invoker)
        .await
        .map_err(refused)?;
    log_queued(&response);
    if response.failed() {
        return Err(Error::from(format!(
            "The check of search {} ended in an error, so its message is not handled",
            response.search_id
        )));
    }
    Ok(response)
}

/// Writes an SQS message's log lines, which hold no detail, error sentence or message body.
fn log_queued(response: &QueuedResponse) {
    let id = response.search_id.as_str();
    if let Some(search) = &response.search {
        log_search(&format!("Search {id}"), search);
    } else if let Some(error) = &response.error {
        tracing::error!(
            "Search {id}: outcome {}, kind {}",
            response.outcome.name(),
            error.kind.name()
        );
    } else {
        tracing::info!(
            "Search {id}: outcome {}, nothing read",
            response.outcome.name()
        );
    }
    let notifier = response.notifier.name();
    let code = response.notifier_error.as_deref().unwrap_or("none");
    match response.notifier {
        NotifierStep::InvokeFailed | NotifierStep::ReadFailed => {
            tracing::warn!("Search {id}: notifier {notifier}, code {code}");
        }
        _ => tracing::info!("Search {id}: notifier {notifier}"),
    }
}

/// Writes the search's log line, which holds no detail, no error sentence and no cache value.
/// `label` names the search: by its index and id, or by its id alone.
fn log_search(label: &str, search: &SearchOutcome) {
    let result = &search.result;
    let outcome = result.name();
    let responses = search.cache.as_ref().map_or_else(String::new, |cache| {
        format!(", responses {}", cache.responses.len())
    });
    match result {
        SearchResult::Checked { check, changes } => match &check.result {
            CheckResult::Read { sailings } => tracing::info!(
                "{label}: outcome {outcome}, result read, sailings {sailings}, \
                 requests {}, changes {}{responses}",
                check.requests,
                changes.len(),
            ),
            CheckResult::Failed(failure) => tracing::warn!(
                "{label}: outcome {outcome}, result failed, reason {}, requests \
                 {}{responses}",
                failure.reason,
                check.requests,
            ),
        },
        SearchResult::AlreadyChecked | SearchResult::NotAfterLastSuccess { .. } => {
            tracing::info!("{label}: outcome {outcome}, nothing fetched");
        }
        SearchResult::Error { kind, .. } => {
            tracing::error!(
                "{label}: outcome {outcome}, kind {}{responses}",
                kind.name()
            );
        }
    }
}
