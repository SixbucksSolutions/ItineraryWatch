//! A failed SQS invocation's message released at once (E0.7-T04-S01, D117), so that its cruise
//! line's FIFO group is not held for the queue's visibility timeout.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every SQS invocation that returns an error MUST first set its message's visibility to 0**
//!   ([`settle`]): a check whose outcome is `error`, and a refused event or configuration alike.
//!   SQS then hands the message out again at its next poll, and with `maxReceiveCount` 1 moves it
//!   to the dead-letter queue, so the line's later messages wait seconds, not the queue's 5,400.
//! - **An invocation that does not fail MUST NOT touch the visibility**: Lambda's trigger deletes
//!   its message. A `stale` or `dropped` message is such an answer.
//! - **The release is `ChangeMessageVisibility` with `VisibilityTimeout` 0 on the record's
//!   `receiptHandle`** ([`queued_receipt_handle`]), through the queue at
//!   [`QUEUE_URL_VARIABLE`], which the application stack sets. Where that is not set, or the event
//!   has no receipt handle, nothing is released, and the invocation still fails.
//! - **A release that fails does not change the outcome**: the invocation still fails, and the
//!   message waits out its visibility timeout as before. Its log line holds the AWS error code
//!   only. **No log line and no error MAY hold the receipt handle or the queue's address.**
//! - **A Lambda that dies without returning, such as on its timeout, releases nothing**: its message
//!   holds the line's group for the visibility timeout, up to 90 minutes.

use serde_json::Value;

use crate::{
    QueuedResponse, Refused, aws_error_code, aws_identity, bounded_retry, bounded_timeouts,
};

/// The environment variable that holds the checks queue's URL, an `https` URL whose path ends in
/// `.fifo`. The application stack sets it (E0.7-T04-S01).
pub const QUEUE_URL_VARIABLE: &str = "ITINERARYWATCH_QUEUE_URL";

/// The SQS event's one key, and its record's receipt handle.
const RECORDS_KEY: &str = "Records";
const RECEIPT_HANDLE_KEY: &str = "receiptHandle";

/// The queue's URL through `lookup`: `None` where [`QUEUE_URL_VARIABLE`] is not set.
///
/// # Errors
///
/// [`Refused::Malformed`] when it is set and is not an `https` URL whose path ends in `.fifo`.
/// **No refusal holds its value.**
pub fn queue_url_from(lookup: impl Fn(&str) -> Option<String>) -> Result<Option<String>, Refused> {
    let Some(url) = lookup(QUEUE_URL_VARIABLE) else {
        return Ok(None);
    };
    let rest = url.strip_prefix("https://").unwrap_or_default();
    let host = rest.split('/').next().unwrap_or_default();
    let fits = !host.is_empty()
        && rest.len() > host.len()
        && std::path::Path::new(rest)
            .extension()
            .is_some_and(|extension| extension == "fifo")
        && url.bytes().all(|byte| byte.is_ascii_graphic());
    if fits {
        Ok(Some(url))
    } else {
        Err(Refused::Malformed {
            variable: QUEUE_URL_VARIABLE,
            why: "It is not an https SQS FIFO queue's URL.".to_owned(),
        })
    }
}

/// The receipt handle of the event's first record, where it has one. **It MUST NOT be logged.**
#[must_use]
pub fn queued_receipt_handle(payload: &Value) -> Option<String> {
    payload
        .get(RECORDS_KEY)?
        .get(0)?
        .get(RECEIPT_HANDLE_KEY)?
        .as_str()
        .filter(|handle| !handle.is_empty())
        .map(str::to_owned)
}

/// Sets a received message's visibility.
pub trait Releaser {
    /// Sets the visibility of the message `receipt_handle` names to 0.
    ///
    /// # Errors
    ///
    /// The failure's AWS error code, or a word for its kind. **It MUST NOT be a message, the
    /// receipt handle or the queue's address.**
    fn release(&self, receipt_handle: &str) -> Result<(), String>;
}

