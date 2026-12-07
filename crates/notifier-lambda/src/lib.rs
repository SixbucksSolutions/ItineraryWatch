//! The notifier Lambda function's logic (E0.6-T02-S01, E0.7-T03-S02; D6, D7, D9, D67, D92, D96,
//! D99, D103, D104): each watch's daily summary to its owner, or to a v0.6 watch's recipients, the
//! owner's alert, and the day's decisions recorded, from the history, the watches and the users in
//! one table, through a [`Mailer`].
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! [`notify`] joins the `summary`, `alert` and `watch` crates and the history behind one handler.
//! It is synchronous: the binary runs it inside `tokio::task::spawn_blocking` (D50), with
//! `store::DynamoStore` and [`SesMailer`], whose methods MUST be called from outside the runtime's
//! async context. Its tests run it over `history::MemoryStore`, `watch::MemoryWatchStore`,
//! `account::MemoryAccountStore` and a fake [`Mailer`], with no email sent and no AWS reached.
//!
//! # The payload
//!
//! **It MUST be exactly `{}` or `{"rehearsal": n}`, `n` a whole number from 1 to 4, and nothing
//! else** ([`mode`]); any other payload is refused before anything is read or sent ([`Refused`]).
//!
//! - **`{}` is the day's run** ([`Mode::Day`]): the UTC day the clock reads as the invocation
//!   starts (`checker_lambda::utc_day`); **the day's searches, every distinct search the watches
//!   hold, read from the data table's watches** ([`days_run`], `checker::days_searches`, since
//!   E0.7-T02-S02, D104), whose name is `ITINERARYWATCH_TABLE`; and every watch, and the owner,
//!   from that table. **`ITINERARYWATCH_SEARCHES` is no longer required, and is ignored if set.**
//!   A search's `index` in the answer is its place among the day's searches, in the order of its
//!   id. **A day's run that cannot read the watches at all is refused** ([`Refused::Watches`]),
//!   before any claim or send, since it could not know the day's searches.
//! - **`{"rehearsal": n}` is a rehearsal of step `n`** ([`Mode::Rehearsal`]): it reads
//!   `itinerarywatch-rehearsal` (`rehearsal_lambda::REHEARSAL_TABLE`), fixed in code, for the
//!   step's day (`Step::day`), and decides **one watch fixed in code** ([`rehearsal_watch`]),
//!   [`REHEARSAL_WATCH_ID`], holding `REHEARSAL_CELEBRITY_URL` and `REHEARSAL_NORWEGIAN_URL`,
//!   **whose one recipient is the owner**, read from the data table (`ITINERARYWATCH_TABLE`). Its
//!   searches are the rehearsal's two ([`rehearsal_searches`]). **Every subject it sends starts
//!   with [`REHEARSAL_PREFIX`].** Its claims, the owner's day and its alert states are kept in the
//!   rehearsal's table, which the rehearsal's step 1 empties, so a rehearsal MAY be run again.
//!
//! # Each watch, on its own (D96, D99)
//!
//! **A watch is decided on its own: an unreadable item, a store error, a summary that cannot be
//! made or a failed send for one watch MUST NOT stop any other**, and the answer names the one that
//! failed by its position and, where it has one, its id. For each watch, in the order of its id:
//!
//! 1. **Whom the watch emails is found** ([`recipients_of`]): **an owned watch's one recipient is
//!    its owner's user, read through `account::AccountStore::user` by the watch's `owner`, at the
//!    address in the user's item** (E0.7-T03-S02, D104), and no one else; **a v0.6 watch's
//!    recipients are the ones it holds, and no user item is read for it** (D110). **An owned
//!    watch whose user is not stored, or cannot be read, is an `error`, not claimed**, and the
//!    other watches go on.
//! 2. **Each of its searches is matched to one of the run's searches by its id** (D66): its URL is
//!    given its canonical form by its line's adapter, `CelebrityAdapter` or `NorwegianAdapter`,
//!    and `checker::search_id` of that is compared with each of the run's searches'. **A URL that
//!    matches none, or that its adapter refuses, is `NotConfigured`**, listed in a summary as not
//!    checked, so that it never fails silently (D96).
//! 3. **The day's check of each matched search is read** (`history::Store::check`), **none being
//!    `NoCheck`**, and, for a read, the day's changes (`Store::changes`, those of the day) and the
//!    records of the versions they name (`Store::version`). **A search with no check whose cruise
//!    line the settings pause is `Paused`, not `NoCheck`** (E0.9-T02-S03, D147, 5, D152): the
//!    summary lists it as "not checked today (checks of this cruise line are paused)". **One that
//!    was checked that day is decided from its check as usual**, since it was queued before the
//!    pause. **When the settings cannot be read** ([`notify`]'s `settings` is an `Err`), **the
//!    summaries are decided and sent exactly as before**: a search with no check is `NoCheck`.
//! 4. **`summary::summarize_with_links` makes the summary**, or none: **with the web origin
//!    (`ITINERARYWATCH_WEB_ORIGIN`, [`web_origin_from`]) each sailing's line is followed by its
//!    page's URL, `<origin>/sailings/<id>`**, in a day's run and a rehearsal's step alike, and
//!    **with none, no link** (E0.8-T01-S03). **Each id is read from the data table's id item**
//!    (`history::SailingIds::sailing_id`, one `GetItem` a sailing of the day's changes;
//!    E0.8-T06-S01, D141, D143), **for a rehearsal step too**, whose own table's ids no link MAY
//!    name (D141, 3). **A sailing with no id there gets no link, and the run warns**
//!    ([`WatchReport::unlinked`], which the binary logs as a count, with no sailing's details);
//!    **no id is ever made up** (D141, 4). **An id that cannot be read leaves that sailing
//!    unlinked too, and the summary MUST still be sent**: a link is optional, and a summary MUST
//!    NOT wait on one. It is counted apart ([`WatchReport::unread_ids`]), so that the binary's
//!    warning tells a read failure from a missing id.
//! 5. **The watch's day is claimed** (`WatchStore::claim_day`), a conditional write, before
//!    anything is sent. **A claim lost to an earlier run sends nothing**, and reports the stored
//!    result, or `no_result` where that run recorded none: **a claim with no result is reported,
//!    never sent again by itself.**
//! 6. **A summary is sent to each recipient in the watch's order**, through the [`Mailer`], a
//!    failed send not stopping the next; no summary sends nothing.
//! 7. **The result is recorded on the claim** (`WatchStore::record_result`): `sent` with each send
//!    by recipient position, SES's error text through `watch::SendResult::failed`, which hides
//!    every `@` word; **`send_failed` when a summary was tried and no send worked** (D103, D104),
//!    with the same sends; `quiet` when no search changed and every one was read; `failures_only`
//!    when no search changed and some search was not read (D7, D9). **A day with at least one
//!    send that worked is `sent`**, whatever became of the others.
//!
//! **Steps 1 to 4 only read, so a watch that cannot be decided is not claimed**, and a later run
//! the same day decides it once the cause is fixed.
//!
//! **An owned watch is decided exactly as a v0.6 watch is, with its owner's user as its one
//! recipient, position 1** (E0.7-T03-S02, D104). **The summary takes no time zone** (D99), so the
//! user's own is not read for it. The user is read in step 1, so that a user that is missing is
//! seen on a quiet day too, and an owned watch costs one `GetItem` more than a v0.6 watch, which
//! costs none.
//!
//! # The owner's alert, at most once a UTC day (D9, D96)
//!
//! **The order MUST be this one**, so that the owner's email goes at most once a UTC day and each
//! search's state converges on the day's decision:
//!
//! 1. **Each of the run's searches is decided, with no write**: its stored alert state
//!    (`WatchStore::alert_state`) and its check for the day go to `alert::decide`. A search whose
//!    state, check or decision cannot be read is an error in the answer, and the others go on.
//! 2. **The day's alerts are rendered as one email** (`alert::render`), in the owner's time zone
//!    (`alert::Zone::from_iana`); **a zone the database does not hold falls back to UTC,
//!    labelled, and is not an error.**
//! 3. **The owner's day is claimed** (`WatchStore::claim_owner_day`), whether or not there is an
//!    email. **Only if this run claimed it and there is an email is the email sent**, to the owner
//!    alone; then the result is recorded (`WatchStore::record_owner_result`): `sent` with its one
//!    send, or **`send_failed` with its one send when it failed** (D103), its error hidden as a
//!    recipient's is, or `quiet` with none. **A claim lost sends nothing, and is no error.** A
//!    day recorded before E0.7-T03-S02 as `sent` with a failed send is still read from its send,
//!    so it still answers `send_failed`.
//! 4. **Then each search's decided state is stored** (`WatchStore::put_alert_state`), by this
//!    rule (the architect, on PR #63): **a search's new state MUST be stored only when no alert is
//!    due for it, or when this run claimed the owner's day and SES accepted the owner's email that
//!    carries its alert.**
//!
//! **No alert is lost; one MAY be sent again the next day.** So:
//!
//! - **A failed send** is recorded with SES's error, and the alerting searches' states are not
//!   stored: the next day decides them again from the old state, and tells the owner then.
//! - **A claim lost** sends nothing, and the alerting searches' states are not stored either: the
//!   run that holds the claim, or the next day, owns them. A claim with no result is reported, and
//!   never sent again by itself (D96).
//! - **A state with no alert due** is stored whenever the owner's day is settled, claimed by this
//!   run or before, so a second run the same day stores it again, which changes nothing.
//! - **No state at all is stored when the owner's day could not be settled**: no owner stored, the
//!   owner unreadable, or the claim failing. Each search is then decided again by the next run.
//!
//! The `watch` crate's `AlertState` and the `alert` crate's share one JSON
//! (`docs/history-table.md`, "A search's alert state"), and are converted through it.
//!
//! # The answer, and what it MUST NOT hold (D92)
//!
//! [`NotifierResponse`]: the day, the mode and step, each watch's position, id, outcome (`sent`,
//! `send_failed`, `quiet`, `failures_only`, `no_result` or `error`), subject and sends by
//! recipient position, each of the run's searches' index, id, decision, state, reason
//! and alert kind, and the owner's email's outcome, subject and result.
//!
//! ```json
//! {
//!   "day": "2026-12-03", "mode": "day", "step": null,
//!   "watches": [
//!     { "position": 1, "id": "jan-2028", "alreadyClaimed": false, "outcome": "sent",
//!       "subject": "ItineraryWatch: Jan 2028: 1 change on 2026-12-03",
//!       "sends": [ { "recipient": 1, "ok": true, "error": null } ], "error": null }
//!   ],
//!   "searches": [
//!     { "index": 0, "id": "3068bd77...", "decision": "decided", "state": "failing",
//!       "reason": "refused", "alert": "started_failing", "error": null }
//!   ],
//!   "owner": { "outcome": "sent", "alreadyClaimed": false,
//!              "subject": "ItineraryWatch: 1 search alert on 2026-12-03", "alerts": 1,
//!              "ok": true, "error": null }
//! }
//! ```
//!
//! **It MUST NOT hold an email address, an email's body or a check's failure detail, and neither
//! MAY any log line**: a recipient is its position, an error text has every `@` word hidden, and a
//! failure's detail goes into the owner's email only. **Nor does it hold a user's id**: an owned
//! watch's report is its own id, position, outcome and sends only, and a user's read error is a
//! fixed sentence, never the store's text, which names the item. When the watches cannot be
//! listed at all, the answer holds one watch report at position 0, with no id, that says so.

