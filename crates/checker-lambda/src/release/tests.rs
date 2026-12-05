//! The release's tests, over a fake [`Releaser`]: no test reaches AWS.

use std::cell::RefCell;

use history::SearchId;
use sailing::Date;
use serde_json::json;

use super::{
    QUEUE_URL_VARIABLE, QueuedFailure, Release, Releaser, SqsReleaser, queue_url_from,
    queued_receipt_handle, settle, sqs_config,
};
use crate::{
    DYNAMODB_ATTEMPT_TIMEOUT, DYNAMODB_CALL_TIMEOUT, DYNAMODB_CONNECT_TIMEOUT,
    DYNAMODB_MAX_ATTEMPTS, ErrorKind, NotifierStep, QueuedError, QueuedOutcome, QueuedResponse,
    Refused,
};

const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";
const QUEUE_URL: &str =
    "https://sqs.us-east-2.amazonaws.com/123456789012/itinerarywatch-checks.fifo";
const HANDLE: &str = "a-receipt-handle";

/// A fake releaser: it records each handle it is given, and answers `answer`.
struct FakeReleaser {
    calls: RefCell<Vec<String>>,
    answer: Result<(), String>,
}

impl FakeReleaser {
    fn answering(answer: Result<(), String>) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            answer,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Releaser for FakeReleaser {
    fn release(&self, receipt_handle: &str) -> Result<(), String> {
        self.calls.borrow_mut().push(receipt_handle.to_owned());
        self.answer.clone()
    }
}

fn response(outcome: QueuedOutcome) -> QueuedResponse {
    QueuedResponse {
        day: Date::new(2026, 12, 4).expect("A real date"),
        search_id: SearchId::new(TERRY_ID).expect("An id"),
        outcome,
        search: None,
        error: (outcome == QueuedOutcome::Error).then(|| QueuedError {
            kind: ErrorKind::Store,
            error: "The store failed.".to_owned(),
        }),
        notifier: NotifierStep::NotAsked,
        notifier_error: None,
    }
}

#[test]
fn a_failed_check_releases_its_message_then_errs() {
    let releaser = FakeReleaser::answering(Ok(()));
    let failure = settle(
        Ok(response(QueuedOutcome::Error)),
        Some(&releaser),
        Some(HANDLE),
    )
    .expect_err("An error outcome fails the invocation");
    assert_eq!(failure.release, Release::Released);
    assert!(failure.sentence.contains(TERRY_ID));
    assert!(
        !failure.sentence.contains(HANDLE),
        "The handle is never in a sentence"
    );
    assert_eq!(releaser.calls(), vec![HANDLE.to_owned()]);
}

#[test]
fn a_refused_event_or_configuration_releases_its_message_then_errs() {
    let releaser = FakeReleaser::answering(Ok(()));
    let failure = settle(
        Err("The function's configuration has no ITINERARYWATCH_TABLE.".to_owned()),
        Some(&releaser),
        Some(HANDLE),
    )
    .expect_err("A refusal fails the invocation");
    assert_eq!(
        failure,
        QueuedFailure {
            sentence: "The function's configuration has no ITINERARYWATCH_TABLE.".to_owned(),
            release: Release::Released,
        }
    );
    assert_eq!(releaser.calls().len(), 1);
}

#[test]
fn an_answer_that_does_not_fail_never_touches_the_visibility() {
    for outcome in [
        QueuedOutcome::Stale,
        QueuedOutcome::Dropped,
        QueuedOutcome::AlreadyAttempted,
        QueuedOutcome::Checked,
        QueuedOutcome::AlreadyChecked,
        QueuedOutcome::NotAfterLastSuccess,
    ] {
        let releaser = FakeReleaser::answering(Ok(()));
        let answer = settle(Ok(response(outcome)), Some(&releaser), Some(HANDLE))
            .expect("Only an error fails");
        assert_eq!(answer.outcome, outcome);
        assert_eq!(releaser.calls(), Vec::<String>::new(), "{}", outcome.name());
    }
}

#[test]
fn a_release_that_fails_still_errs_with_its_code() {
    let releaser = FakeReleaser::answering(Err("AccessDenied".to_owned()));
    let failure = settle(
        Ok(response(QueuedOutcome::Error)),
        Some(&releaser),
        Some(HANDLE),
    )
    .expect_err("The invocation still fails");
    assert_eq!(failure.release, Release::Failed("AccessDenied".to_owned()));
    assert_eq!(failure.release.name(), "release_failed");
}

#[test]
fn with_no_queue_or_no_receipt_nothing_is_released_and_it_still_errs() {
    let failure = settle::<FakeReleaser>(Ok(response(QueuedOutcome::Error)), None, Some(HANDLE))
        .expect_err("It still fails");
    assert_eq!(failure.release, Release::NotConfigured);
    let releaser = FakeReleaser::answering(Ok(()));
    let failure = settle(Ok(response(QueuedOutcome::Error)), Some(&releaser), None)
        .expect_err("It still fails");
    assert_eq!(failure.release, Release::NoReceipt);
    assert_eq!(releaser.calls(), Vec::<String>::new());
}

#[test]
fn the_receipt_handle_is_read_from_the_first_record() {
    let event = json!({ "Records": [ { "receiptHandle": HANDLE, "eventSource": "aws:sqs" } ] });
    assert_eq!(queued_receipt_handle(&event), Some(HANDLE.to_owned()));
    for event in [
        json!({ "Records": [ { "receiptHandle": "" } ] }),
        json!({ "Records": [ { "receiptHandle": 1 } ] }),
        json!({ "Records": [] }),
        json!({ "searchId": TERRY_ID }),
    ] {
        assert_eq!(queued_receipt_handle(&event), None, "{event}");
    }
}

#[test]
fn the_queues_url_is_optional_and_checked_and_never_in_a_refusal() {
    let unset = |_: &str| None;
    assert_eq!(queue_url_from(unset), Ok(None));
    let set = |name: &str| (name == QUEUE_URL_VARIABLE).then(|| QUEUE_URL.to_owned());
    assert_eq!(queue_url_from(set), Ok(Some(QUEUE_URL.to_owned())));
    for bad in [
        "http://sqs.us-east-2.amazonaws.com/123456789012/itinerarywatch-checks.fifo",
        "https://sqs.us-east-2.amazonaws.com/123456789012/itinerarywatch-checks",
        "https:///itinerarywatch-checks.fifo",
        "https://sqs.us-east-2.amazonaws.com",
        "https://sqs.us-east-2.amazonaws.com/1 2/itinerarywatch-checks.fifo",
        "",
    ] {
        let lookup = |name: &str| (name == QUEUE_URL_VARIABLE).then(|| bad.to_owned());
        let refusal = queue_url_from(lookup).expect_err(bad);
        assert!(matches!(
            refusal,
            Refused::Malformed {
                variable: QUEUE_URL_VARIABLE,
                ..
            }
        ));
        if !bad.is_empty() {
            assert!(
                !refusal.to_string().contains(bad),
                "No refusal holds the value"
            );
        }
    }
}

#[test]
fn the_sqs_client_is_bounded_as_the_other_clients_are() {
    let lookup = |name: &str| {
        Some(
            match name {
                "AWS_REGION" => "us-east-2",
                "AWS_ACCESS_KEY_ID" => "AKIDEXAMPLE",
                "AWS_SECRET_ACCESS_KEY" => "secret",
                _ => return None,
            }
            .to_owned(),
        )
    };
    let config = sqs_config(lookup).expect("The variables are set");
    let timeouts = config.timeout_config().expect("Timeouts are set");
    assert_eq!(timeouts.connect_timeout(), Some(DYNAMODB_CONNECT_TIMEOUT));
    assert_eq!(
        timeouts.operation_attempt_timeout(),
        Some(DYNAMODB_ATTEMPT_TIMEOUT)
    );
    assert_eq!(timeouts.operation_timeout(), Some(DYNAMODB_CALL_TIMEOUT));
    let retries = config.retry_config().expect("Retries are set");
    assert_eq!(retries.max_attempts(), DYNAMODB_MAX_ATTEMPTS);
    assert!(matches!(
        sqs_config(|_: &str| None),
        Err(Refused::Missing("AWS_REGION"))
    ));
}

#[test]
fn the_real_releaser_reports_a_code_and_no_address() {
    // A local port nothing listens on: the call fails before reaching AWS.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("A runtime");
    let lookup = |name: &str| {
        Some(
            match name {
                "AWS_REGION" => "us-east-2",
                "AWS_ACCESS_KEY_ID" => "AKIDEXAMPLE",
                "AWS_SECRET_ACCESS_KEY" => "secret",
                _ => return None,
            }
            .to_owned(),
        )
    };
    let config = sqs_config(lookup)
        .expect("The variables are set")
        .to_builder()
        .endpoint_url("http://127.0.0.1:9")
        .build();
    let releaser = SqsReleaser::new(
        aws_sdk_sqs::Client::from_conf(config),
        "http://127.0.0.1:9/123456789012/itinerarywatch-checks.fifo",
        runtime.handle().clone(),
    );
    let code = releaser.release(HANDLE).expect_err("Nothing listens");
    assert!(!code.contains(HANDLE));
    assert!(!code.contains("127.0.0.1"));
    assert!(!code.contains("itinerarywatch-checks"));
}
