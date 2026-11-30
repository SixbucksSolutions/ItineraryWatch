//! The adapter interface (D11): one cruise line's search URL in, and every sailing of the search
//! or a failure with its D9 reason out, over a blocking [`Fetch`] seam (D50).

use std::fmt;

use report::{CruiseLine, FailureReason};

use crate::Sailing;

/// A request an adapter makes: the `http` crate's type, body as bytes.
pub type HttpRequest = http::Request<Vec<u8>>;

/// A response an adapter reads: the `http` crate's type, body as bytes.
pub type HttpResponse = http::Response<Vec<u8>>;

/// Makes exactly one HTTP request: no redirect followed, no retry, no cookie kept, no proxy.
pub trait Fetch {
    /// Makes the one request.
    ///
    /// # Errors
    ///
    /// A [`FetchError`] when no response came back: DNS, TLS, a reset or a timeout.
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError>;
}

/// Why no response came back. Its text is for a person, and MUST NOT hold a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchError(pub String);

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FetchError {}

/// A failed read (D9): its reason, and a sentence for a person that MUST NOT hold a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Why the read failed.
    pub reason: FailureReason,
    /// One sentence on what was seen, for a person. It MUST start with a capital.
    pub detail: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.detail, self.reason)
    }
}

/// Why an adapter returned no sailings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The URL is not a search this adapter can read: the caller's mistake, not a failed read.
    /// Nothing was fetched. Its text is a sentence for a person.
    NotASearch(String),
    /// The read failed, with its D9 reason. An adapter MUST return this, never an empty or partial
    /// list in its place.
    Failed(Failure),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotASearch(sentence) => f.write_str(sentence),
            Self::Failed(failure) => failure.fmt(f),
        }
    }
}

impl std::error::Error for ReadError {}

/// One cruise line's adapter (D11): one search URL in, every sailing of the search or a failure
/// out. Adding a cruise line MUST need only a new adapter.
pub trait Adapter {
    /// The line this adapter reads.
    fn cruise_line(&self) -> CruiseLine;

    /// Reads every sailing of one search, through `fetch`, one request after another.
    ///
    /// `Ok` MUST hold every sailing of the search. It MAY be empty only when the line itself said
    /// the search has no results (D9).
    ///
    /// # Errors
    ///
    /// [`ReadError::NotASearch`] when `search_url` is not a search this adapter can read, before
    /// anything is fetched, and [`ReadError::Failed`] with its D9 reason when the read fails or
    /// would be partial.
    fn read(&self, search_url: &str, fetch: &dyn Fetch) -> Result<Vec<Sailing>, ReadError>;

    /// The search's canonical form: text that two URLs share exactly when the adapter reads them
    /// as the same search, such as one with tracking parameters and one without. Its hash is the
    /// search's id (E0.4-T02-S02), so its text for a given search MUST NOT change once ids are
    /// stored. **It MUST start with a prefix that is this line's alone, such as `celebrity:`**, so
    /// that no two lines' searches share a form, and so an id and a history.
    ///
    /// # Errors
    ///
    /// [`ReadError::NotASearch`] exactly when [`Adapter::read`] would refuse the URL, and never
    /// [`ReadError::Failed`]. Nothing is fetched.
    fn canonical_search(&self, search_url: &str) -> Result<String, ReadError>;
}