mod payload;
mod ses;
mod states;
mod web_origin;

use account::{AccountStore, UserId};
use celebrity::CelebrityAdapter;
use checker_lambda::Search as ConfiguredSearch;
use std::collections::BTreeMap;

use history::{CheckResult, SailingIds, SearchId, UtcSeconds, Uuid};
use norwegian::NorwegianAdapter;
use rehearsal_lambda::{REHEARSAL_CELEBRITY_URL, REHEARSAL_NORWEGIAN_URL, Step};
use sailing::{Adapter, CruiseLine, Date, SailingKey};
use serde::{Deserialize, Serialize};
use store::Settings;
use summary::{DayChange, SailingLinks, SearchDay, SearchStatus, WebOrigin};
use watch::{
    Audience, Claim, DayResult, EmailAddress, Outcome, Owner, OwnerClaim, Recipient, ResultWrite,
    SendResult, Watch, WatchId, WatchStore,
};

pub use payload::{Refused, mode};
pub use ses::{SesMailer, sender_from, ses_config};
pub use states::{to_alert_state, to_watch_state};
pub use web_origin::{WEB_ORIGIN_VARIABLE, web_origin_from};

/// The environment variable that holds the sender's address, from which every email is sent.
/// **It MUST NOT be logged or answered.**
pub const SENDER_VARIABLE: &str = "ITINERARYWATCH_SENDER";

