//! The sailing ids' backfill Lambda function (E0.8-T06-S01, D143), for the `provided.al2023`
//! runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST give every sailing in the data table its id and answer the counts**
//!   as [`sailing_ids_lambda::Backfilled`], from the payload `{"backfill":true}` alone. A missing
//!   or malformed configuration, and any other payload, MUST refuse the invocation before any read
//!   (the library's rules).
//! - **A log line MUST hold only counts, a refusal's sentence or an error's**: never a secret, a
//!   credential or the payload.

use checker_lambda::{dynamodb_config, table_config};
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use sailing_ids_lambda::{Backfilled, Refused, backfill, backfill_requested};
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

/// Handles one invocation: the configuration, then the payload, are checked before anything is
/// read.
async fn handle(event: LambdaEvent<Value>) -> Result<Backfilled, Error> {
    let refused = |refusal: Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let table = table_config(variable)
        .map_err(Refused::from)
        .map_err(refused)?;
    backfill_requested(&event.payload).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(
        dynamodb_config(variable)
            .map_err(Refused::from)
            .map_err(refused)?,
    );
    let mut store = DynamoStore::new(client, table, tokio::runtime::Handle::current());
    // The store's methods MUST be called from outside the runtime's async context.
    let done = tokio::task::spawn_blocking(move || backfill(&mut store))
        .await
        .map_err(|error| Error::from(format!("The backfill stopped before it returned: {error}")))?
        .map_err(|error| {
            tracing::error!("The backfill stopped: {error}");
            Error::from(error)
        })?;
    tracing::info!(
        "Sailing ids backfilled: sailings {}, made {}, found {}",
        done.sailings,
        done.made,
        done.found
    );
    Ok(done)
}
