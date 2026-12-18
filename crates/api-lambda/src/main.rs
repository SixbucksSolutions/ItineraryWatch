//! The API Lambda function (E0.7-T02-S01, E0.7-T03-S01, E0.8-T01-S02), for the `provided.al2023`
//! runtime on arm64, behind an API Gateway HTTP API with payload format 2.0.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The configuration is read and checked once per invocation, before the request is read**
//!   ([`api_lambda::config_from`]); a refusal is logged by the variable's name, never its value,
//!   and fails the invocation, which API Gateway answers with a 500.
//! - **The warming ping MUST NOT be logged as a failed request** (D129, #74): the schedule
//!   `itinerarywatch-api-warming` invokes the function every 3 minutes with exactly
//!   [`api_lambda::WARMING_PING`], `{"warm":true}`. **It is answered after the configuration's
//!   checks**, so that a misconfigured deploy writes an error line naming the variable to the
//!   function's log within 3 minutes, which Terry MAY read; nothing monitors or alarms on it.
//!   **It is answered before any SDK client is built**: it returns `null`, which nothing
//!   reads, reads no token, store or queue, makes no network call, and logs one debug line, which
//!   the default level drops.
//! - **A malformed event is a 400 JSON answer, not a panic** ([`api_lambda::ApiResponse::bad_event`]),
//!   logged as `Request other other: status 400`, a near miss at the ping included.
//! - **The stores' and the queue's calls MUST run inside `tokio::task::spawn_blocking`** (D50):
//!   `store::DynamoStore` and `dispatcher_lambda::SqsQueue` run the SDKs' futures on the runtime's
//!   handle. Every `DynamoDB` and SQS call is bounded by the checker's constants
//!   (`checker_lambda::dynamodb_config`, `dispatcher_lambda::sqs_config`), **and every one MUST
//!   end by the request's deadline**, [`api_lambda::REQUEST_DEADLINE`] after the invocation
//!   starts, which the three stores (the accounts, the watches and the history the sailings'
//!   routes read) and the queue are given, so that the function answers before API
//!   Gateway's 29 seconds (E0.7-T04-S02).
//! - **Each request MUST be logged in one line holding its method, its route's pattern (such as
//!   `/users/{id}`, never the raw path), its status, on a 401 the refusal's name, the count of
//!   searches it queued, and, while an admin acts as another user, the admin's user id and the
//!   acted user's id (E0.12-T02-S05, D212, D252), and nothing else**: no address, token, `sub`,
//!   body, header but those two ids, URL, queue address or client address. **Each search the queue
//!   did not take is one warning more**, with its search's id and its error's code only. The
//!   library makes the lines (`api_lambda::Handled::log_lines`), so that its tests hold their text.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use api_lambda::{
    Api, ApiResponse, Handled, Level, Payload, REQUEST_DEADLINE, config_from, method_name,
};
use checker_lambda::dynamodb_config;
use dispatcher_lambda::{SqsQueue, sqs_config};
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

/// Handles one invocation: the configuration and the client first, then the request.
async fn handle(event: LambdaEvent<Value>) -> Result<Value, Error> {
    let deadline = Instant::now() + REQUEST_DEADLINE;
    let config = config_from(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let api = Api::new(&config.token).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let client_config = dynamodb_config(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let queue_config = sqs_config(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let request = match Payload::read(&event.payload) {
        // The schedule's warming ping (D129): the configuration above is checked, and nothing
        // else is done; it is no request, so it has no request's log line.
        Payload::WarmingPing => {
            tracing::debug!("Warming ping");
            return Ok(Value::Null);
        }
        Payload::Malformed(_) => {
            let response = ApiResponse::bad_event();
            tracing::info!("Request other other: status {}", response.status);
            return Ok(response.to_event());
        }
        Payload::Request(request) => request,
    };
    let runtime = tokio::runtime::Handle::current();
    let client = aws_sdk_dynamodb::Client::from_conf(client_config);
    let mut accounts = DynamoStore::new(client.clone(), config.table.clone(), runtime.clone())
        .with_deadline(deadline);
    let mut watches = DynamoStore::new(client.clone(), config.table.clone(), runtime.clone())
        .with_deadline(deadline);
    // The instance's settings (E0.9-T02-S03, D152): the same table, one `Query` on `SETTINGS`.
    let mut settings = DynamoStore::new(client.clone(), config.table.clone(), runtime.clone())
        .with_deadline(deadline);
    // The history the sailings' routes read, and never write.
    let history = DynamoStore::new(client, config.table, runtime.clone()).with_deadline(deadline);
    let sqs = aws_sdk_sqs::Client::from_conf(queue_config);
    let mut queue = SqsQueue::new(sqs, config.queue_url, runtime).with_deadline(deadline);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let method = method_name(&request.method);
    let handled = tokio::task::spawn_blocking(move || {
        api.respond(
            &mut accounts,
            &mut watches,
            &history,
            &mut queue,
            &mut settings,
            &request,
            now,
        )
    })
    .await
    .map_err(|_| {
        tracing::error!("Request {method}: the handler stopped before it answered");
        Error::from("The API's handler stopped before it answered")
    })?;
    log(method, &handled);
    Ok(handled.response.to_event())
}

/// Writes the request's log lines (`Handled::log_lines`), each at its level.
fn log(method: &str, handled: &Handled) {
    for line in handled.log_lines(method) {
        match line.level {
            Level::Info => tracing::info!("{}", line.text),
            Level::Warn => tracing::warn!("{}", line.text),
            Level::Error => tracing::error!("{}", line.text),
        }
    }
}