/// The rehearsal watch's id.
pub const REHEARSAL_WATCH_ID: &str = "rehearsal";

/// The rehearsal watch's title, as its summaries' subjects show it.
pub const REHEARSAL_TITLE: &str = "Jan 2028 Caribbean";

/// Every rehearsal email's subject starts with this.
pub const REHEARSAL_PREFIX: &str = "Rehearsal: ";

/// What an invocation runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `{}`: the day's real run.
    Day,
    /// `{"rehearsal": n}`.
    Rehearsal(Step),
}

/// One plain-text email sent. `Err` is SES's error text (the notifier hides any `@` word before
/// it is stored or answered, through `watch::SendResult::failed`).
pub trait Mailer {
    /// Sends `text`, with `subject`, to `to`.
    ///
    /// # Errors
    ///
    /// SES's error text, which MUST NOT hold the email's body.
    fn send(&mut self, to: &EmailAddress, subject: &str, text: &str) -> Result<(), String>;
}

/// One run's fixed inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The UTC day decided: the clock's day for `Mode::Day`, the step's day in a rehearsal.
    pub day: Date,
    /// What the run is.
    pub mode: Mode,
    /// The configured searches, in order: the day's searches from the watches ([`days_run`])
    /// for `Mode::Day`, the rehearsal's two (`rehearsal_lambda::rehearsal_celebrity_search()`,
    /// then `rehearsal_norwegian_search()`) in a rehearsal; [`rehearsal_searches`] gives those.
    pub searches: Vec<ConfiguredSearch>,
    /// The instant the run started, for each claim's `claimedAt`.
    pub now: UtcSeconds,
    /// The web app's origin, from [`WEB_ORIGIN_VARIABLE`] ([`web_origin_from`]): where each
    /// summary's sailing links point. `None` where it is unset, and a summary has no links.
    pub web_origin: Option<WebOrigin>,
}

/// The day's run for `day`, with the searches the watches in `watches` hold: every distinct search,
/// by id, in the order of its id (`checker::days_searches`). **A watch's URL its line's adapter
/// refuses is no search of the day's**, so that the watch lists it as not checked, as it lists a
/// URL that matches none; a watch's search that no other watch holds is still one of the day's.
///
/// # Errors
///
/// [`Refused::Watches`] when the watches cannot be read at all. One unreadable item is not an
/// error: the run's own read of the watches reports it.
pub fn days_run<W: WatchStore>(watches: &W, day: Date, now: UtcSeconds) -> Result<Run, Refused> {
    let days = checker::days_searches(watches).map_err(|_| Refused::Watches)?;
    let searches = days
        .searches
        .into_iter()
        .map(|search| ConfiguredSearch {
            url: search.url,
            id: search.id,
            cruise_line: search.cruise_line,
        })
        .collect();
    Ok(Run {
        day,
        mode: Mode::Day,
        searches,
        now,
        web_origin: None,
    })
}

/// The rehearsal's two searches, Celebrity's then Norwegian's.
///
/// # Errors
///
/// An adapter's sentence, were it ever to refuse a rehearsal URL; the rehearsal's tests show
/// neither does.
pub fn rehearsal_searches() -> Result<Vec<ConfiguredSearch>, String> {
    Ok(vec![
        rehearsal_lambda::rehearsal_celebrity_search()?,
        rehearsal_lambda::rehearsal_norwegian_search()?,
    ])
}

/// The rehearsal's one watch, fixed in code: id [`REHEARSAL_WATCH_ID`], title
/// [`REHEARSAL_TITLE`], the rehearsal's Celebrity search and then its Norwegian one, and **the
/// owner as its one recipient**, in the owner's time zone.
///
/// # Errors
///
/// A sentence, were a fixed part ever refused; a test shows none is.
pub fn rehearsal_watch(owner: &Owner) -> Result<Watch, String> {
    let fixed =
        |error: &dyn std::fmt::Display| format!("The rehearsal's watch is refused: {error}");
    let id = WatchId::new(REHEARSAL_WATCH_ID).map_err(|error| fixed(&error))?;
    let searches = vec![
        watch::Search::new(CruiseLine::Celebrity, REHEARSAL_CELEBRITY_URL)
            .map_err(|error| fixed(&error))?,
        watch::Search::new(CruiseLine::Norwegian, REHEARSAL_NORWEGIAN_URL)
            .map_err(|error| fixed(&error))?,
    ];
    let recipient = Recipient::new(owner.email().clone(), owner.time_zone().map(str::to_owned))
        .map_err(|error| fixed(&error))?;
    Watch::new(
        id,
        REHEARSAL_TITLE,
        searches,
        Audience::Recipients(vec![recipient]),
    )
    .map_err(|error| fixed(&error))
}

