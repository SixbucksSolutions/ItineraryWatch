//! The history Lambda function (E0.4-T03-S02), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST read every configured search's history and return it** as
//!   [`history_view::HistoryView`]; the payload MUST be ignored, and a missing or malformed
//!   configuration MUST refuse the invocation before any read (the library's rules).
//! - **It MUST write nothing.**
//! - **A log line MUST NOT hold a secret or a credential**: it names the counts of searches,
//!   checks and sailings, or a refusal's sentence.

use checker_lambda::{config_from, dynamodb_config};
use history_lambda::read_history;
use history_view::HistoryView;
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
async fn handle(_event: LambdaEvent<IgnoredAny>) -> Result<HistoryView, Error> {
    let refused = |refusal: checker_lambda::Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let config = config_from(variable).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(dynamodb_config(variable).map_err(refused)?);
    let store = DynamoStore::new(
        client,
        config.table.clone(),
        tokio::runtime::Handle::current(),
    );
    // The store's methods MUST be called from outside the runtime's async context.
    let view = tokio::task::spawn_blocking(move || read_history(&store, &config))
        .await
        .map_err(|error| Error::from(format!("The read stopped before it returned: {error}")))?
        .map_err(|error| {
            tracing::error!("{error}");
            Error::from(error)
        })?;
    tracing::info!(
        "History read: searches {}, checks {}, sailings {}",
        view.searches.len(),
        view.searches
            .iter()
            .map(|search| search.checks.len())
            .sum::<usize>(),
        view.sailings.len()
    );
    Ok(view)
}
