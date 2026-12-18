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
//! - **The day's searches come from the watches** (E0.7-T01-S04, D104): [`days_searches`] gives
//!   every distinct search they hold, by id; [`claim_attempt`] claims a search's attempt before
//!   its read, once a UTC day; and [`all_checked`] says when the day's last search is done.
//! - **A URL's adapter and id are mapped in one place**: [`adapter_of`] and [`line_search_id`].
//!
//! The crate makes no request of its own: every request is the adapter's, through the
//! [`sailing::Fetch`] it is given.

use std::cell::Cell;
use std::fmt;
use std::fmt::Write as _;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use history::{
    Change, Check, CheckRecord, CompareError, Outcome, RecordError, SailingIdStore, SearchId,
    UtcSeconds, check_record, record_check,
};
use sailing::{Adapter, Date, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
use sha2::{Digest, Sha256};

mod day;
mod lines;

pub use day::{
    DaySearch, DaysSearches, RefusedSearch, all_checked, claim_attempt, days_searches,
    days_searches_of,
};
pub use lines::{adapter_of, line_name, line_search_id};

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

    /// A reading of a monotonic clock, the time since an origin of the clock's own, or `None`
    /// when the clock cannot time a read (E0.9-T02-S03, D147, 5). **A later reading MUST NOT be
    /// less than an earlier one.** [`check_search`] times its read as the difference of two
    /// readings, and stores that as the check's `elapsed_ms`; with `None` the check holds none.
    /// The default is `None`, so that a clock made of a closure, as the tests and the rehearsal
    /// use, leaves a check with no time; [`SystemClock`] gives the real one, and a test MAY
    /// implement this for its own clock.
    fn monotonic(&self) -> Option<Duration> {
        None
    }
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
    /// The time since the process first asked, from [`std::time::Instant`].
    fn monotonic(&self) -> Option<Duration> {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        Some(ORIGIN.get_or_init(Instant::now).elapsed())
    }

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
    /// The check as stored: its day, `read_at`, requests and result, built by
    /// [`history::check_record`], the same function that builds the record the store is given.
    pub record: CheckRecord,
    /// The changes the check reported: none for a baseline or a failed check.
    pub changes: Vec<Change>,
}

/// Why a check stored nothing, or did not finish.
#[derive(Debug)]
pub enum CheckError<E> {
    /// The URL is not a search the adapter can read. Nothing was fetched or stored. Its text is
    /// the adapter's sentence for a person.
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
            Self::NotASearch(sentence) => f.write_str(sentence),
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
/// one read through `adapter` and `fetch`, its requests counted, `read_at` taken from `clock`
/// as the read starts and the read's time in whole milliseconds, from [`Clock::monotonic`], kept
/// as the check's `elapsed_ms` whether the read gave sailings or failed (E0.9-T02-S03), then
/// [`history::record_check`], which makes the id of each sailing the read lists that has none
/// (E0.8-T06-S01).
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
pub fn check_search<S: SailingIdStore>(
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
    let started = clock.monotonic();
    let outcome = match adapter.read(search_url, &counting) {
        Ok(sailings) => Outcome::Read(sailings),
        Err(ReadError::Failed(failure)) => Outcome::Failed(failure),
        Err(ReadError::NotASearch(sentence)) => return Err(CheckError::NotASearch(sentence)),
    };
    let elapsed_ms = started
        .zip(clock.monotonic())
        .map(|(started, ended)| elapsed_ms(started, ended));
    let check = Check {
        day,
        read_at,
        requests: counting.calls.get(),
        elapsed_ms,
        outcome,
    };
    let changes = record_check(store, &search, &check)?;
    Ok(Checked {
        search,
        canonical,
        record: check_record(&check),
        changes,
    })
}

/// The whole milliseconds from `started` to `ended`, rounded down: zero when a clock that MUST NOT
/// has gone back, and the most a `u64` holds when it is more than that.
fn elapsed_ms(started: Duration, ended: Duration) -> u64 {
    u64::try_from(ended.saturating_sub(started).as_millis()).unwrap_or(u64::MAX)
}

/// A refusal of the URL as [`CheckError::NotASearch`]. An adapter never fails
/// [`Adapter::canonical_search`] otherwise; were one to, its sentence is kept the same way.
fn not_a_search<E>(error: ReadError) -> CheckError<E> {
    match error {
        ReadError::NotASearch(sentence) => CheckError::NotASearch(sentence),
        ReadError::Failed(failure) => CheckError::NotASearch(failure.detail),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use history::{MemoryError, SearchId, UtcSeconds};
    use sailing::{Date, Fetch, FetchError, HttpRequest, HttpResponse};

    use super::{CheckError, Clock, Counting, SystemClock, search_id};

    #[test]
    fn the_id_is_the_sha256_of_the_canonical_form_in_lowercase_hex() {
        // FIPS 180-2's test vectors.
        assert_eq!(
            search_id(""),
            SearchId::new("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
                .expect("An id")
        );
        assert_eq!(
            search_id("abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_id_hashes_the_utf8_bytes() {
        // "é" is `c3 a9` in UTF-8; Latin-1's one byte `e9` hashes to `de2e331d...`.
        assert_eq!(
            search_id("é").as_str(),
            "4a99557e4033c3539de2eb65472017cad5f9557f7a0625a09f1c3f6e2ba69c4c"
        );
    }

    #[test]
    fn terrys_search_has_the_id_docs_history_table_md_gives() {
        assert_eq!(
            search_id(
                "celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI"
            )
            .as_str(),
            "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4"
        );
    }

    #[test]
    fn a_closure_is_a_clock() {
        let clock = || UtcSeconds(1_800_000_000);
        assert_eq!(Clock::now(&clock), UtcSeconds(1_800_000_000));
    }

    #[test]
    fn the_system_clock_is_after_this_code_was_written() {
        // 2026-11-30T00:00:00Z.
        assert!(SystemClock.now() >= UtcSeconds(1_795_996_800));
    }

    struct Answering;

    impl Fetch for Answering {
        fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
            Err(FetchError("No network in a unit test".to_owned()))
        }
    }

    #[test]
    fn the_counting_fetch_counts_each_call_and_passes_it_on() {
        let counting = Counting {
            inner: &Answering,
            calls: Cell::new(0),
        };
        for _ in 0..3 {
            let request = http_request();
            assert!(counting.fetch(request).is_err());
        }
        assert_eq!(counting.calls.get(), 3);
    }

    fn http_request() -> HttpRequest {
        HttpRequest::new(Vec::new())
    }

    #[test]
    fn each_error_is_a_sentence_for_a_person() {
        let day = Date::new(2026, 12, 2).expect("A real date");
        let last_success = Date::new(2026, 12, 3).expect("A real date");
        let errors: Vec<CheckError<MemoryError>> = vec![
            CheckError::NotASearch("The search URL is not on www.celebritycruises.com.".to_owned()),
            CheckError::AlreadyChecked { day },
            CheckError::NotAfterLastSuccess { day, last_success },
            CheckError::Store(MemoryError::CutOff),
        ];
        let texts: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            texts,
            [
                "The search URL is not on www.celebritycruises.com.",
                "The search was already checked on 2026-12-02",
                "The check's day, 2026-12-02, is not after the last successful check's, 2026-12-03",
                &format!("The store failed: {}", MemoryError::CutOff),
            ]
        );
    }
}