/// What one invocation returns. **It holds no email address, no email's body and no failure's
/// detail** (D92).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifierResponse {
    /// The UTC day decided.
    pub day: Date,
    /// `day` or `rehearsal`.
    pub mode: ModeName,
    /// The rehearsal's step, 1 to 4, or `None` for the day's run.
    pub step: Option<u8>,
    /// Each watch, in the order read (by id), or the rehearsal's one.
    pub watches: Vec<WatchReport>,
    /// Each of the run's searches, in the order of the run's `searches`.
    pub searches: Vec<SearchReport>,
    /// The owner's alert email.
    pub owner: OwnerReport,
}

/// The mode's name in the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeName {
    /// The day's run.
    Day,
    /// A rehearsal.
    Rehearsal,
}

/// One watch's decision for the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchReport {
    /// The watch's position among those read, counted from 1; 0 only when the watches could not
    /// be listed at all.
    pub position: usize,
    /// The watch's id; for an unreadable item, its id as stored, its `@` words hidden.
    pub id: Option<String>,
    /// True when the day's claim was lost to an earlier run, and what it decided is reported.
    pub already_claimed: bool,
    /// What was decided.
    pub outcome: WatchOutcome,
    /// The summary's subject, where one was made (or stored).
    pub subject: Option<String>,
    /// Each send, by recipient position.
    pub sends: Vec<SendResult>,
    /// A sentence: why the watch is `error`, or why a result could not be recorded. **It never
    /// holds an address, a body or a failure's detail.**
    pub error: Option<String>,
    /// How many of the summary's sailings had no id in the data table, and so no link (D141, 4),
    /// when the run has a web origin. **It is not in the answer**, whose shape
    /// `scripts/history_summary.py` checks; the binary logs it as a warning.
    #[serde(skip)]
    pub unlinked: usize,
    /// How many of the summary's sailings had an id that could not be read from the data table,
    /// and so no link either: counted apart from [`WatchReport::unlinked`], so that a read failure
    /// is told from a missing id. **It is not in the answer**; the binary logs it as a warning.
    #[serde(skip)]
    pub unread_ids: usize,
}

/// What became of a watch's day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchOutcome {
    /// A summary was made and tried for each recipient, and at least one send worked.
    Sent,
    /// A summary was made and tried for each recipient, and no send worked (D103).
    SendFailed,
    /// No change and every search read: nothing sent.
    Quiet,
    /// No change, some search not read: nothing sent (D9).
    FailuresOnly,
    /// The claim was lost and the stored claim has no result: nothing sent.
    NoResult,
    /// The watch could not be decided: an unreadable item, a store error, a summary error.
    Error,
}

/// One configured search's alert decision for the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchReport {
    /// Its 0-based index, as configured.
    pub index: usize,
    /// Its id, in hex.
    pub id: String,
    /// Whether it was decided now, already, or could not be.
    pub decision: Decided,
    /// `healthy` or `failing`; `None` on an error.
    pub state: Option<String>,
    /// While failing, its reason's name, such as `other_market` or `no_check`.
    pub reason: Option<String>,
    /// The alert kind, where the day gave one: `started_failing`, `reason_changed`, `reminder` or
    /// `recovered`.
    pub alert: Option<String>,
    /// Why it could not be decided, or its new state not stored, as a sentence.
    pub error: Option<String>,
}

/// Whether a search's day was decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decided {
    /// Decided now.
    Decided,
    /// Its stored state is for the day or a later one: decided by an earlier run.
    AlreadyDecided,
    /// It could not be decided.
    Error,
}

/// The owner's alert email for the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerReport {
    /// What became of it.
    pub outcome: OwnerOutcome,
    /// True when the owner's day was claimed by an earlier run, and what it did is reported.
    pub already_claimed: bool,
    /// The email's subject, where one was made (or stored).
    pub subject: Option<String>,
    /// The day's alerts in the email this run made.
    pub alerts: usize,
    /// The send's result, where one was tried.
    pub ok: Option<bool>,
    /// SES's error text, its `@` words hidden, or a sentence.
    pub error: Option<String>,
}

/// What became of the owner's alert email.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerOutcome {
    /// The email went.
    Sent,
    /// The send was tried and failed.
    SendFailed,
    /// No alert today: nothing to send.
    Quiet,
    /// No owner stored: the alerts could not be sent.
    NoOwner,
    /// The owner's day was claimed before, with no result: nothing sent.
    NoResult,
    /// A store error.
    Error,
}

/// An error's text with every `@` word hidden, for an answer or a log (D92).
fn hidden(error: &impl std::fmt::Display) -> String {
    watch::hide_addresses(&error.to_string())
}

