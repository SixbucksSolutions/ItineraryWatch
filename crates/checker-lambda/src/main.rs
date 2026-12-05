//! The checker Lambda function (E0.4-T03-S01, E0.5-T03-S01, E0.7-T02-S02, E0.7-T04-S01), for the
//! `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST handle one payload and return its answer.** The payload is **an SQS
//!   event**, one message naming a search by its id, whose answer is
//!   [`checker_lambda::QueuedResponse`]; **or a run by hand** from `check-run.yml`:
//!   `{"searchId": "<id>"}`, one search checked with no claim and no notifier, whose answer is
//!   [`checker_lambda::HandResponse`], or `{"list": "searches"}`, the day's searches' ids and
//!   lines, whose answer is [`checker_lambda::SearchList`]. Any other payload, and a missing or
//!   malformed configuration, MUST refuse the invocation before any check (the library's rules,
//!   [`checker_lambda::queued_search`] and [`checker_lambda::hand_request`]).
//! - **Every path needs `ITINERARYWATCH_TABLE`**; an SQS event also reads the notifier's name,
//!   optionally (`ITINERARYWATCH_NOTIFIER`). A run by hand never reads it.
//! - **An SQS invocation whose check ends in an error MUST return an error**, so that its message
//!   goes to the dead-letter queue (D104); every other outcome is an answer. **Before it returns
//!   any error, a refusal of the event or the configuration included, it MUST set its message's
//!   visibility to 0** through `ITINERARYWATCH_QUEUE_URL` (D117, [`checker_lambda::settle`]), so
//!   that its line's FIFO group is free within seconds; a release that fails is logged by its
//!   code and the invocation still fails. **The receipt handle MUST NOT be logged.**
//! - **A log line MUST NOT hold a secret, a credential, a response's headers or body, a line's
//!   failure detail, or the payload**: it names the search by its id, its outcome, the check's
//!   result and reason, and its counts of sailings, requests, changes and, for Norwegian,
//!   responses, or an error's kind only; for an SQS message also what became of the notifier's
//!   start, with a failed call's AWS error code. The detail, the error's sentence and the cache
//!   values are in the answer, not the log.

use checker::SystemClock;
use checker_lambda::{
    HandRequest, HandResponse, LambdaInvoker, LineFetch, NotifierStep, QueuedResponse, Release,
    SearchList, SearchOutcome, SearchResult, SqsReleaser, check_by_hand_at, check_queued_at,
    dynamodb_config, hand_request, is_queue_event, lambda_config, list_searches_at,
    queue_config_from, queue_url_from, queued_receipt_handle, queued_search, queued_sent_at,
    settle, sqs_config, table_config,
};
use history::CheckResult;
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use serde::Serialize;
use serde_json::Value;
use store::DynamoStore;

/// What an invocation answers: the queue's answer, or a run by hand's.
#[derive(Serialize)]
#[serde(untagged)]
enum Answer {
    /// An SQS message's answer.
    Queued(QueuedResponse),
    /// `{"searchId": "<id>"}`'s answer.
    Hand(HandResponse),
    /// `{"list": "searches"}`'s answer.
    List(SearchList),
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

/// Logs a refusal's sentence and makes it the invocation's error.
fn refused(refusal: checker_lambda::Refused) -> Error {
    tracing::error!("{refusal}");
    Error::from(refusal)
}

/// Handles one invocation: the configuration, then the payload, are checked before anything else.
async fn handle(event: LambdaEvent<Value>) -> Result<Answer, Error> {
    if is_queue_event(&event.payload) {
        return handle_queued(&event.payload).await.map(Answer::Queued);
    }
    handle_by_hand(&event.payload).await
}

/// Handles a run by hand: the day's searches listed, or one search checked with no claim and no
/// notifier (D108).
async fn handle_by_hand(payload: &Value) -> Result<Answer, Error> {
    let table = table_config(variable).map_err(refused)?;
    let request = hand_request(payload).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let runtime = tokio::runtime::Handle::current();
    match request {
        HandRequest::List => {
            let watches = DynamoStore::new(client, table, runtime);
            let list = list_searches_at(watches).await.map_err(|error| {
                tracing::error!("{error}");
                Error::from(error)
            })?;
            tracing::info!("Listed by hand: searches {}", list.searches.len());
            Ok(Answer::List(list))
        }
        HandRequest::Check(search_id) => {
            let watches = DynamoStore::new(client.clone(), table.clone(), runtime.clone());
            let store = DynamoStore::new(client, table, runtime);
            let response = check_by_hand_at(watches, store, search_id, LineFetch::new, SystemClock)
                .await
                .map_err(refused)?;
            for search in &response.searches {
                log_search(
                    &format!("Search {} by hand", search.search_id.as_str()),
                    search,
                );
            }
            Ok(Answer::Hand(response))
        }
    }
}

/// Handles one SQS message: one search, named by its id, checked from the watches. Any error,
/// a refusal included, releases the message first (D117).
async fn handle_queued(payload: &Value) -> Result<QueuedResponse, Error> {
    let receipt = queued_receipt_handle(payload);
    let releaser = releaser();
    let outcome = check_queued_message(payload)
        .await
        .map_err(|error| error.to_string());
    let settled =
        tokio::task::spawn_blocking(move || settle(outcome, releaser.as_ref(), receipt.as_deref()))
            .await
            .map_err(|error| {
                Error::from(format!("The release stopped before it returned: {error}"))
            })?;
    match settled {
        Ok(response) => Ok(response),
        Err(failure) => {
            match &failure.release {
                Release::Failed(code) => {
                    tracing::warn!("Message: {}, code {code}", failure.release.name());
                }
                release => tracing::info!("Message: {}", release.name()),
            }
            Err(Error::from(failure.sentence))
        }
    }
}

/// The releaser of the checks queue, where `ITINERARYWATCH_QUEUE_URL` and the client's variables
/// are set and well formed; else `None`, logged by the variable's sentence, never its value.
fn releaser() -> Option<SqsReleaser> {
    let url = match queue_url_from(variable) {
        Ok(url) => url?,
        Err(refusal) => {
            tracing::error!("{refusal}");
            return None;
        }
    };
    let config = sqs_config(variable)
        .map_err(|refusal| tracing::error!("{refusal}"))
        .ok()?;
    Some(SqsReleaser::new(
        aws_sdk_sqs::Client::from_conf(config),
        url,
        tokio::runtime::Handle::current(),
    ))
}

/// Checks the one search the SQS event names: the configuration and the event, then the check.
async fn check_queued_message(payload: &Value) -> Result<QueuedResponse, Error> {
    let config = queue_config_from(variable).map_err(refused)?;
    let search = queued_search(payload).map_err(refused)?;
    let sent = queued_sent_at(payload);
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
    let response = check_queued_at(
        watches,
        store,
        search,
        sent,
        LineFetch::new,
        SystemClock,
        invoker,
    )
    .await
    .map_err(refused)?;
    log_queued(&response);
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
/// `label` names the search by its id, and says when it was checked by hand.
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
