//! The check routine (E0.4-T02-S02): one check of one search, for one UTC day, read through its
//! cruise line's [`sailing::Adapter`] and recorded in the history by [`history::record_check`].
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A search is known by its id, [`search_id`]: the SHA-256 of its canonical form**, which its
//!   adapter gives ([`sailing::Adapter::canonical_search`]). Two URLs the adapter reads as one
//!   search share one id, and so one history (`docs/history-table.md`).
//! - **A check MUST be refused before any request when its day is already checked, or is not after
//!   the search's last successful check** ([`CheckError::AlreadyChecked`],
//!   [`CheckError::NotAfterLastSuccess`]): a check that would be refused costs Celebrity nothing.
//! - **A read that fails is a check, not an error** (D9): it is recorded with its reason, and the
//!   last successful check stays the one the next is compared with.
//! - **The routine reads no clock of its own**: the day comes in as input, and the instant the read
//!   starts from a [`Clock`].
//!
//! The crate makes no request of its own: every request is the adapter's, through the
//! [`sailing::Fetch`] it is given.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use history::{
    Change, Check, CheckRecord, CheckResult, CompareError, Outcome, RecordError, SearchId, Store,
    UtcSeconds, record_check,
};
use sailing::{Adapter, Date, Fetch, FetchError, HttpRequest, HttpResponse, ReadError, Sailing};
use sha2::{Digest, Sha256};

/// The search's id (`docs/history-table.md`): the SHA-256 of its canonical form's UTF-8 bytes,
/// written as 64 lowercase hexadecimal digits. It holds no `#`.
#[must_use]
pub fn search_id(canonical: &str) -> SearchId {
    let digest = Sha256::digest(canonical.as_bytes());
    let mut text = String::with_capacity(64);
    for byte in digest {
        write!(text, "{byte:02x}").unwrap_or_else(|_| unreachable!("Writing to a String succeeds"));
    }
    SearchId::new(text).unwrap_or_else(|_| unreachable!("Hexadecimal digits are never empty or #"))
}

/// Tells the routine the time. The routine reads no clock of its own.
pub trait Clock {
    /// The instant now.
    fn now(&self) -> UtcSeconds;
}

impl<F: Fn() -> UtcSeconds> Clock for F {
    fn now(&self) -> UtcSeconds {
        self()
    }
}

/// The system's clock, for the Lambda function (E0.4-T03-S01).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    /// Whole seconds since the Unix epoch, rounded down; an instant before the epoch, which a
    /// working clock never gives, is negative.
    fn now(&self) -> UtcSeconds {
        let seconds = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since) => i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
            Err(before) => {
                let before = before.duration();
                let whole = i64::try_from(before.as_secs()).unwrap_or(i64::MAX);
                if before.subsec_nanos() == 0 {
                    -whole
                } else {
                    -whole - 1
                }
            }
        };
        UtcSeconds(seconds)
    }
}

/// What one check stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// The search's id, [`search_id`] of `canonical`.
    pub search: SearchId,
    /// The search's canonical form, as its adapter gives it.
    pub canonical: String,
    /// The check as stored: its day, `read_at`, requests and result.
    pub record: CheckRecord,
    /// The changes the check reported: none for a baseline or a failed check.
    pub changes: Vec<Change>,
}

/// Why a check stored nothing, or did not finish.
#[derive(Debug)]
pub enum CheckError<E> {
    /// The URL is not a search the adapter can read. Nothing was fetched or stored.
    NotASearch(String),
    /// The search already has a check for the day. Nothing was fetched or stored, unless the
    /// conditional write of the check found it: then the check's other writes were stored, as
    /// [`history::RecordError::AlreadyChecked`] says.
    AlreadyChecked {
        /// The day.
        day: Date,
    },
    /// The day is not after the search's last successful check. Nothing was fetched or stored.
    NotAfterLastSuccess {
        /// The check's day.
        day: Date,
        /// The day of the search's last successful check.
        last_success: Date,
    },
    /// The store failed; [`history::RecordError::Store`]'s meaning. Writes before the failure MAY
    /// be stored, and the next check finishes them.
    Store(E),
    /// The store's history is inconsistent; [`history::RecordError::Inconsistent`]'s meaning.
    /// Nothing was written.
    Inconsistent(CompareError),
}

impl<E: fmt::Display> fmt::Display for CheckError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotASearch(sentence) => {
                write!(
                    f,
                    "The URL is not a search ItineraryWatch can read: {sentence}"
                )
            }
            Self::AlreadyChecked { day } => write!(f, "The search was already checked on {day}"),
            Self::NotAfterLastSuccess { day, last_success } => write!(
                f,
                "The check's day, {day}, is not after the last successful check's, {last_success}"
            ),
            Self::Store(error) => write!(f, "The store failed: {error}"),
            Self::Inconsistent(error) => write!(f, "The store's history is inconsistent: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for CheckError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::Inconsistent(error) => Some(error),
            Self::NotASearch(_)
            | Self::AlreadyChecked { .. }
            | Self::NotAfterLastSuccess { .. } => None,
        }
    }
}