/// Runs the notifier once. `owner` is the owner as read from the data table (the caller reads it:
/// in a rehearsal the data table is not `store`). **`settings` are the instance's settings as the
/// caller read them, once, from the data table** (E0.9-T02-S03, D152): in a rehearsal the caller
/// gives the defaults. **The error is a short description that holds none of the item's content**,
/// and a run given one decides and sends the users' summaries as it always has. `history` and
/// `store` are the history and the watch store of the run's table (the data table for
/// `Mode::Day`, the rehearsal table in a rehearsal). `accounts` is the data table's users, read only for an owned watch (D104, D110).
/// `ids` is the data table's sailings' ids, **in a rehearsal too**, read only with a web origin,
/// one for each sailing a summary names (E0.8-T06-S01, D141, D143). In `Mode::Day` the watches
/// are `store.watches()`; in a rehearsal, the one fixed rehearsal watch ([`rehearsal_watch`]),
/// whose one recipient is the owner, and which reads no user. It never panics on bad data and
/// never returns an error: every failure is in the answer. The crate's rustdoc gives the order of
/// its reads, claims, sends and writes.
#[expect(
    clippy::too_many_arguments,
    reason = "The run, the owner, the settings and each store and the mailer are one argument each"
)]
#[expect(
    clippy::needless_pass_by_value,
    reason = "The settings are given by value for E0.9-T02-S02, which consumes them for the \
              admins' alert; this story only reads them"
)]
pub fn notify<H, W, A, I, M>(
    run: &Run,
    owner: Result<Option<Owner>, String>,
    settings: Result<Settings, String>,
    history: &H,
    store: &mut W,
    accounts: &A,
    ids: &I,
    mailer: &mut M,
) -> NotifierResponse
where
    H: history::Store,
    W: WatchStore,
    A: AccountStore,
    I: SailingIds,
    M: Mailer,
{
    let reads = Reads {
        history,
        accounts,
        ids,
        settings: &settings,
    };
    let mut watches = Vec::new();
    match run.mode {
        Mode::Day => match store.watches() {
            Ok(items) => {
                for (at, item) in items.into_iter().enumerate() {
                    let position = at + 1;
                    watches.push(match item {
                        Ok(watch) => decide_watch(run, position, &watch, &reads, store, mailer),
                        Err(unreadable) => WatchReport::failed(
                            position,
                            Some(unreadable.id),
                            format!("The watch's item cannot be read: {}", unreadable.why),
                        ),
                    });
                }
            }
            Err(error) => watches.push(WatchReport::failed(
                0,
                None,
                format!("The watches could not be read: {}", hidden(&error)),
            )),
        },
        Mode::Rehearsal(_) => {
            let id = Some(REHEARSAL_WATCH_ID.to_owned());
            watches.push(match &owner {
                Ok(Some(owner)) => match rehearsal_watch(owner) {
                    Ok(watch) => decide_watch(run, 1, &watch, &reads, store, mailer),
                    Err(sentence) => WatchReport::failed(1, id, sentence),
                },
                Ok(None) => WatchReport::failed(
                    1,
                    id,
                    "No owner is stored, so the rehearsal's watch has no recipient".to_owned(),
                ),
                Err(error) => WatchReport::failed(
                    1,
                    id,
                    format!(
                        "The owner could not be read, so the rehearsal's watch has no \
                         recipient: {}",
                        watch::hide_addresses(error)
                    ),
                ),
            });
        }
    }
    let (searches, owner) = alert_owner(run, owner, history, store, mailer);
    let (mode, step) = match run.mode {
        Mode::Day => (ModeName::Day, None),
        Mode::Rehearsal(step) => (ModeName::Rehearsal, Some(step.number())),
    };
    NotifierResponse {
        day: run.day,
        mode,
        step,
        watches,
        searches,
        owner,
    }
}

/// What a watch's decision reads, beside its own run's table: the run's history, the data table's
/// users, the data table's sailings' ids, and the instance's settings as the run was given them.
struct Reads<'a, H, A, I> {
    history: &'a H,
    accounts: &'a A,
    ids: &'a I,
    settings: &'a Result<Settings, String>,
}

impl WatchReport {
    /// A watch that could not be decided, with why.
    fn failed(position: usize, id: Option<String>, error: String) -> Self {
        Self {
            unlinked: 0,
            unread_ids: 0,
            position,
            id,
            already_claimed: false,
            outcome: WatchOutcome::Error,
            subject: None,
            sends: Vec::new(),
            error: Some(error),
        }
    }

    /// A watch whose day an earlier run claimed, with what it recorded, if anything.
    fn claimed_before(position: usize, id: String, result: Option<DayResult>) -> Self {
        let (outcome, subject, sends) = match result {
            None => (WatchOutcome::NoResult, None, Vec::new()),
            Some(result) => (
                watch_outcome(result.outcome()),
                result.subject().map(str::to_owned),
                result.sends().to_vec(),
            ),
        };
        Self {
            unlinked: 0,
            unread_ids: 0,
            position,
            id: Some(id),
            already_claimed: true,
            outcome,
            subject,
            sends,
            error: None,
        }
    }
}

/// A recorded outcome as the answer's.
const fn watch_outcome(outcome: Outcome) -> WatchOutcome {
    match outcome {
        Outcome::Sent => WatchOutcome::Sent,
        Outcome::SendFailed => WatchOutcome::SendFailed,
        Outcome::Quiet => WatchOutcome::Quiet,
        Outcome::FailuresOnly => WatchOutcome::FailuresOnly,
    }
}

/// Whom a watch's summary goes to, in the order the sends go, or why it cannot be decided.
///
/// **A v0.6 watch's are its own recipients, and `accounts` is not touched for it** (D110): the
/// notifier's deployed role has `GetItem`, which a user's read is, but a v0.6 watch MUST NOT depend
/// on a user item. **An owned watch's one is its owner's user's address** (D104), read through
/// `accounts` by the watch's `owner`; a user that is not stored, or whose item cannot be read, is
/// an error, whose sentence is fixed, so that it holds no address and no id.
fn recipients_of<A: AccountStore>(
    watch: &Watch,
    accounts: &A,
) -> Result<Vec<EmailAddress>, String> {
    match watch.audience() {
        Audience::Recipients(recipients) => Ok(recipients
            .iter()
            .map(|recipient| recipient.email().clone())
            .collect()),
        Audience::Owner(owner) => {
            let Ok(user) = UserId::try_from(*owner) else {
                return Err(
                    "The watch's owner is not a user's id, so it has no recipient".to_owned(),
                );
            };
            match accounts.user(&user) {
                Ok(Some(user)) => Ok(vec![user.email().clone()]),
                Ok(None) => Err("The watch's owner has no user stored, so the watch has no \
                     recipient"
                    .to_owned()),
                // The store's text MAY name the item, and so the user's id: a fixed sentence.
                Err(_) => Err(
                    "The watch's owner's user could not be read, so the watch has no \
                     recipient"
                        .to_owned(),
                ),
            }
        }
    }
}

