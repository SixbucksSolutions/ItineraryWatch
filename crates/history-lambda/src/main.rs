//! The history Lambda function (E0.4-T03-S02), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST read one page of the day's searches' history and return it** as
//!   [`history_lambda::HistoryPage`]: the searches the watches hold, at most
//!   [`history_lambda::PAGE_SIZE`] of them, from the payload's `after` (exactly `{}` or
//!   `{"after": "<search id>"}`). A missing or malformed configuration, and any other payload, MUST
//!   refuse the invocation before any read (the library's rules).
//! - **It MUST write nothing.**
//! - **A log line MUST NOT hold a secret, a credential or the payload**: it names the counts of
//!   searches, checks and sailings, whether another page follows, or a refusal's sentence.

use checker_lambda::{dynamodb_config, table_config};
use history_lambda::{HistoryPage, Refused, after, read_page};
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

/// Handles one invocation: the configuration, then the payload, are checked before anything is read.
async fn handle(event: LambdaEvent<Value>) -> Result<HistoryPage, Error> {
    let refused = |refusal: Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let table = table_config(variable)
        .map_err(Refused::from)
        .map_err(refused)?;
    let after = after(&event.payload).map_err(refused)?;
    let client = aws_sdk_dynamodb::Client::from_conf(
        dynamodb_config(variable)
            .map_err(Refused::from)
            .map_err(refused)?,
    );
    let store = DynamoStore::new(client, table, tokio::runtime::Handle::current());
    // The store's methods MUST be called from outside the runtime's async context.
    let page = tokio::task::spawn_blocking(move || read_page(&store, &store, after.as_ref()))
        .await
        .map_err(|error| Error::from(format!("The read stopped before it returned: {error}")))?
        .map_err(|error| {
            tracing::error!("{error}");
            Error::from(error)
        })?;
    tracing::info!(
        "History read: searches {}, checks {}, sailings {}, more {}",
        page.view.searches.len(),
        page.view
            .searches
            .iter()
            .map(|search| search.checks.len())
            .sum::<usize>(),
        page.view.sailings.len(),
        page.next.is_some()
    );
    Ok(page)
}
