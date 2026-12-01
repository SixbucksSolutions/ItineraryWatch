//! The rehearsal Lambda function (E0.4-T03-S02, E0.6-T01-S04), for the `provided.al2023` runtime
//! on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST run the one step its payload names**, `{"step": n}` with `n` from 1 to
//!   4, which checks the rehearsal's Celebrity search and then its Norwegian one, and return
//!   [`rehearsal_lambda::StepResponse`]. Any other payload is refused by the runtime as it reads it
//!   into [`rehearsal_lambda::StepRequest`], before this handler runs, so nothing is read or
//!   written (the library's rules).
//! - **It MUST make no request to a cruise line**: its only `Fetch`es are the library's
//!   `RecordedFetch` and `RecordedNorwegianFetch`. Its only calls are `DynamoDB`'s, on
//!   `itinerarywatch-rehearsal`, through the checker's bounded client configuration.
//! - **A log line MUST NOT hold a secret, a credential or a response's body**: it names the step,
//!   its day, which search (1 for Celebrity's, 2 for Norwegian's), how many items step 1 deleted,
//!   its outcome and its counts, or a refusal's sentence.

use checker_lambda::{SearchResult, dynamodb_config};
use history::CheckResult;
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use rehearsal_lambda::{REHEARSAL_TABLE, StepRequest, StepResponse, run_step};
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

/// Handles one invocation: the payload is already a valid step.
async fn handle(event: LambdaEvent<StepRequest>) -> Result<StepResponse, Error> {
    let step = event.payload.step;
    let config = dynamodb_config(variable).map_err(|refusal| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    })?;
    let client = aws_sdk_dynamodb::Client::from_conf(config);
    let mut store = DynamoStore::new(client, REHEARSAL_TABLE, tokio::runtime::Handle::current());
    // The store's methods MUST be called from outside the runtime's async context.
    let response = tokio::task::spawn_blocking(move || run_step(&mut store, step))
        .await
        .map_err(|error| {
            tracing::error!("Step {}: it stopped before it returned", step.number());
            Error::from(format!("The step stopped before it returned: {error}"))
        })?
        .map_err(|error| {
            tracing::error!("Step {}: {error}", step.number());
            Error::from(error)
        })?;
    log(&response);
    Ok(response)
}

/// Writes one log line for each search the step checked, which holds no detail and no error
/// sentence.
fn log(response: &StepResponse) {
    let number = response.step.number();
    let day = response.day;
    let emptied = response
        .emptied
        .map_or_else(|| "none".to_owned(), |count| count.to_string());
    for (index, search) in response.outcomes.iter().enumerate() {
        let outcome = search.result.name();
        let line = index + 1;
        match &search.result {
            SearchResult::Checked { check, changes } => match &check.result {
                CheckResult::Read { sailings } => tracing::info!(
                    "Step {number}, day {day}, search {line}: emptied {emptied}, outcome \
                     {outcome}, result read, sailings {sailings}, changes {}",
                    changes.len()
                ),
                CheckResult::Failed(failure) => tracing::info!(
                    "Step {number}, day {day}, search {line}: emptied {emptied}, outcome \
                     {outcome}, result failed, reason {}",
                    failure.reason
                ),
            },
            SearchResult::Error { kind, .. } => tracing::error!(
                "Step {number}, day {day}, search {line}: emptied {emptied}, outcome {outcome}, \
                 kind {}",
                kind.name()
            ),
            SearchResult::AlreadyChecked | SearchResult::NotAfterLastSuccess { .. } => {
                tracing::info!(
                    "Step {number}, day {day}, search {line}: emptied {emptied}, outcome {outcome}"
                );
            }
        }
    }
}