/// Decides one watch's day: recipients, reads, summary, claim, sends, result (the crate's
/// rustdoc).
fn decide_watch<H, W, A, I, M>(
    run: &Run,
    position: usize,
    watch: &Watch,
    reads: &Reads<'_, H, A, I>,
    store: &mut W,
    mailer: &mut M,
) -> WatchReport
where
    H: history::Store,
    W: WatchStore,
    A: AccountStore,
    I: SailingIds,
    M: Mailer,
{
    let id = watch.id().as_str().to_owned();
    let recipients = match recipients_of(watch, reads.accounts) {
        Ok(recipients) => recipients,
        Err(sentence) => return WatchReport::failed(position, Some(id), sentence),
    };
    let days = match search_days(run, watch, reads.history, reads.settings) {
        Ok(days) => days,
        Err(sentence) => return WatchReport::failed(position, Some(id), sentence),
    };
    let ReadIds {
        found: sailing_ids,
        missing: unlinked,
        unread: unread_ids,
    } = match &run.web_origin {
        Some(_) => sailing_ids(&days, reads.ids),
        None => ReadIds::default(),
    };
    let links = run.web_origin.as_ref().map(|origin| SailingLinks {
        origin,
        ids: &sailing_ids,
    });
    let summary = match summary::summarize_with_links(watch.title(), run.day, &days, links.as_ref())
    {
        Ok(summary) => summary,
        Err(error) => {
            return WatchReport::failed(
                position,
                Some(id),
                format!("The summary could not be made: {}", hidden(&error)),
            );
        }
    };
    match store.claim_day(watch.id(), run.day, run.now) {
        Ok(Claim::Claimed) => {}
        Ok(Claim::AlreadyClaimed(record)) => {
            return WatchReport::claimed_before(position, id, record.result);
        }
        Err(error) => {
            return WatchReport::failed(
                position,
                Some(id),
                format!("The watch's day could not be claimed: {}", hidden(&error)),
            );
        }
    }
    let (outcome, subject, sends) = match summary {
        None if days
            .iter()
            .all(|day| matches!(day.status, SearchStatus::Read(_))) =>
        {
            (Outcome::Quiet, None, Vec::new())
        }
        None => (Outcome::FailuresOnly, None, Vec::new()),
        Some(summary) => {
            let subject = subject_for(run.mode, summary.subject);
            let sends: Vec<SendResult> = recipients
                .iter()
                .zip(1_u32..)
                .map(
                    |(recipient, at)| match mailer.send(recipient, &subject, &summary.text) {
                        Ok(()) => SendResult::succeeded(at),
                        Err(error) => SendResult::failed(at, &error),
                    },
                )
                .collect();
            // At least one send that worked keeps the day `sent`; none is `send_failed` (D103).
            let outcome = if sends.iter().any(SendResult::ok) {
                Outcome::Sent
            } else {
                Outcome::SendFailed
            };
            (outcome, Some(subject), sends)
        }
    };
    let error = record(
        DayResult::new(outcome, subject.clone(), sends.clone()),
        |result| store.record_result(watch.id(), run.day, result),
    );
    WatchReport {
        unlinked,
        unread_ids,
        position,
        id: Some(id),
        already_claimed: false,
        outcome: watch_outcome(outcome),
        subject,
        sends,
        error,
    }
}

/// Records a day's result through `write`: `None` when it was written, or why not, as a sentence.
fn record<E: std::fmt::Display>(
    result: Result<DayResult, watch::RecordError>,
    write: impl FnOnce(&DayResult) -> Result<ResultWrite, E>,
) -> Option<String> {
    let result = match result {
        Ok(result) => result,
        Err(error) => return Some(format!("The result could not be made: {error}")),
    };
    match write(&result) {
        Ok(ResultWrite::Written) => None,
        Ok(ResultWrite::NoClaim) => {
            Some("The result was not recorded: the day's claim is gone".to_owned())
        }
        Ok(ResultWrite::AlreadyRecorded) => {
            Some("The result was not recorded: the day's claim already holds one".to_owned())
        }
        Err(error) => Some(format!(
            "The result could not be recorded: {}",
            hidden(&error)
        )),
    }
}

/// The subject sent: the rehearsal's prefix, then `subject`, in a rehearsal.
fn subject_for(mode: Mode, subject: String) -> String {
    match mode {
        Mode::Day => subject,
        Mode::Rehearsal(_) => format!("{REHEARSAL_PREFIX}{subject}"),
    }
}

/// Each distinct sailing the day's changes of `days` name, in key order.
fn changed_keys(days: &[SearchDay]) -> impl Iterator<Item = &SailingKey> {
    let mut keys: Vec<&SailingKey> = days
        .iter()
        .filter_map(|day| match &day.status {
            SearchStatus::Read(changes) => Some(changes.iter().map(|change| &change.change.key)),
            _ => None,
        })
        .flatten()
        .collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
}

/// The ids [`sailing_ids`] read, and how many sailings got none.
#[derive(Default)]
struct ReadIds {
    /// Each sailing's id that was read.
    found: BTreeMap<SailingKey, Uuid>,
    /// How many sailings have no id in the data table.
    missing: usize,
    /// How many sailings' ids could not be read.
    unread: usize,
}

