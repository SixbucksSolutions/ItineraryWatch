//! The `DynamoDB` Local harness: the endpoint guard, the client, and a table for each test.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use std::io::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};
use aws_sdk_dynamodb::error::DisplayErrorContext;
use aws_sdk_dynamodb::types::{
    AttributeDefinition, AttributeValue, BillingMode, KeySchemaElement, KeyType,
    ScalarAttributeType,
};
use aws_sdk_dynamodb::{Client, Config};
use store::DynamoStore;
use tokio::runtime::{Builder, Handle, Runtime};

/// The environment variable that holds `DynamoDB` Local's endpoint.
const ENDPOINT_VARIABLE: &str = "ITINERARYWATCH_DYNAMODB_LOCAL";

/// The line a skipped test prints.
const SKIPPED: &str =
    "Skipped: ITINERARYWATCH_DYNAMODB_LOCAL is not set; CI runs this against DynamoDB Local";

/// A process-wide count, so that two tables of one process never share a name.
static TABLES_MADE: AtomicU32 = AtomicU32::new(0);

/// Whether `value` is an endpoint a test MAY reach: `http://localhost:<port>` or
/// `http://127.0.0.1:<port>`, with a port of 1 to 65535 and nothing after it.
///
/// # Errors
///
/// A sentence for a person, which never holds `value`.
pub(crate) fn check_endpoint(value: &str) -> Result<(), String> {
    let port = value
        .strip_prefix("http://localhost:")
        .or_else(|| value.strip_prefix("http://127.0.0.1:"));
    let allowed = port.is_some_and(|port| {
        !port.is_empty()
            && port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|port| port != 0)
    });
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "{ENDPOINT_VARIABLE} MUST be http://localhost:<port> or http://127.0.0.1:<port>, so \
             that no test can reach AWS; the value given is refused"
        ))
    }
}

/// The endpoint, or a panic when it is not a local one.
///
/// # Panics
///
/// When [`check_endpoint`] refuses `value`.
pub(crate) fn require_endpoint(value: &str) -> &str {
    if let Err(why) = check_endpoint(value) {
        panic!("{why}");
    }
    value
}

/// A test's name from the type name of a function inside it: its path, without the crate's name
/// and without the marker function.
pub(crate) fn test_name(marker: &str) -> &str {
    let path = marker.strip_suffix("::marker").unwrap_or(marker);
    path.split_once("::").map_or(path, |(_, rest)| rest)
}

/// Writes one line to stderr in one call, past the test harness's output capture, so that a skip
/// is shown even when the test passes.
fn say(line: &str) {
    let mut text = line.to_owned();
    text.push('\n');
    // Nothing more can be done about a stderr that cannot be written.
    let _ = std::io::stderr().write_all(text.as_bytes());
}

/// Whether the tests run under CI, which sets `CI`.
fn under_ci() -> bool {
    std::env::var_os("CI").is_some_and(|value| !value.is_empty())
}

/// A multi-thread runtime, a client of `DynamoDB` Local and the tables a test made, which are
/// deleted when the harness is dropped.
pub(crate) struct Harness {
    runtime: Runtime,
    client: Client,
    tables: Mutex<Vec<String>>,
}

impl Harness {
    /// The harness for the test named `test`, or `None`, after saying so, when the endpoint's
    /// variable is not set.
    ///
    /// # Panics
    ///
    /// When the variable is not set under CI, or is set to anything but a local endpoint.
    pub(crate) fn start(test: &str) -> Option<Self> {
        match std::env::var(ENDPOINT_VARIABLE) {
            Ok(endpoint) => Some(Self::connect(require_endpoint(&endpoint))),
            Err(std::env::VarError::NotPresent) => {
                assert!(
                    !under_ci(),
                    "{ENDPOINT_VARIABLE} is not set under CI: the DynamoDB Local service \
                     container is broken or not wired in, and {test} cannot run"
                );
                say(&format!("{SKIPPED} ({test})"));
                None
            }
            Err(std::env::VarError::NotUnicode(_)) => {
                panic!("{ENDPOINT_VARIABLE} is not text")
            }
        }
    }

    /// A harness for an endpoint already checked.
    fn connect(endpoint: &str) -> Self {
        let config = Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-2"))
            .credentials_provider(Credentials::new(
                "dummy",
                "dummy",
                None,
                None,
                "dynamodb-local",
            ))
            .endpoint_url(endpoint)
            .build();
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("The test's runtime builds");
        Self {
            runtime,
            client: Client::from_conf(config),
            tables: Mutex::new(Vec::new()),
        }
    }

    /// The runtime's handle, which a store runs its futures on.
    pub(crate) fn handle(&self) -> Handle {
        self.runtime.handle().clone()
    }

    /// A store over a new, empty table of its own, which is deleted with the harness.
    ///
    /// # Panics
    ///
    /// When the table cannot be made.
    pub(crate) fn store(&self) -> DynamoStore {
        let (store, _) = self.store_and_table();
        store
    }

