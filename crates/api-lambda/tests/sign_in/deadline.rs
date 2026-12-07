//! The request's deadline (E0.7-T04-S02, D111, D113): a store or a queue whose calls never end is
//! cut off at its deadline, so that the API answers before API Gateway's 29 seconds; and the
//! configuration the stack sets from an instance's values (D147, 6) is the one the function
//! accepts.

use std::time::{Duration, Instant};

use api_lambda::{Api, REQUEST_DEADLINE, config_from};
use dispatcher_lambda::{DEADLINE_CODE, SqsQueue, sqs_config};
use history::MemoryStore;
use sailing::CruiseLine;
use store::{DynamoStore, MemorySettingsStore};
use watch::MemoryWatchStore;

use crate::common::{FakeQueue, Harness, NOW, Token, request, settings};
use crate::watches::{CELEBRITY, body, id_of, search};

/// How long the tests' deadline is.
const SHORT: Duration = Duration::from_millis(300);

/// The variables Lambda sets, with no real credential.
fn lambda_variables(name: &str) -> Option<String> {
    match name {
        "AWS_REGION" => Some("us-east-2".to_owned()),
        "AWS_ACCESS_KEY_ID" => Some("AKIDEXAMPLE".to_owned()),
        "AWS_SECRET_ACCESS_KEY" => Some("not-a-real-secret".to_owned()),
        _ => None,
    }
}

/// A runtime for the SDKs, and a local listener that takes a connection and never answers.
fn runtime_and_silence() -> (tokio::runtime::Runtime, std::net::TcpListener, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("A local port");
    let port = listener.local_addr().expect("Its address").port();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("A runtime");
    (runtime, listener, format!("http://127.0.0.1:{port}"))
}

#[test]
fn the_deadline_is_20_seconds() {
    assert_eq!(REQUEST_DEADLINE, Duration::from_secs(20));
}

#[test]
fn a_login_whose_dynamodb_never_answers_is_a_500_at_the_deadline() {
    let (runtime, _listener, endpoint) = runtime_and_silence();
    // The function's own client, bounded at 15 s a call, pointed at the silent listener.
    let config = checker_lambda::dynamodb_config(lambda_variables)
        .expect("A configuration")
        .to_builder()
        .endpoint_url(endpoint)
        .build();
    let started = Instant::now();
    let mut accounts = DynamoStore::new(
        aws_sdk_dynamodb::Client::from_conf(config),
        "itinerarywatch-data",
        runtime.handle().clone(),
    )
    .with_deadline(started + SHORT);
    let api = Api::new(&settings()).expect("The settings are good");

    let handled = api.respond(
        &mut accounts,
        &mut MemoryWatchStore::new(),
        &MemoryStore::new(),
        &mut FakeQueue::default(),
        &mut MemorySettingsStore::new(),
        &request("POST", "/login", Some(&Token::alice()), None),
        NOW,
    );

    assert_eq!(handled.response.status, 500);
    let took = started.elapsed();
    assert!(took >= SHORT, "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

#[test]
fn a_watch_whose_queue_never_answers_is_made_and_its_search_not_queued() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let (runtime, _listener, endpoint) = runtime_and_silence();
    let config = sqs_config(lambda_variables)
        .expect("A configuration")
        .to_builder()
        .endpoint_url(endpoint)
        .build();
    let started = Instant::now();
    let mut queue = SqsQueue::new(
        aws_sdk_sqs::Client::from_conf(config),
        "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo",
        runtime.handle().clone(),
    )
    .with_deadline(started + SHORT);
    let made = body("One", &[search("celebrity", CELEBRITY)]);

    let handled = harness.api.respond(
        &mut harness.store,
        &mut harness.watches,
        &harness.history,
        &mut queue,
        &mut harness.settings,
        &request("POST", "/watches", Some(&Token::alice()), Some(&made)),
        NOW,
    );

    // The write is the commit point (D113): the answer stands, and the log names the search.
    assert_eq!(handled.response.status, 201);
    assert_eq!(handled.queued, 0);
    assert_eq!(handled.unqueued.len(), 1);
    assert_eq!(
        handled.unqueued[0].search_id,
        id_of(CruiseLine::Celebrity, CELEBRITY)
    );
    assert_eq!(handled.unqueued[0].code, DEADLINE_CODE);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// The Clerk settings the stack sets from an instance's values (D106, D147 6), read from
/// `instance.example.json` at the repository's root, the file CI synthesizes with:
/// `infra/tests/test_api.py` checks that the stack sets exactly its issuer, its key and its web
/// origin, so the function's configuration is checked against what the stack sets, not a copy.
#[test]
fn the_stacks_clerk_settings_from_the_example_instance_are_accepted() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../instance.example.json");
    let instance: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("The example instance"))
            .expect("The example instance is JSON");
    let text = |key: &str| {
        instance[key]
            .as_str()
            .unwrap_or_else(|| panic!("The example's {key}"))
            .to_owned()
    };
    let pem = text("clerkPublicKey");
    assert!(pem.starts_with("-----BEGIN PUBLIC KEY-----\n"));
    assert!(pem.ends_with("-----END PUBLIC KEY-----\n"));
    let issuer = text("clerkIssuer");
    let web_origin = text("webOrigin");
    let parties = serde_json::json!([web_origin]).to_string();
    let variables = |name: &str| {
        Some(match name {
            "ITINERARYWATCH_TABLE" => "itinerarywatch-data".to_owned(),
            "ITINERARYWATCH_CLERK_ISSUER" => issuer.clone(),
            "ITINERARYWATCH_CLERK_PUBLIC_KEY" => pem.clone(),
            "ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES" => parties.clone(),
            "ITINERARYWATCH_QUEUE_URL" => {
                "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo"
                    .to_owned()
            }
            _ => return None,
        })
    };
    let config = config_from(variables).expect("The stack's configuration");
    assert_eq!(config.token.public_key_pem, pem);
    assert_eq!(config.token.issuer, issuer);
    // The web app's origin alone since E0.8-T04-S01 (D139): the API's own is no party.
    assert_eq!(config.token.authorized_parties, [web_origin]);
    Api::new(&config.token).expect("The key and settings are accepted");
}