/// The id of each sailing the day's changes of `days` name that has one, read from the data
/// table's id item (`ids`), one `GetItem` each. **No id is made**: a sailing with none is left out,
/// and gets no link (D141, 4). **A read that fails leaves its sailing out too, counted apart**, and
/// never fails the watch: a summary MUST NOT wait on a link. The store's error is not kept, since
/// its text MAY name the sailing.
fn sailing_ids<I: SailingIds>(days: &[SearchDay], ids: &I) -> ReadIds {
    let mut read = ReadIds::default();
    for key in changed_keys(days) {
        match ids.sailing_id(key) {
            Ok(Some(id)) => {
                read.found.insert(key.clone(), id);
            }
            Ok(None) => read.missing += 1,
            Err(_) => read.unread += 1,
        }
    }
    read
}

/// The configured search a watch's search is, by id (D66), or `None`.
fn configured<'a>(
    searches: &'a [ConfiguredSearch],
    search: &watch::Search,
) -> Option<&'a ConfiguredSearch> {
    let adapter: &dyn Adapter = match search.cruise_line() {
        CruiseLine::Celebrity => &CelebrityAdapter,
        CruiseLine::Norwegian => &NorwegianAdapter,
    };
    let canonical = adapter.canonical_search(search.url()).ok()?;
    let id = checker::search_id(&canonical);
    searches.iter().find(|configured| configured.id == id)
}

/// What the run's day holds for each of the watch's searches, in the watch's order. **A search
/// with no check whose line `settings` pause is [`SearchStatus::Paused`]**; with settings that
/// could not be read, it is [`SearchStatus::NoCheck`] (E0.9-T02-S03, D152).
fn search_days<H: history::Store>(
    run: &Run,
    watch: &Watch,
    history: &H,
    settings: &Result<Settings, String>,
) -> Result<Vec<SearchDay>, String> {
    watch
        .searches()
        .iter()
        .map(|search| {
            let status = match configured(&run.searches, search) {
                None => SearchStatus::NotConfigured,
                Some(configured) => match day_status(history, &configured.id, run.day)? {
                    SearchStatus::NoCheck
                        if settings
                            .as_ref()
                            .is_ok_and(|settings| settings.is_paused(search.cruise_line())) =>
                    {
                        SearchStatus::Paused
                    }
                    status => status,
                },
            };
            Ok(SearchDay {
                line: search.cruise_line(),
                url: search.url().to_owned(),
                status,
            })
        })
        .collect()
}

/// What the day holds for one configured search: its check, and for a read the day's changes with
/// the records they name.
fn day_status<H: history::Store>(
    history: &H,
    search: &SearchId,
    day: Date,
) -> Result<SearchStatus, String> {
    let failed = |what: &str, error: &H::Error| {
        format!(
            "The search {}'s {what} could not be read: {}",
            search.as_str(),
            hidden(error)
        )
    };
    let check = history
        .check(search, day)
        .map_err(|error| failed("check", &error))?;
    Ok(match check.map(|check| check.result) {
        None => SearchStatus::NoCheck,
        Some(CheckResult::Failed(failure)) => SearchStatus::Failed(failure),
        Some(CheckResult::Read { .. }) => {
            let changes = history
                .changes(search)
                .map_err(|error| failed("changes", &error))?;
            let mut day_changes = Vec::new();
            for change in changes.into_iter().filter(|change| change.day == day) {
                let record_of = |number: Option<u32>| {
                    number
                        .map(|number| history.version(&change.key, number))
                        .transpose()
                        .map(|version| version.flatten().map(|version| version.sailing))
                        .map_err(|error| failed("versions", &error))
                };
                let before = record_of(change.before)?;
                let after = record_of(change.after)?;
                day_changes.push(DayChange {
                    change,
                    before,
                    after,
                });
            }
            SearchStatus::Read(day_changes)
        }
    })
}

/// A decided search, kept for step 4: its place among the reports, its id, its new state and
/// whether an alert is due for it.
struct ToStore {
    index: usize,
    id: SearchId,
    state: alert::AlertState,
    alerting: bool,
}

/// How far the owner's day got in step 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settled {
    /// The owner's day is claimed, by this run or before.
    settled: bool,
    /// This run claimed the owner's day, and SES accepted the email that carries the day's alerts.
    delivered: bool,
}

impl Settled {
    const NOT: Self = Self {
        settled: false,
        delivered: false,
    };
}

/// The owner's alert: decide, render, claim and send, then store (the crate's rustdoc).
fn alert_owner<H, W, M>(
    run: &Run,
    owner: Result<Option<Owner>, String>,
    history: &H,
    store: &mut W,
    mailer: &mut M,
) -> (Vec<SearchReport>, OwnerReport)
where
    H: history::Store,
    W: WatchStore,
    M: Mailer,
{
    // 1. Each search decided, with no write.
    let mut reports = Vec::with_capacity(run.searches.len());
    let mut to_store = Vec::new();
    let mut alerts = Vec::new();
    for (index, search) in run.searches.iter().enumerate() {
        let mut report = SearchReport {
            index,
            id: search.id.as_str().to_owned(),
            decision: Decided::Error,
            state: None,
            reason: None,
            alert: None,
            error: None,
        };
        match decide_search(run.day, search, history, store) {
            Ok(alert::Decision::AlreadyDecided { state }) => {
                report.decision = Decided::AlreadyDecided;
                describe(&mut report, &state);
            }
            Ok(alert::Decision::Decided { state, alert }) => {
                report.decision = Decided::Decided;
                describe(&mut report, &state);
                report.alert = alert.as_ref().map(|alert| kind_name(alert.kind).to_owned());
                let alerting = alert.is_some();
                alerts.extend(alert);
                to_store.push(ToStore {
                    index,
                    id: search.id.clone(),
                    state,
                    alerting,
                });
            }
            Err(sentence) => report.error = Some(sentence),
        }
        reports.push(report);
    }

    // 2. The day's alerts as one email, in the owner's zone or UTC.
    let zone = owner
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(Owner::time_zone)
        .and_then(|name| alert::Zone::from_iana(name).ok());
    let email = alert::render(run.day, &alerts, zone.as_ref()).map(|email| alert::Email {
        subject: subject_for(run.mode, email.subject),
        text: email.text,
    });

    // 3. The owner's day claimed, and the email sent only on this run's claim.
    let mut owner_report = OwnerReport {
        outcome: OwnerOutcome::Error,
        already_claimed: false,
        subject: None,
        alerts: alerts.len(),
        ok: None,
        error: None,
    };
    let settled = match owner {
        Err(error) => {
            owner_report.error = Some(format!(
                "The owner could not be read: {}",
                watch::hide_addresses(&error)
            ));
            Settled::NOT
        }
        Ok(None) => {
            owner_report.outcome = OwnerOutcome::NoOwner;
            Settled::NOT
        }
        Ok(Some(owner)) => send_to_owner(run, &owner, email, store, mailer, &mut owner_report),
    };

    // 4. Each decided state stored once the owner's day is settled: one with no alert due always,
    // one with an alert due only when this run delivered the email that carries it.
    if settled.settled {
        for ToStore {
            index,
            id,
            state,
            alerting,
        } in to_store
        {
            if alerting && !settled.delivered {
                continue;
            }
            let stored = to_watch_state(&state).and_then(|state| {
                store
                    .put_alert_state(&id, &state)
                    .map_err(|error| hidden(&error))
            });
            if let (Err(why), Some(report)) = (stored, reports.get_mut(index)) {
                report.error = Some(format!("Its new state could not be stored: {why}"));
            }
        }
    }
    (reports, owner_report)
}