impl<E> From<RecordError<E>> for CheckError<E> {
    fn from(error: RecordError<E>) -> Self {
        match error {
            RecordError::AlreadyChecked { day } => Self::AlreadyChecked { day },
            RecordError::NotAfterLastSuccess { day, last_success } => {
                Self::NotAfterLastSuccess { day, last_success }
            }
            RecordError::Store(error) => Self::Store(error),
            RecordError::Inconsistent(error) => Self::Inconsistent(error),
        }
    }
}

/// A [`Fetch`] that counts the requests it passes on.
struct Counting<'a> {
    /// The fetch every request goes to.
    inner: &'a dyn Fetch,
    /// How many requests it was given.
    calls: Cell<u32>,
}

impl Fetch for Counting<'_> {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.set(self.calls.get().saturating_add(1));
        self.inner.fetch(request)
    }
}

/// One check of one search for the UTC day `day`: its canonical form and id; refused, before any
/// request, when the day is already checked or is not after the last successful check; otherwise
/// one read through `adapter` and `fetch`, its requests counted and `read_at` taken from `clock`
/// as the read starts, then [`history::record_check`].
///
/// # Errors
///
/// [`CheckError::NotASearch`] when the adapter refuses the URL, before anything is fetched or
/// stored; [`CheckError::AlreadyChecked`] when the search has a check for `day`, and
/// [`CheckError::NotAfterLastSuccess`] when `day` is not after its last successful check, each
/// before anything is fetched or stored; and, from [`history::record_check`],
/// [`CheckError::AlreadyChecked`] when the conditional write of the check finds one,
/// [`CheckError::Inconsistent`] and [`CheckError::Store`]. A failed read is not an error: it is
/// recorded, and returned in [`Checked::record`].
pub fn check_search<S: Store>(
    store: &mut S,
    adapter: &dyn Adapter,
    search_url: &str,
    fetch: &dyn Fetch,
    day: Date,
    clock: &dyn Clock,
) -> Result<Checked, CheckError<S::Error>> {
    let canonical = adapter.canonical_search(search_url).map_err(not_a_search)?;
    let search = search_id(&canonical);

    if store
        .check(&search, day)
        .map_err(CheckError::Store)?
        .is_some()
    {
        return Err(CheckError::AlreadyChecked { day });
    }
    let state = store.search_state(&search).map_err(CheckError::Store)?;
    if let Some(last_success) = state.last_success
        && day <= last_success
    {
        return Err(CheckError::NotAfterLastSuccess { day, last_success });
    }

    let counting = Counting {
        inner: fetch,
        calls: Cell::new(0),
    };
    let read_at = clock.now();
    let outcome = match adapter.read(search_url, &counting) {
        Ok(sailings) => Outcome::Read(sailings),
        Err(ReadError::Failed(failure)) => Outcome::Failed(failure),
        Err(ReadError::NotASearch(sentence)) => return Err(CheckError::NotASearch(sentence)),
    };
    let check = Check {
        day,
        read_at,
        requests: counting.calls.get(),
        outcome,
    };
    let changes = record_check(store, &search, &check)?;
    Ok(Checked {
        search,
        canonical,
        record: stored(&check),
        changes,
    })
}

/// A refusal of the URL as [`CheckError::NotASearch`]. An adapter never fails
/// [`Adapter::canonical_search`] otherwise; were one to, its sentence is kept the same way.
fn not_a_search<E>(error: ReadError) -> CheckError<E> {
    match error {
        ReadError::NotASearch(sentence) => CheckError::NotASearch(sentence),
        ReadError::Failed(failure) => CheckError::NotASearch(failure.detail),
    }
}

/// The check as [`history::record_check`] stores it: a read counts its sailings by key, as the
/// comparison does.
fn stored(check: &Check) -> CheckRecord {
    let result = match &check.outcome {
        Outcome::Read(sailings) => {
            let keys: BTreeSet<_> = sailings.iter().map(Sailing::key).collect();
            CheckResult::Read {
                sailings: u32::try_from(keys.len()).unwrap_or(u32::MAX),
            }
        }
        Outcome::Failed(failure) => CheckResult::Failed(failure.clone()),
    };
    CheckRecord {
        day: check.day,
        read_at: check.read_at,
        requests: check.requests,
        result,
    }
}