    /// A store over a new, empty table of its own, and the table's name.
    ///
    /// # Panics
    ///
    /// When the table cannot be made.
    pub(crate) fn store_and_table(&self) -> (DynamoStore, String) {
        let table = format!(
            "itinerarywatch-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos()),
            TABLES_MADE.fetch_add(1, Ordering::Relaxed),
        );
        self.tables
            .lock()
            .expect("The table list is not poisoned")
            .push(table.clone());
        self.runtime
            .block_on(create_table(&self.client, &table))
            .unwrap_or_else(|why| panic!("Table {table} is not made: {why}"));
        (
            DynamoStore::new(self.client.clone(), table.clone(), self.handle()),
            table,
        )
    }

    /// Another store over a table `store_and_table` made, through the same client, so that two
    /// stores, as two Lambda invocations, can write one table at once.
    pub(crate) fn store_over(&self, table: &str) -> DynamoStore {
        DynamoStore::new(self.client.clone(), table, self.handle())
    }

    /// Puts one item into the table behind the store's back, as Terry's `put-item` does.
    ///
    /// # Panics
    ///
    /// When the item cannot be put.
    pub(crate) fn put_item(
        &self,
        table: &str,
        item: std::collections::HashMap<String, AttributeValue>,
    ) {
        self.runtime
            .block_on(
                self.client
                    .put_item()
                    .table_name(table)
                    .set_item(Some(item))
                    .send(),
            )
            .unwrap_or_else(|why| panic!("The item is not put: {}", DisplayErrorContext(&why)));
    }

    /// Every item of the table, read consistently, as its `pk` and `sk`, sorted.
    ///
    /// # Panics
    ///
    /// When the table cannot be scanned, or an item has no string key.
    pub(crate) fn keys(&self, table: &str) -> Vec<(String, String)> {
        let mut keys: Vec<(String, String)> = self
            .scan(table)
            .iter()
            .map(|item| (text(item.get("pk")), text(item.get("sk"))))
            .collect();
        keys.sort();
        keys
    }

    /// Every item of the table, read consistently, page after page.
    ///
    /// # Panics
    ///
    /// When the table cannot be scanned.
    pub(crate) fn scan(
        &self,
        table: &str,
    ) -> Vec<std::collections::HashMap<String, AttributeValue>> {
        self.runtime.block_on(async {
            let mut items = Vec::new();
            let mut start = None;
            loop {
                let page = self
                    .client
                    .scan()
                    .table_name(table)
                    .consistent_read(true)
                    .set_exclusive_start_key(start)
                    .send()
                    .await
                    .unwrap_or_else(|why| {
                        panic!("The table is not scanned: {}", DisplayErrorContext(&why))
                    });
                items.extend(page.items().iter().cloned());
                start = page.last_evaluated_key().cloned();
                if start.is_none() {
                    break;
                }
            }
            items
        })
    }

    /// Whether one `Query` of the partition, with no limit, comes back with a page's end marker:
    /// the partition holds more than one page of `DynamoDB`'s 1 MB limit.
    ///
    /// # Panics
    ///
    /// When the partition cannot be queried.
    pub(crate) fn spans_pages(&self, table: &str, pk: &str) -> bool {
        self.runtime.block_on(async {
            let page = self
                .client
                .query()
                .table_name(table)
                .consistent_read(true)
                .key_condition_expression("pk = :pk")
                .expression_attribute_values(":pk", AttributeValue::S(pk.to_owned()))
                .send()
                .await
                .unwrap_or_else(|why| {
                    panic!(
                        "The partition is not queried: {}",
                        DisplayErrorContext(&why)
                    )
                });
            page.last_evaluated_key().is_some()
        })
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let tables = match self.tables.get_mut() {
            Ok(tables) => std::mem::take(tables),
            Err(poisoned) => std::mem::take(poisoned.into_inner()),
        };
        for table in tables {
            // A table that cannot be deleted is left to DynamoDB Local, which is thrown away.
            let _ = self
                .runtime
                .block_on(self.client.delete_table().table_name(table).send());
        }
    }
}

/// A string attribute's text; a missing or other attribute is a mistake in the table.
fn text(value: Option<&AttributeValue>) -> String {
    value
        .and_then(|value| value.as_s().ok())
        .cloned()
        .expect("The item's key attribute is a string")
}

/// Makes the table: string keys `pk` and `sk`, on demand, as the application stack makes it.
async fn create_table(client: &Client, table: &str) -> Result<(), String> {
    let attribute = |name: &str| {
        AttributeDefinition::builder()
            .attribute_name(name)
            .attribute_type(ScalarAttributeType::S)
            .build()
            .expect("The attribute definition is whole")
    };
    let key = |name: &str, key_type: KeyType| {
        KeySchemaElement::builder()
            .attribute_name(name)
            .key_type(key_type)
            .build()
            .expect("The key schema element is whole")
    };
    client
        .create_table()
        .table_name(table)
        .attribute_definitions(attribute("pk"))
        .attribute_definitions(attribute("sk"))
        .key_schema(key("pk", KeyType::Hash))
        .key_schema(key("sk", KeyType::Range))
        .billing_mode(BillingMode::PayPerRequest)
        .send()
        .await
        .map(|_| ())
        .map_err(|why| DisplayErrorContext(&why).to_string())
}
