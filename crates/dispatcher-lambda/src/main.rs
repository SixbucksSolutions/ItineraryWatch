//! The dispatcher Lambda function (E0.7-T02-S02, E0.7-T04-S01), for the `provided.al2023` runtime
//! on arm64. Its daily schedule invokes it at `checkerScheduleTime` (`infra/README.md`).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST queue the day's searches and return**
//!   [`dispatcher_lambda::DispatchResponse`]. **The configuration, the payload (exactly `{}`) and
//!   Lambda's region and credentials are checked before anything is read**, and any of them missing
//!   or malformed refuses the invocation ([`dispatcher_lambda::Refused`]).
//! - **The settings MUST be read before the watches, and an invocation that cannot read them MUST
//!   queue nothing and return an error** (E0.9-T02-S03, D152), which and whose log line say only
//!   that the settings could not be read. **A paused line's searches are not queued**
//!   ([`dispatcher_lambda::DispatchResponse::paused`]) and are no failure. The function reads them
//!   with the data table's `Query` its role already holds, so no policy changes.
//! - **The dispatch MUST run inside `tokio::task::spawn_blocking`** (D50): `store::DynamoStore` and
//!   [`dispatcher_lambda::SqsQueue`] run the SDKs' futures on the runtime's handle, and MUST be
//!   called from outside its async context. Every call is bounded by the checker's constants.
//! - **An invocation that queued fewer messages than the day's searches MUST return an error**
//!   (D112), and so MUST one that found an unreadable watch item or a refused search URL (D117),
//!   after every search it could queue is sent and its counts and each failed search are logged
//!   ([`dispatcher_lambda::DispatchResponse::failure`]), so that it shows as a failed invocation in
//!   Lambda's metrics and log. Its error names counts only.
//! - **A log line MUST NOT hold a URL, a queue's address, a body or an error's message**: one line
//!   gives the counts, and each failed search is a warning with its id and its error's code.

use checker::{Clock, SystemClock};
use checker_lambda::{dynamodb_config, utc_day};
use dispatcher_lambda::{
    DispatchResponse, Refused, SqsQueue, check_payload, config_from, dispatch, sqs_config,
};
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

/// Handles one invocation: the configuration and the payload are checked before anything else.
async fn handle(event: LambdaEvent<Value>) -> Result<DispatchResponse, Error> {
    let refused = |refusal: Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = config_from(variable).map_err(refused)?;
    check_payload(&event.payload).map_err(refused)?;
    let day = utc_day(SystemClock.now())
        .ok_or(Refused::Clock)
        .map_err(refused)?;
    let dynamodb = aws_sdk_dynamodb::Client::from_conf(
        dynamodb_config(variable)
            .map_err(Refused::from)
            .map_err(refused)?,
    );
    let sqs = aws_sdk_sqs::Client::from_conf(sqs_config(variable).map_err(refused)?);
    let runtime = tokio::runtime::Handle::current();
    // The one store, over the data table, reads the settings and then the watches.
    let store = DynamoStore::new(dynamodb, config.table, runtime.clone());
    let mut queue = SqsQueue::new(sqs, config.queue_url, runtime);
    let response = tokio::task::spawn_blocking(move || dispatch(&store, &store, &mut queue, day))
        .await
        .map_err(|_| {
            tracing::error!("The dispatch stopped before it returned");
            Error::from("The dispatcher's run stopped before it returned")
        })?
        .map_err(|error| {
            tracing::error!("{error}");
            Error::from(error)
        })?;
    log(&response);
    if let Some(failure) = response.failure() {
        tracing::error!("{failure}");
        return Err(Error::from(failure));
    }
    Ok(response)
}

/// Writes the counts in one line and a warning for each failed search, which hold no URL, address
/// or message.
fn log(response: &DispatchResponse) {
    tracing::info!(
        "Day {}: searches {}, paused {}, queued {}, failed {}, refused URLs {}, unreadable watches {}",
        response.day,
        response.searches,
        response.paused,
        response.queued,
        response.failed.len(),
        response.refused_urls,
        response.unreadable_watches,
    );
    for failed in &response.failed {
        tracing::warn!(
            "Search {} was not queued: code {}",
            failed.search_id,
            failed.code
        );
    }
}
