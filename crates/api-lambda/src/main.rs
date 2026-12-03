//! The API Lambda function (E0.7-T02-S01), for the `provided.al2023` runtime on arm64, behind an
//! API Gateway HTTP API with payload format 2.0.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The configuration is read and checked once per invocation, before the request is read**
//!   ([`api_lambda::config_from`]); a refusal is logged by the variable's name, never its value,
//!   and fails the invocation, which API Gateway answers with a 500.
//! - **A malformed event is a 400 JSON answer, not a panic** ([`api_lambda::ApiResponse::bad_event`]).
//! - **The store's calls MUST run inside `tokio::task::spawn_blocking`** (D50): `store::DynamoStore`
//!   runs the SDK's futures on the runtime's handle. Every `DynamoDB` call is bounded by the
//!   checker's constants (`checker_lambda::dynamodb_config`).
//! - **Each request MUST be logged in one line holding its method, its route's pattern (such as
//!   `/users/{id}`, never the raw path), its status and, on a 401, the refusal's name, and nothing
//!   else**: no address, token, `sub`, body, header or client address.

use std::time::{SystemTime, UNIX_EPOCH};

use api_lambda::{Api, ApiRequest, ApiResponse, Handled, config_from};
use checker_lambda::dynamodb_config;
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
    let config = config_from(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let api = Api::new(&config.token, &config.publishable_key).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let client_config = dynamodb_config(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let Ok(request) = ApiRequest::from_event(&event.payload) else {
        let response = ApiResponse::bad_event();
        tracing::info!("Request other other: status {}", response.status);
        return Ok(response.to_event());
    };
    let client = aws_sdk_dynamodb::Client::from_conf(client_config);
    let mut store = DynamoStore::new(client, config.table, tokio::runtime::Handle::current());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let method = method_name(&request.method);
    let handled = tokio::task::spawn_blocking(move || api.respond(&mut store, &request, now))
        .await
        .map_err(|_| {
            tracing::error!("Request {method}: the handler stopped before it answered");
            Error::from("The API's handler stopped before it answered")
        })?;
    log(method, &handled);
    Ok(handled.response.to_event())
}

/// The method for the log line: one of the methods HTTP defines, or `other`, so that no text a
/// caller chose reaches the log.
fn method_name(method: &str) -> &'static str {
    [
        "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "TRACE", "CONNECT",
    ]
    .into_iter()
    .find(|known| *known == method)
    .unwrap_or("other")
}

/// Writes the request's one log line.
fn log(method: &str, handled: &Handled) {
    let status = handled.response.status;
    let route = handled.route;
    match handled.refusal {
        Some(refusal) => {
            tracing::info!("Request {method} {route}: status {status}, refusal {refusal}");
        }
        None if status >= 500 => tracing::error!("Request {method} {route}: status {status}"),
        None => tracing::info!("Request {method} {route}: status {status}"),
    }
}
