//! The real [`Queue`]: SQS's `SendMessageBatch`, through the AWS SDK for Rust.

use std::time::Instant;

use aws_sdk_sqs::types::SendMessageBatchRequestEntry;
use checker_lambda::{aws_error_code, aws_identity, bounded_retry, bounded_timeouts};

use crate::{BATCH_SIZE, Delivery, Message, Queue, Refused};

/// The SQS client's configuration, from Lambda's variables through `lookup`, bounded by the
/// checker's constants exactly as its `DynamoDB` client is: a connection within 3 s, an attempt
/// within 5 s, a call within 15 s, and at most 3 attempts.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set. A value is never put in an error.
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

/// The [`Queue`] that sends through SQS's `SendMessageBatch`.
///
/// Like `store::DynamoStore`, it runs the SDK's future on `runtime`, so **[`Queue::send_batch`] MUST
/// be called from outside that runtime's async context**, such as from `spawn_blocking`, and the
/// runtime MUST be a multi-thread one with its I/O and time drivers enabled. **A failure it gives
/// is an error code only**, never SQS's message or the queue's address.
pub struct SqsQueue {
    client: aws_sdk_sqs::Client,
    queue_url: String,
    runtime: tokio::runtime::Handle,
    deadline: Option<Instant>,
}

/// The error code of a send the queue's deadline stopped ([`SqsQueue::with_deadline`]).
pub const DEADLINE_CODE: &str = "deadline";

impl SqsQueue {
    /// The queue at `queue_url`, through `client`, on `runtime`.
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
            deadline: None,
        }
    }

    /// The same queue, whose sends MUST end by `deadline` (E0.7-T04-S02): a send is not started
    /// once it has passed, and one still running when it passes is cut off, each failing with the
    /// code [`DEADLINE_CODE`]. A send cut off MAY still have been taken by SQS, as with any
    /// timeout.
    #[must_use]
    pub const fn with_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }
}

impl Queue for SqsQueue {
    fn send_batch(&mut self, batch: &[Message]) -> Result<Vec<Delivery>, String> {
        if batch.len() > BATCH_SIZE {
            return Err("batch_too_large".to_owned());
        }
        let entries = batch
            .iter()
            .map(|message| {
                SendMessageBatchRequestEntry::builder()
                    .id(&message.id)
                    .message_body(&message.body)
                    .message_group_id(&message.group)
                    .message_deduplication_id(&message.deduplication)
                    .build()
                    .map_err(|_| "construction_failure".to_owned())
            })
            .collect::<Result<Vec<_>, String>>()?;
        let call = self
            .client
            .send_message_batch()
            .queue_url(&self.queue_url)
            .set_entries(Some(entries))
            .send();
        let output = match self.deadline {
            None => self.runtime.block_on(call),
            Some(deadline) if Instant::now() >= deadline => return Err(DEADLINE_CODE.to_owned()),
            Some(deadline) => self
                .runtime
                .block_on(async move {
                    tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), call).await
                })
                .map_err(|_| DEADLINE_CODE.to_owned())?,
        }
        .map_err(|error| aws_error_code(&error))?;
        let accepted = output.successful().iter().map(|entry| Delivery {
            id: entry.id().to_owned(),
            result: Ok(()),
        });
        let refused = output.failed().iter().map(|entry| Delivery {
            id: entry.id().to_owned(),
            result: Err(entry.code().to_owned()),
        });
        Ok(accepted.chain(refused).collect())
    }
}