/// What became of a failed invocation's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Release {
    /// Its visibility was set to 0.
    Released,
    /// The call failed, with its AWS error code; the message waits out its visibility timeout.
    Failed(String),
    /// [`QUEUE_URL_VARIABLE`] is not set, or is malformed, so nothing was released.
    NotConfigured,
    /// The event holds no receipt handle, so nothing was released.
    NoReceipt,
}

impl Release {
    /// The step's name, for the log.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Released => "released",
            Self::Failed(_) => "release_failed",
            Self::NotConfigured => "not_configured",
            Self::NoReceipt => "no_receipt",
        }
    }
}

/// A failed SQS invocation: the error's sentence, which holds no secret, and what became of its
/// message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedFailure {
    /// The invocation's error, as a sentence.
    pub sentence: String,
    /// What became of the message.
    pub release: Release,
}

/// The invocation's result: `outcome` when it does not fail, else a [`QueuedFailure`] after the
/// message is released through `releaser`, on the calling thread. `outcome` is the check's answer,
/// or the sentence of a refusal that came before any check.
///
/// # Errors
///
/// A [`QueuedFailure`] when `outcome` is an error, or an answer whose outcome is `error`
/// ([`QueuedResponse::failed`]); never because the release failed.
pub fn settle<R: Releaser>(
    outcome: Result<QueuedResponse, String>,
    releaser: Option<&R>,
    receipt_handle: Option<&str>,
) -> Result<QueuedResponse, QueuedFailure> {
    let sentence = match outcome {
        Ok(response) if !response.failed() => return Ok(response),
        Ok(response) => format!(
            "The check of search {} ended in an error, so its message is not handled",
            response.search_id
        ),
        Err(sentence) => sentence,
    };
    let release = match (releaser, receipt_handle) {
        (None, _) => Release::NotConfigured,
        (Some(_), None) => Release::NoReceipt,
        (Some(releaser), Some(handle)) => releaser
            .release(handle)
            .map_or_else(Release::Failed, |()| Release::Released),
    };
    Err(QueuedFailure { sentence, release })
}

/// The SQS client's configuration, from Lambda's variables through `lookup`, bounded by the
/// checker's constants as its other clients are.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set.
pub fn sqs_config(lookup: impl Fn(&str) -> Option<String>) -> Result<aws_sdk_sqs::Config, Refused> {
    let (region, credentials) = aws_identity(lookup)?;
    Ok(aws_sdk_sqs::Config::builder()
        .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
        .region(region)
        .credentials_provider(credentials)
        .timeout_config(bounded_timeouts())
        .retry_config(bounded_retry())
        .build())
}

/// The real [`Releaser`]: SQS's `ChangeMessageVisibility` with `VisibilityTimeout` 0.
///
/// Like `store::DynamoStore`, it runs the SDK's future on `runtime`, so **[`Releaser::release`]
/// MUST be called from outside that runtime's async context**, such as from `spawn_blocking`.
pub struct SqsReleaser {
    client: aws_sdk_sqs::Client,
    queue_url: String,
    runtime: tokio::runtime::Handle,
}

impl SqsReleaser {
    /// The releaser of the queue at `queue_url`, through `client`, on `runtime`.
    #[must_use]
    pub fn new(
        client: aws_sdk_sqs::Client,
        queue_url: impl Into<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            client,
            queue_url: queue_url.into(),
            runtime,
        }
    }
}

impl Releaser for SqsReleaser {
    fn release(&self, receipt_handle: &str) -> Result<(), String> {
        let call = self
            .client
            .change_message_visibility()
            .queue_url(&self.queue_url)
            .receipt_handle(receipt_handle)
            .visibility_timeout(0)
            .send();
        self.runtime
            .block_on(call)
            .map(|_| ())
            .map_err(|error| aws_error_code(&error))
    }
}

#[cfg(test)]
mod tests;
