//! The fake transport and the helpers every Norwegian reader test shares.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use norwegian::{Fetch, FetchError, HttpRequest, HttpResponse};
use serde_json::Value;

/// The search the fixtures were recorded for.
pub(crate) const SEARCH_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// The first three itineraries' codes in the recorded search, in order.
pub(crate) const FIRST: &str = "PEARL12PHLPHISLUBGIANUSJUPOPPHL";
pub(crate) const SECOND: &str = "PEARL12PHLPHIBGISLUANUSJUPOPPHL";
pub(crate) const THIRD: &str = "DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX";

/// 2026-11-29T15:54:07Z.
pub(crate) const FETCHED_AT_SECONDS: u64 = 1_795_967_647;
pub(crate) const FETCHED_AT_TEXT: &str = "2026-11-29T15:54:07Z";

pub(crate) fn fetched_at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(FETCHED_AT_SECONDS)
}

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/norwegian")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read fixture {name}: {error}"))
}

pub(crate) fn fixture_json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name))
        .unwrap_or_else(|error| panic!("Fixture {name} is not JSON: {error}"))
}

/// What the fake serves for one request.
#[derive(Clone)]
pub(crate) enum Reply {
    Response {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Error(String),
}

impl Reply {
    /// The status and headers of a `.meta.json` fixture, with the given body.
    pub(crate) fn with_meta(meta_file: &str, body: Vec<u8>) -> Self {
        let meta = fixture_json(meta_file);
        let status = u16::try_from(meta["status"].as_u64().expect("Meta has a status"))
            .expect("The status fits");
        let headers = meta["headers"]
            .as_object()
            .expect("Meta has headers")
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().expect("A text").to_owned()))
            .collect();
        Self::Response {
            status,
            headers,
            body,
        }
    }

    /// A fixture's own bytes, with the recorded search's status and headers.
    pub(crate) fn recorded_search_with(body_file: &str) -> Self {
        Self::with_meta("recorded-search.meta.json", fixture(body_file))
    }

    /// A built JSON value, with the recorded search's status and headers.
    pub(crate) fn search_json(value: &Value) -> Self {
        Self::with_meta(
            "recorded-search.meta.json",
            serde_json::to_vec(value).expect("Serialises"),
        )
    }

    /// A fixture's own bytes, with the recorded sailings' status and headers.
    pub(crate) fn recorded_sailings_with(body_file: &str) -> Self {
        Self::with_meta("recorded-sailings.meta.json", fixture(body_file))
    }

    /// A built JSON value, with the recorded sailings' status and headers.
    pub(crate) fn sailings_json(value: &Value) -> Self {
        Self::with_meta(
            "recorded-sailings.meta.json",
            serde_json::to_vec(value).expect("Serialises"),
        )
    }

    /// A response that is not from a fixture's meta: a status, a content type and a body.
    pub(crate) fn raw(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self::Response {
            status,
            headers: vec![("content-type".to_owned(), content_type.to_owned())],
            body,
        }
    }

    pub(crate) fn error() -> Self {
        Self::Error("The connection was reset".to_owned())
    }

    /// Sets a header, replacing any with the same name.
    pub(crate) fn with_header(mut self, name: &str, value: &str) -> Self {
        if let Self::Response { headers, .. } = &mut self {
            headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
            headers.push((name.to_owned(), value.to_owned()));
        }
        self
    }

    pub(crate) fn without_header(mut self, name: &str) -> Self {
        if let Self::Response { headers, .. } = &mut self {
            headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
        }
        self
    }

    fn respond(&self) -> Result<HttpResponse, FetchError> {
        match self {
            Self::Error(text) => Err(FetchError(text.clone())),
            Self::Response {
                status,
                headers,
                body,
            } => {
                let mut builder = http::Response::builder().status(*status);
                for (name, value) in headers {
                    builder = builder.header(name, value);
                }
                Ok(builder.body(body.clone()).expect("A valid response"))
            }
        }
    }
}