/// Claims the owner's day and, on this run's claim, sends `email` and records the result, filling
/// `report`. Says whether the day is settled, claimed now or before, and whether this run's email
/// was accepted by SES.
fn send_to_owner<W: WatchStore, M: Mailer>(
    run: &Run,
    owner: &Owner,
    email: Option<alert::Email>,
    store: &mut W,
    mailer: &mut M,
    report: &mut OwnerReport,
) -> Settled {
    match store.claim_owner_day(run.day, run.now) {
        Err(error) => {
            report.error = Some(format!(
                "The owner's day could not be claimed: {}",
                hidden(&error)
            ));
            Settled::NOT
        }
        Ok(OwnerClaim::AlreadyClaimed(record)) => {
            report.already_claimed = true;
            match record.result {
                None => report.outcome = OwnerOutcome::NoResult,
                Some(result) => {
                    report.subject = result.subject().map(str::to_owned);
                    match result.sends().first() {
                        None => report.outcome = OwnerOutcome::Quiet,
                        Some(send) => {
                            report.outcome = if send.ok() {
                                OwnerOutcome::Sent
                            } else {
                                OwnerOutcome::SendFailed
                            };
                            report.ok = Some(send.ok());
                            report.error = send.error().map(str::to_owned);
                        }
                    }
                }
            }
            Settled {
                settled: true,
                delivered: false,
            }
        }
        Ok(OwnerClaim::Claimed) => {
            let mut delivered = false;
            let result = match email {
                None => {
                    report.outcome = OwnerOutcome::Quiet;
                    DayResult::new(Outcome::Quiet, None, Vec::new())
                }
                Some(email) => {
                    let send = match mailer.send(owner.email(), &email.subject, &email.text) {
                        Ok(()) => SendResult::succeeded(1),
                        Err(error) => SendResult::failed(1, &error),
                    };
                    report.outcome = if send.ok() {
                        OwnerOutcome::Sent
                    } else {
                        OwnerOutcome::SendFailed
                    };
                    report.ok = Some(send.ok());
                    report.error = send.error().map(str::to_owned);
                    report.subject = Some(email.subject.clone());
                    delivered = send.ok();
                    // A send that failed is recorded `send_failed`, as a watch's day is (D103).
                    let outcome = if send.ok() {
                        Outcome::Sent
                    } else {
                        Outcome::SendFailed
                    };
                    DayResult::new(outcome, Some(email.subject), vec![send])
                }
            };
            if let Some(why) = record(result, |result| store.record_owner_result(run.day, result)) {
                report.error = Some(match report.error.take() {
                    Some(error) => format!("{error}; {why}"),
                    None => why,
                });
            }
            Settled {
                settled: true,
                delivered,
            }
        }
    }
}

/// Decides one configured search for `day`, with no write.
fn decide_search<H: history::Store, W: WatchStore>(
    day: Date,
    search: &ConfiguredSearch,
    history: &H,
    store: &W,
) -> Result<alert::Decision, String> {
    let stored = store
        .alert_state(&search.id)
        .map_err(|error| format!("Its alert state could not be read: {}", hidden(&error)))?;
    let state = stored.as_ref().map(to_alert_state).transpose()?;
    let check = history
        .check(&search.id, day)
        .map_err(|error| format!("Its check could not be read: {}", hidden(&error)))?;
    alert::decide(
        day,
        search.cruise_line,
        &search.url,
        state.as_ref(),
        check.as_ref(),
    )
    .map_err(|error| error.to_string())
}

/// Fills a report's state and reason from `state`.
fn describe(report: &mut SearchReport, state: &alert::AlertState) {
    match state.status() {
        alert::AlertStatus::Healthy => report.state = Some("healthy".to_owned()),
        alert::AlertStatus::Failing { reason, .. } => {
            report.state = Some("failing".to_owned());
            report.reason = Some(reason.as_str().to_owned());
        }
    }
}

/// An alert kind's name in the answer and the log.
#[must_use]
pub const fn kind_name(kind: alert::AlertKind) -> &'static str {
    match kind {
        alert::AlertKind::StartedFailing { .. } => "started_failing",
        alert::AlertKind::ReasonChanged { .. } => "reason_changed",
        alert::AlertKind::Reminder { .. } => "reminder",
        alert::AlertKind::Recovered { .. } => "recovered",
    }
}

#[cfg(test)]
mod tests;