/// A `Fetch` that serves by URL path and records every request it is given.
pub(crate) struct FakeFetch {
    search: Reply,
    sailings: HashMap<String, Reply>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeFetch {
    /// The recorded search, and the recorded or constructed sailings of its first three
    /// itineraries.
    pub(crate) fn recorded() -> Self {
        let sailings = [
            (
                FIRST,
                "recorded-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json",
            ),
            (
                SECOND,
                "constructed-sailings-PEARL12PHLPHIBGISLUANUSJUPOPPHL.json",
            ),
            (
                THIRD,
                "constructed-sailings-DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX.json",
            ),
        ]
        .into_iter()
        .map(|(code, file)| (code.to_owned(), Reply::recorded_sailings_with(file)))
        .collect();
        Self {
            search: Reply::recorded_search_with("recorded-search.json"),
            sailings,
            requests: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn search(mut self, reply: Reply) -> Self {
        self.search = reply;
        self
    }

    pub(crate) fn sailings(mut self, code: &str, reply: Reply) -> Self {
        self.sailings.insert(code.to_owned(), reply);
        self
    }

    /// Every request the reader made, in order.
    pub(crate) fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().expect("Not poisoned").clone()
    }

    /// The requests the reader made to the sailings API, in order.
    pub(crate) fn sailings_requests(&self) -> Vec<HttpRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.uri().path().starts_with(SAILINGS_PREFIX))
            .collect()
    }
}

const SAILINGS_PREFIX: &str = "/api/vacations/sailings/";
const SEARCH_PATH: &str = "/api/v2/vacations/search";

impl Fetch for FakeFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let path = request.uri().path().to_owned();
        let host = request.uri().host().map(str::to_owned);
        self.requests.lock().expect("Not poisoned").push(request);
        assert_eq!(
            host.as_deref(),
            Some("www.ncl.com"),
            "A request went to another host"
        );
        if path == SEARCH_PATH {
            self.search.respond()
        } else if let Some(code) = path.strip_prefix(SAILINGS_PREFIX) {
            self.sailings
                .get(code)
                .unwrap_or_else(|| panic!("An unexpected sailings request for {code}"))
                .respond()
        } else {
            panic!("An unexpected request to {path}");
        }
    }
}

/// A request's query parameters, percent-decoded, in the order sent.
pub(crate) fn query(request: &HttpRequest) -> Vec<(String, String)> {
    request
        .uri()
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(name), percent_decode(value))
        })
        .collect()
}

/// The values of one query parameter.
pub(crate) fn params(request: &HttpRequest, name: &str) -> Vec<String> {
    query(request)
        .into_iter()
        .filter(|(existing, _)| existing == name)
        .map(|(_, value)| value)
        .collect()
}

/// The one value of one query parameter, or `None` when it is absent.
pub(crate) fn param(request: &HttpRequest, name: &str) -> Option<String> {
    let mut values = params(request, name);
    assert!(values.len() <= 1, "The parameter {name} is sent twice");
    values.pop()
}

/// The values of one header, as text.
pub(crate) fn header_values(request: &HttpRequest, name: &str) -> Vec<String> {
    request
        .headers()
        .get_all(name)
        .iter()
        .map(|value| value.to_str().expect("A text header").to_owned())
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    decoded.push(byte);
                    index += 3;
                    continue;
                }
                decoded.push(b'%');
            }
            b'+' => decoded.push(b' '),
            other => decoded.push(other),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The recorded search, parsed, to change one thing in.
pub(crate) fn recorded_search() -> Value {
    fixture_json("recorded-search.json")
}

/// Marks exactly the given options of a filter as selected, and the others as not.
pub(crate) fn select_options(search: &mut Value, filter: &str, selected: &[&str]) {
    let options = search["filters"][filter]["options"]
        .as_array_mut()
        .expect("The filter has options");
    for option in options {
        let code = option["code"]
            .as_str()
            .expect("An option has a code")
            .to_owned();
        option["isSelected"] = Value::Bool(selected.contains(&code.as_str()));
    }
}
