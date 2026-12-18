//! The notifier's tests (E0.6-T02-S01), over `history::MemoryStore`, `watch::MemoryWatchStore` and
//! a fake [`Mailer`]: no test sends an email, makes a request or reaches AWS.
//!
//! Every address here is at `example.com`, and every time zone is not a US one.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;

use account::{AccountStore, Identity, MadeUser, MemoryAccountStore, TimeZone, User, UserId};
use checker_lambda::{Search as ConfiguredSearch, SearchStore};
use history::{
    Change, Check, CheckRecord, MemoryError, MemoryStore, Outcome as CheckOutcome, SailingIdStore,
    SailingIds, SearchId, SearchState, Store, UtcSeconds, Uuid, Version, Write, record_check,
};
use rehearsal_lambda::{
    REHEARSAL_CELEBRITY_URL, REHEARSAL_NORWEGIAN_URL, RehearsalStore, run_step,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey, TimeOfDay,
};
use serde_json::{Value, json};
use store::Settings;
use summary::WebOrigin;
use watch::{
    AlertState, Audience, Claim, DayResult, EmailAddress, MemoryWatchStore, Outcome as DayOutcome,
    OwnerClaim, Recipient, Search as WatchSearch, SendResult, Watch, WatchId, WatchStore,
};

use crate::{
    Mailer, Mode, NotifierResponse, REHEARSAL_PREFIX, REHEARSAL_WATCH_ID, Refused, Run, days_run,
    mode, notify, rehearsal_searches,
};

/// The admin's address, which no watch's recipient shares: the one admin every [`World`] has.
const ADMIN: &str = "admin@example.com";

/// A second admin's address, which no watch's recipient shares.
const ADMIN_TWO: &str = "second-admin@example.com";

/// The first recipient of the test watch.
const FIRST: &str = "first@example.com";

/// The second recipient of the test watch.
const SECOND: &str = "second@example.com";

/// The test watch's title.
const TITLE: &str = "Caribbean 2028";

/// A Celebrity search URL that no configured search matches: another month than the rehearsal's.
const OTHER_CELEBRITY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-02-01~2028-02-29|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// 2026-12-01 00:00:00 UTC, as whole seconds since the epoch.
const FIRST_DAY_SECONDS: i64 = 1_796_083_200;

/// What the fake mailer was given.
struct Given {
    to: String,
    subject: String,
    text: String,
}

/// A [`Mailer`] that sends nothing: it records each address, subject and text it is given, and
/// fails for an address it is told to, with the error text it is told.
#[derive(Default)]
struct FakeMailer {
    given: Vec<Given>,
    failing: BTreeMap<String, String>,
}

impl FakeMailer {
    /// Makes every send to `address` fail with `error`.
    fn fail_for(&mut self, address: &str, error: &str) {
        self.failing.insert(address.to_owned(), error.to_owned());
    }

    /// What was given for `address`, in order.
    fn to(&self, address: &str) -> Vec<&Given> {
        self.given
            .iter()
            .filter(|given| given.to == address)
            .collect()
    }

    /// The addresses of every send, in order.
    fn addresses(&self) -> Vec<&str> {
        self.given.iter().map(|given| given.to.as_str()).collect()
    }

    /// Every send to an address other than an admin's.
    fn to_recipients(&self) -> Vec<&Given> {
        self.given
            .iter()
            .filter(|given| given.to != ADMIN && given.to != ADMIN_TWO)
            .collect()
    }
}

impl Mailer for FakeMailer {
    fn send(&mut self, to: &EmailAddress, subject: &str, text: &str) -> Result<(), String> {
        let address = to.expose().to_owned();
        let outcome = self
            .failing
            .get(&address)
            .map_or(Ok(()), |e| Err(e.clone()));
        self.given.push(Given {
            to: address,
            subject: subject.to_owned(),
            text: text.to_owned(),
        });
        outcome
    }
}

/// A `MemoryStore` that keeps the `META` items too and can be emptied, as the rehearsal's tests
/// wrap it, so that `rehearsal_lambda::run_step` can fill it.
#[derive(Default)]
struct Memory {
    store: MemoryStore,
    metas: BTreeMap<SearchId, (CruiseLine, String)>,
}

impl Store for Memory {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, MemoryError> {
        self.store.search_state(search)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
        self.store.latest_versions(keys)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, MemoryError> {
        self.store.version(key, number)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, MemoryError> {
        self.store.check(search, day)
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), MemoryError> {
        self.store.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, MemoryError> {
        self.store.put_check_if_absent(search, check)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
        self.store.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, MemoryError> {
        self.store.changes(search)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, MemoryError> {
        self.store.versions(key)
    }
}

impl SailingIds for Memory {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, MemoryError> {
        self.store.sailing_id(key)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, MemoryError> {
        self.store.sailing_lookup(id)
    }
}

impl SailingIdStore for Memory {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, MemoryError> {
        self.store.put_sailing_lookup(id, key)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, MemoryError> {
        self.store.put_sailing_id(key, id)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), MemoryError> {
        self.store.delete_sailing_lookup(id)
    }

    fn unsettled_sailing_id(key: &SailingKey) -> MemoryError {
        MemoryStore::unsettled_sailing_id(key)
    }
}

impl SearchStore for Memory {
    fn put_search(
        &mut self,
        search: &SearchId,
        cruise_line: CruiseLine,
        search_url: &str,
    ) -> Result<(), MemoryError> {
        self.metas
            .insert(search.clone(), (cruise_line, search_url.to_owned()));
        Ok(())
    }
}

impl RehearsalStore for Memory {
    fn empty(&mut self) -> Result<usize, MemoryError> {
        let count = self.store.writes() + self.metas.len();
        *self = Self::default();
        Ok(count)
    }
}

// The days, the sailings, the people and the watch.

fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("A real date")
}

/// 10:30 UTC on the December day, after the last scheduled check.
fn run_at(of_month: u8) -> UtcSeconds {
    UtcSeconds(FIRST_DAY_SECONDS + (i64::from(of_month) - 1) * 86_400 + 37_800)
}

fn time(text: &str) -> TimeOfDay {
    text.parse().expect("A real time")
}

/// A sailing departing in January 2028 that calls at Oranjestad, Aruba, leaving at
/// `aruba_departure`.
fn sailing(
    line: CruiseLine,
    ship: &str,
    departs: u8,
    code: &str,
    aruba_departure: &str,
) -> Sailing {
    let departure = Date::new(2028, 1, departs).expect("A real date");
    let next = departure.add_days(1).expect("A real date");
    Sailing {
        cruise_line: line,
        ship: ship.to_owned(),
        departure,
        itinerary: Itinerary {
            code: code.to_owned(),
            title: "12 Night Southern Caribbean".to_owned(),
        },
        days: vec![
            Day::port(
                departure,
                Port {
                    name: "Fort Lauderdale, Florida".to_owned(),
                    arrival: None,
                    departure: Some(time("16:00")),
                },
            ),
            Day::port(
                next,
                Port {
                    name: "Oranjestad, Aruba".to_owned(),
                    arrival: Some(time("08:00")),
                    departure: Some(time(aruba_departure)),
                },
            ),
        ],
    }
}

/// Celebrity's sailing, leaving Oranjestad at `aruba_departure`.
fn eclipse(aruba_departure: &str) -> Sailing {
    sailing(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        17,
        "EC12D059",
        aruba_departure,
    )
}

/// Norwegian's sailing, leaving Oranjestad at `aruba_departure`.
fn joy(aruba_departure: &str) -> Sailing {
    sailing(
        CruiseLine::Norwegian,
        "Norwegian Joy",
        31,
        "JOY9MIA",
        aruba_departure,
    )
}

fn failed(detail: &str) -> CheckOutcome {
    CheckOutcome::Failed(Failure {
        reason: FailureReason::Refused,
        detail: detail.to_owned(),
    })
}

fn address(text: &str) -> EmailAddress {
    EmailAddress::new(text).expect("A real address")
}

fn watch_id(text: &str) -> WatchId {
    WatchId::new(text).expect("A real id")
}

/// The test watch: both rehearsal searches' URLs, and two recipients.
fn family_watch(celebrity_url: &str) -> Watch {
    Watch::new(
        watch_id("family"),
        TITLE,
        vec![
            WatchSearch::new(CruiseLine::Celebrity, celebrity_url).expect("A Celebrity URL"),
            WatchSearch::new(CruiseLine::Norwegian, REHEARSAL_NORWEGIAN_URL)
                .expect("A Norwegian URL"),
        ],
        Audience::Recipients(vec![
            Recipient::new(address(FIRST), Some("Asia/Tokyo".to_owned())).expect("A recipient"),
            Recipient::new(address(SECOND), Some("Europe/Berlin".to_owned())).expect("A recipient"),
        ]),
    )
    .expect("A real watch")
}

/// Why [`Users`] was told to fail a read. Its text holds an address, as a store's might, so that
/// a test can show the notifier hides it.
#[derive(Debug)]
/// A failed read, whose text names the item, `USER#<id>`, as `store::DynamoStore`'s does, and an
/// address, so that a test can show neither reaches the answer.
struct UsersDown(UserId);

impl fmt::Display for UsersDown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "The item \"USER#{}\" cannot be read for {DOWN_ADDRESS} just now",
            self.0
        )
    }
}

impl std::error::Error for UsersDown {}

/// The address [`UsersDown`]'s text holds.
const DOWN_ADDRESS: &str = "leak@example.com";

/// An [`AccountStore`] over `MemoryAccountStore` that counts every read of a user and fails them
/// all when told to, so that a test can show which watches read a user, and which do not.
struct Users {
    inner: MemoryAccountStore,
    reads: Cell<usize>,
    down: bool,
    /// The users whose reads alone fail.
    down_for: Vec<UserId>,
    /// Whether the admins' `Query` fails.
    admins_down: bool,
}

impl Users {
    fn new() -> Self {
        Self {
            inner: MemoryAccountStore::new(),
            reads: Cell::new(0),
            down: false,
            down_for: Vec::new(),
            admins_down: false,
        }
    }

    /// A store whose every read fails, with an error text that holds an address.
    fn down() -> Self {
        Self {
            down: true,
            ..Self::new()
        }
    }

    /// How many users have been asked for.
    fn reads(&self) -> usize {
        self.reads.get()
    }

    /// Makes an admin with `email`, in `zone`, as `POST /login` marks one: the user's flag and the
    /// admins' item (E0.9-T01-S03).
    fn make_admin(&mut self, subject: &str, email: &str, zone: Option<&str>) -> UserId {
        let id = self.make(subject, email);
        if let Some(zone) = zone {
            let zone = TimeZone::new(zone).expect("A zone");
            self.inner
                .set_time_zone(&id, Some(&zone))
                .expect("The zone is set");
        }
        self.inner
            .set_admin(&id, true)
            .expect("The admin is marked");
        id
    }

    /// Makes a user with `email` for the Clerk-like subject `subject` and no time zone.
    fn make(&mut self, subject: &str, email: &str) -> UserId {
        let identity = Identity::clerk(subject).expect("An identity");
        match self
            .inner
            .make_user(&identity, &address(email))
            .expect("The user is made")
        {
            MadeUser::Made(user) => *user.id(),
            MadeUser::Existing(id) => id,
        }
    }
}

impl AccountStore for Users {
    type Error = UsersDown;

    fn user_for_identity(&self, _: &Identity) -> Result<Option<User>, UsersDown> {
        unreachable!("The notifier reads a user by its id only")
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, UsersDown> {
        self.reads.set(self.reads.get() + 1);
        if self.down || self.down_for.contains(id) {
            return Err(UsersDown(*id));
        }
        self.inner.user(id).map_err(|_| UsersDown(*id))
    }

    fn make_user(&mut self, _: &Identity, _: &EmailAddress) -> Result<MadeUser, UsersDown> {
        unreachable!("The notifier makes no user")
    }

    fn refresh_email(&mut self, _: &UserId, _: &EmailAddress) -> Result<Option<User>, UsersDown> {
        unreachable!("The notifier changes no user")
    }

    fn set_time_zone(
        &mut self,
        _: &UserId,
        _: Option<&TimeZone>,
    ) -> Result<Option<User>, UsersDown> {
        unreachable!("The notifier changes no user")
    }

    fn set_admin(&mut self, _: &UserId, _: bool) -> Result<Option<User>, UsersDown> {
        unreachable!("The notifier changes no user")
    }

    fn admins(&self) -> Result<Vec<UserId>, UsersDown> {
        let ids = self.inner.admins().expect("The memory store reads");
        if self.admins_down {
            return Err(UsersDown(
                ids.first().copied().unwrap_or_else(UserId::random),
            ));
        }
        // The table's order is not promised: give them back reversed, so that the notifier's own
        // order is what a test sees.
        Ok(ids.into_iter().rev().collect())
    }

    fn list_user(&mut self, _: &UserId) -> Result<(), UsersDown> {
        unreachable!("The notifier lists no user")
    }

    fn users(&self) -> Result<Vec<UserId>, UsersDown> {
        unreachable!("The notifier reads no list of users")
    }
}

/// Everything a day's run reads and writes, with the rehearsal's two searches configured and one
/// admin, [`ADMIN`], in `Asia/Tokyo`.
struct World {
    history: MemoryStore,
    watches: MemoryWatchStore,
    users: Users,
    mailer: FakeMailer,
    searches: Vec<ConfiguredSearch>,
    web_origin: Option<WebOrigin>,
    /// The sailings' ids a run reads, when they are not `history`'s own.
    live: Option<MemoryStore>,
    /// The settings a run is given (E0.9-T02-S03): the defaults, no line paused, unless a test
    /// says otherwise.
    settings: Result<Settings, String>,
}

impl World {
    /// A world holding the test watch.
    fn new() -> Self {
        let mut watches = MemoryWatchStore::new();
        watches.put_watch(family_watch(REHEARSAL_CELEBRITY_URL));
        let mut users = Users::new();
        users.make_admin("admin", ADMIN, Some("Asia/Tokyo"));
        Self {
            history: MemoryStore::new(),
            watches,
            users,
            mailer: FakeMailer::default(),
            searches: rehearsal_searches().expect("The rehearsal's two searches"),
            web_origin: None,
            live: None,
            settings: Ok(Settings::default()),
        }
    }

    /// Pauses `lines` in the settings a run is given.
    fn pause(&mut self, lines: &[CruiseLine]) {
        self.settings = Ok(Settings::new(Some(7), lines.iter().copied()).expect("Valid settings"));
    }

    /// The configured Celebrity search's id.
    fn celebrity_id(&self) -> SearchId {
        self.searches[0].id.clone()
    }

    /// The configured Norwegian search's id.
    fn norwegian_id(&self) -> SearchId {
        self.searches[1].id.clone()
    }

    /// Records the check of the search at `index` (0 Celebrity, 1 Norwegian) for the December day.
    fn check(&mut self, index: usize, of_month: u8, outcome: CheckOutcome) {
        let minutes_after_ten = [0, 900][index];
        let check = Check {
            day: day(of_month),
            read_at: UtcSeconds(
                FIRST_DAY_SECONDS + (i64::from(of_month) - 1) * 86_400 + 36_000 + minutes_after_ten,
            ),
            requests: 1,
            elapsed_ms: None,
            outcome,
        };
        record_check(&mut self.history, &self.searches[index].id, &check)
            .expect("The check is recorded");
    }

    /// Both searches read, Celebrity's with `eclipse` leaving Oranjestad at `celebrity`, and
    /// Norwegian's at `norwegian`.
    fn read(&mut self, of_month: u8, celebrity: &str, norwegian: &str) {
        self.check(0, of_month, CheckOutcome::Read(vec![eclipse(celebrity)]));
        self.check(1, of_month, CheckOutcome::Read(vec![joy(norwegian)]));
    }

    /// The baseline on December 2: each search lists its one sailing as first read.
    fn baseline(&mut self) {
        self.read(2, "23:00", "20:00");
    }

    /// The notifier's day run for the December day, with the world's admins and settings.
    fn run(&mut self, of_month: u8) -> NotifierResponse {
        let run = Run {
            day: day(of_month),
            mode: Mode::Day,
            searches: self.searches.clone(),
            now: run_at(of_month),
            web_origin: self.web_origin.clone(),
        };
        notify(
            &run,
            &self.settings,
            &self.history,
            &mut self.watches,
            &self.users,
            self.live.as_ref().unwrap_or(&self.history),
            &mut self.mailer,
        )
    }

    /// The notifier's day run for the December day with the world's admins, the day's searches read
    /// from the watches, as the deployed function reads them (E0.7-T02-S02), not configured.
    fn run_from_watches(&mut self, of_month: u8) -> NotifierResponse {
        let run =
            days_run(&self.watches, day(of_month), run_at(of_month)).expect("The watches are read");
        notify(
            &run,
            &self.settings,
            &self.history,
            &mut self.watches,
            &self.users,
            &self.history,
            &mut self.mailer,
        )
    }

    /// The result stored on the test watch's December day, if there is one.
    fn stored(&self, of_month: u8) -> Option<DayResult> {
        self.watches
            .day_record(&watch_id("family"), day(of_month))
            .and_then(|record| record.result.clone())
    }
}

// Sailing links (E0.8-T01-S03), by the data table's id (E0.8-T06-S01).

#[test]
fn a_days_run_with_a_web_origin_links_each_sailing_by_its_id_and_without_one_does_not() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "22:00", "20:00");
    world.run(3);
    assert!(!world.mailer.given[0].text.contains("/sailings/"));
    let without = world.mailer.given[0].text.clone();

    let mut world = World::new();
    world.web_origin = Some(WebOrigin::parse("https://example.com/").expect("An origin"));
    world.baseline();
    world.read(3, "22:00", "20:00");
    let response = world.run(3);
    let id = world
        .history
        .sailing_id(&eclipse("22:00").key())
        .expect("Readable")
        .expect("The check made the sailing's id");
    let link = format!("https://example.com/sailings/{id}");
    let text = &world.mailer.given[0].text;
    assert!(
        text.contains(&format!(
            "departs 2028-01-17: 12 Night Southern Caribbean (EC12D059)\n{link}\n"
        )),
        "{text}"
    );
    let stripped: Vec<&str> = text.lines().filter(|line| *line != link).collect();
    assert_eq!(stripped.join("\n") + "\n", without);
    assert_eq!(response.watches[0].unlinked, 0);
}

#[test]
fn a_sailing_with_no_id_in_the_data_table_is_sent_unlinked_with_a_warning() {
    let mut world = World::new();
    world.web_origin = Some(WebOrigin::parse("https://example.com").expect("An origin"));
    world.baseline();
    world.read(3, "22:00", "20:00");
    // A data table that holds no id for the sailing, as for a sailing no check has listed yet.
    world.live = Some(MemoryStore::new());
    let response = world.run(3);
    let text = &world.mailer.given[0].text;
    assert!(!text.contains("/sailings/"), "{text}");
    assert!(text.contains("Changed: Celebrity Eclipse"), "{text}");
    assert_eq!(response.watches[0].unlinked, 1);
    // The count is not in the answer, whose shape is unchanged.
    let report = watch_report(&answer(&response), 0).clone();
    assert!(report.get("unlinked").is_none(), "{report}");
}

#[test]
fn an_id_that_cannot_be_read_leaves_the_sailing_unlinked_and_the_summary_is_still_sent() {
    let mut world = World::new();
    world.web_origin = Some(WebOrigin::parse("https://example.com").expect("An origin"));
    world.baseline();
    world.read(3, "22:00", "20:00");
    // A data table whose ids cannot be read: the memory store's reads never fail.
    let run = Run {
        day: day(3),
        mode: Mode::Day,
        searches: world.searches.clone(),
        now: run_at(3),
        web_origin: world.web_origin.clone(),
    };
    let response = notify(
        &run,
        &world.settings,
        &world.history,
        &mut world.watches,
        &world.users,
        &IdsDown,
        &mut world.mailer,
    );
    let text = &world.mailer.given[0].text;
    assert!(!text.contains("/sailings/"), "{text}");
    assert!(text.contains("Changed: Celebrity Eclipse"), "{text}");
    let report = watch_report(&answer(&response), 0).clone();
    assert_eq!(report["outcome"], "sent", "{report}");
    assert!(world.stored(3).is_some(), "The watch's day is claimed");
    // Counted as a read failure, apart from a missing id, and in neither case in the answer.
    assert_eq!(response.watches[0].unread_ids, 1);
    assert_eq!(response.watches[0].unlinked, 0);
    assert!(report.get("unreadIds").is_none(), "{report}");
    assert!(report.get("unread_ids").is_none(), "{report}");
}

/// A data table whose sailings' ids cannot be read.
struct IdsDown;

impl Store for IdsDown {
    type Error = MemoryError;

    fn search_state(&self, _: &SearchId) -> Result<SearchState, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn latest_versions(
        &self,
        _: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn version(&self, _: &SailingKey, _: u32) -> Result<Option<Version>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn check(&self, _: &SearchId, _: Date) -> Result<Option<CheckRecord>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn put(&mut self, _: &SearchId, _: &Write) -> Result<(), MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn put_check_if_absent(&mut self, _: &SearchId, _: &CheckRecord) -> Result<bool, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn checks(&self, _: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn changes(&self, _: &SearchId) -> Result<Vec<Change>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn versions(&self, _: &SailingKey) -> Result<Vec<Version>, MemoryError> {
        Err(MemoryError::CutOff)
    }
}

impl SailingIds for IdsDown {
    fn sailing_id(&self, _: &SailingKey) -> Result<Option<Uuid>, MemoryError> {
        Err(MemoryError::CutOff)
    }

    fn sailing_lookup(&self, _: Uuid) -> Result<Option<SailingKey>, MemoryError> {
        Err(MemoryError::CutOff)
    }
}

/// The links of an email: each line under the web origin's `/sailings/`.
fn links_of(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("https://example.com/sailings/"))
        .collect()
}

#[test]
fn a_rehearsal_step_links_each_sailing_by_the_data_tables_id_never_its_own() {
    let origin = WebOrigin::parse("https://example.com").expect("An origin");
    // The rehearsal's own table, whose ids no link MAY name, and a data table holding an id of its
    // own for each of the same sailings.
    let mut rehearsal = Memory::default();
    for number in 1..=2 {
        let step = rehearsal_lambda::Step::new(number).expect("A step");
        run_step(&mut rehearsal, step).expect("The step returns an answer");
    }
    let mut live = MemoryStore::new();
    let mut expected = Vec::new();
    for key in rehearsal.store.sailing_lookups().into_values() {
        let id = history::ensure_sailing_id(&mut live, &key)
            .expect("Made")
            .id();
        expected.push(format!("https://example.com/sailings/{id}"));
    }
    let (ran, _) = rehearse_with_ids(2, Some(&origin), &live);
    let step = &ran[1];
    let subject = rehearsal_subject(&format!("{REHEARSAL_TITLE}: 3 changes on 2026-12-02"));
    let text = &the_email(step, &subject).text;
    let links = links_of(text);
    assert_eq!(links.len(), 3, "{text}");
    for link in links {
        assert!(expected.iter().any(|want| want == link), "{link}");
    }
    assert_eq!(step.unlinked, [0]);
    let (plain, _) = rehearse(2);
    assert!(!the_email(&plain[1], &subject).text.contains("/sailings/"));
}

#[test]
fn a_rehearsal_sailing_the_data_table_lacks_is_unlinked_with_a_warning() {
    let origin = WebOrigin::parse("https://example.com").expect("An origin");
    let (ran, _) = rehearse_with_origin(2, Some(&origin));
    let step = &ran[1];
    let subject = rehearsal_subject(&format!("{REHEARSAL_TITLE}: 3 changes on 2026-12-02"));
    let text = &the_email(step, &subject).text;
    assert!(links_of(text).is_empty(), "{text}");
    assert_eq!(step.unlinked, [3]);
}

// Reading an answer.

fn answer(response: &NotifierResponse) -> Value {
    serde_json::to_value(response).expect("The answer is JSON")
}

static NULL: Value = Value::Null;

/// `value[key]`, with a key that is left out read as `null`.
fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}

fn watch_report(answer: &Value, at: usize) -> &Value {
    &answer["watches"].as_array().expect("A list of watches")[at]
}

fn search_report(answer: &Value, at: usize) -> &Value {
    &answer["searches"].as_array().expect("A list of searches")[at]
}

/// No address, of a recipient or an admin, is in the answer (D92).
fn assert_no_address(answer: &Value) {
    let text = serde_json::to_string(answer).expect("The answer is text");
    assert!(!text.contains('@'), "The answer holds an address: {text}");
    assert!(!text.contains("example.com"), "{text}");
}

fn sends_of(first: bool, second: bool) -> Vec<SendResult> {
    let mut sends = Vec::new();
    for (position, ok) in [(1, first), (2, second)] {
        if ok {
            sends.push(SendResult::succeeded(position));
        }
    }
    sends
}

// A watch's day.

#[test]
fn a_change_on_one_search_sends_one_summary_to_each_recipient_in_order() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "22:00", "20:00");
    let response = world.run(3);
    let subject = "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-03";

    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    for given in &world.mailer.given {
        assert_eq!(given.subject, subject);
        assert!(
            given.text.contains("Changes found on 2026-12-03, UTC."),
            "{}",
            given.text
        );
        assert!(
            given
                .text
                .contains("Oranjestad, Aruba: departs 10:00pm, was 11:00pm"),
            "{}",
            given.text
        );
    }
    assert_eq!(world.mailer.given[0].text, world.mailer.given[1].text);

    let answer = answer(&response);
    assert_eq!(answer["day"], "2026-12-03");
    assert_eq!(answer["mode"], "day");
    assert_eq!(field(&answer, "step"), &Value::Null);
    let report = watch_report(&answer, 0);
    assert_eq!(report["position"], 1);
    assert_eq!(report["id"], "family");
    assert_eq!(report["alreadyClaimed"], false);
    assert_eq!(report["outcome"], "sent");
    assert_eq!(report["subject"], subject);
    assert_eq!(
        report["sends"],
        json!([
            { "recipient": 1, "ok": true, "error": null },
            { "recipient": 2, "ok": true, "error": null },
        ])
    );
    assert_eq!(field(report, "error"), &Value::Null);
    assert_eq!(answer["watches"].as_array().expect("A list").len(), 1);
    assert_no_address(&answer);

    assert_eq!(
        world.stored(3),
        Some(
            DayResult::new(
                DayOutcome::Sent,
                Some(subject.to_owned()),
                sends_of(true, true)
            )
            .expect("A result")
        )
    );
}

#[test]
fn each_search_is_reported_in_configured_order_with_its_state() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "22:00", "20:00");
    let response = world.run(3);
    let answer = answer(&response);

    let searches = answer["searches"].as_array().expect("A list of searches");
    assert_eq!(searches.len(), 2);
    for (index, id) in [world.celebrity_id(), world.norwegian_id()]
        .iter()
        .enumerate()
    {
        let report = &searches[index];
        assert_eq!(report["index"], index);
        assert_eq!(report["id"], id.as_str());
        assert_eq!(report["decision"], "decided");
        assert_eq!(report["state"], "healthy");
        assert_eq!(field(report, "reason"), &Value::Null);
        assert_eq!(field(report, "alert"), &Value::Null);
        assert_eq!(field(report, "error"), &Value::Null);
    }
    assert_eq!(answer["admins"]["outcome"], "quiet");
    assert_eq!(answer["admins"]["alerts"], 0);
    assert_eq!(answer["admins"]["alreadyClaimed"], false);
}

#[test]
fn a_day_of_reads_with_no_change_is_quiet_and_sends_nothing() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "23:00", "20:00");
    let response = world.run(3);

    assert!(world.mailer.given.is_empty());
    let answer = answer(&response);
    let report = watch_report(&answer, 0);
    assert_eq!(report["outcome"], "quiet");
    assert_eq!(report["alreadyClaimed"], false);
    assert_eq!(field(report, "subject"), &Value::Null);
    assert_eq!(report["sends"], json!([]));
    assert_eq!(
        world.stored(3),
        Some(DayResult::new(DayOutcome::Quiet, None, Vec::new()).expect("A result"))
    );
    assert_no_address(&answer);
}

#[test]
fn a_failed_search_and_no_change_sends_the_users_nothing_but_alerts_the_admin() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("detail-secret-xyz"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let response = world.run(3);

    assert!(world.mailer.to_recipients().is_empty());
    let answer = answer(&response);
    let report = watch_report(&answer, 0);
    assert_eq!(report["outcome"], "failures_only");
    assert_eq!(report["sends"], json!([]));
    assert_eq!(
        world.stored(3),
        Some(DayResult::new(DayOutcome::FailuresOnly, None, Vec::new()).expect("A result"))
    );

    // The admins' alert covers it (D9): one email, which holds the detail, and an answer which
    // does not.
    let to_admin = world.mailer.to(ADMIN);
    assert_eq!(to_admin.len(), 1);
    assert_eq!(
        to_admin[0].subject,
        "ItineraryWatch: 1 search alert on 2026-12-03"
    );
    assert!(to_admin[0].text.contains("Celebrity: started failing."));
    assert!(to_admin[0].text.contains("detail-secret-xyz"));
    let celebrity = search_report(&answer, 0);
    assert_eq!(celebrity["decision"], "decided");
    assert_eq!(celebrity["state"], "failing");
    assert_eq!(celebrity["reason"], "refused");
    assert_eq!(celebrity["alert"], "started_failing");
    assert_eq!(answer["admins"]["outcome"], "sent");
    assert_eq!(answer["admins"]["alerts"], 1);
    assert_eq!(answer["admins"]["ok"], true);
    assert_no_address(&answer);
    assert!(
        !serde_json::to_string(&answer)
            .expect("Text")
            .contains("detail-secret-xyz"),
        "A failure's detail is not in the answer"
    );
}

#[test]
fn a_search_with_no_check_and_no_change_is_failures_only() {
    let mut world = World::new();
    world.baseline();
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let response = world.run(3);

    assert!(world.mailer.to_recipients().is_empty());
    let answer = answer(&response);
    assert_eq!(watch_report(&answer, 0)["outcome"], "failures_only");
    assert_eq!(
        world.stored(3),
        Some(DayResult::new(DayOutcome::FailuresOnly, None, Vec::new()).expect("A result"))
    );
    let celebrity = search_report(&answer, 0);
    assert_eq!(celebrity["state"], "failing");
    assert_eq!(celebrity["reason"], "no_check");
    assert_eq!(celebrity["alert"], "started_failing");
}

#[test]
fn a_url_the_checker_does_not_check_is_listed_as_not_checked_beside_a_changed_one() {
    let mut world = World::new();
    world.watches.put_watch(family_watch(OTHER_CELEBRITY_URL));
    world.baseline();
    world.read(3, "23:00", "22:00");
    let response = world.run(3);

    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    let text = &world.mailer.given[0].text;
    assert_eq!(
        world.mailer.given[0].subject,
        "ItineraryWatch: Caribbean 2028: 1 change on 2026-12-03"
    );
    assert!(
        text.contains(
            "Not checked today:\n- Celebrity: this search is not one ItineraryWatch checks yet.\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("Oranjestad, Aruba: departs 10:00pm, was 8:00pm"),
        "{text}"
    );
    assert!(
        !text.contains(OTHER_CELEBRITY_URL),
        "No section for it: {text}"
    );
    let answer = answer(&response);
    assert_eq!(watch_report(&answer, 0)["outcome"], "sent");
    assert_no_address(&answer);
}

#[test]
fn a_search_with_no_check_is_not_checked_in_a_summary_and_alerts_the_admin() {
    let mut world = World::new();
    world.baseline();
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    let response = world.run(3);

    let to_recipients = world.mailer.to_recipients();
    assert_eq!(to_recipients.len(), 2);
    assert!(
        to_recipients[0]
            .text
            .contains("Not checked today:\n- Celebrity: no check ran today.\n"),
        "{}",
        to_recipients[0].text
    );

    let to_admin = world.mailer.to(ADMIN);
    assert_eq!(to_admin.len(), 1);
    assert_eq!(
        to_admin[0].subject,
        "ItineraryWatch: 1 search alert on 2026-12-03"
    );
    assert!(to_admin[0].text.contains("Celebrity: started failing."));
    assert!(
        to_admin[0].text.contains("(no_check)"),
        "{}",
        to_admin[0].text
    );
    assert!(to_admin[0].text.contains("No check ran on 2026-12-03."));

    let answer = answer(&response);
    let celebrity = search_report(&answer, 0);
    assert_eq!(celebrity["reason"], "no_check");
    assert_eq!(celebrity["alert"], "started_failing");
    assert_eq!(search_report(&answer, 1)["state"], "healthy");
    assert_eq!(answer["admins"]["outcome"], "sent");
    assert_eq!(answer["admins"]["alerts"], 1);
    assert_no_address(&answer);
}

#[test]
fn a_paused_lines_search_with_no_check_is_noted_as_paused_in_a_summary() {
    let mut world = World::new();
    world.baseline();
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    world.pause(&[CruiseLine::Celebrity]);
    let response = world.run(3);

    let to_recipients = world.mailer.to_recipients();
    assert_eq!(to_recipients.len(), 2);
    let text = &to_recipients[0].text;
    assert!(
        text.contains(
            "Not checked today:\n- Celebrity: not checked today (checks of this cruise line are \
             paused).\n"
        ),
        "{text}"
    );
    assert!(!text.contains("no check ran today"), "{text}");
    // The admins' alert does not decide a paused line's search (E0.9-T02-S02, D153).
    assert!(world.mailer.to(ADMIN).is_empty());
    let answer = answer(&response);
    assert_eq!(watch_report(&answer, 0)["outcome"], "sent");
    assert_eq!(search_report(&answer, 0)["decision"], "paused");
    assert_eq!(search_report(&answer, 0)["alert"], Value::Null);
    assert_no_address(&answer);
}

#[test]
fn a_paused_lines_search_that_was_checked_that_day_is_summarised_from_its_check() {
    let mut world = World::new();
    world.baseline();
    // Celebrity was queued before the pause and read, with a change; Norwegian's check failed.
    world.check(0, 3, CheckOutcome::Read(vec![eclipse("22:00")]));
    world.check(1, 3, failed("The site refused the request"));
    world.pause(&[CruiseLine::Celebrity, CruiseLine::Norwegian]);
    world.run(3);

    let to_recipients = world.mailer.to_recipients();
    assert_eq!(to_recipients.len(), 2);
    let text = &to_recipients[0].text;
    assert!(text.contains("Changed: Celebrity Eclipse"), "{text}");
    assert!(
        text.contains("- Norwegian: couldn't be checked today"),
        "{text}"
    );
    assert!(!text.contains("paused"), "{text}");
}

#[test]
fn a_line_that_is_not_paused_keeps_its_no_check_sentence() {
    let mut world = World::new();
    world.baseline();
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    world.pause(&[CruiseLine::Norwegian]);
    world.run(3);

    let text = &world.mailer.to_recipients()[0].text;
    assert!(
        text.contains("Not checked today:\n- Celebrity: no check ran today.\n"),
        "{text}"
    );
    assert!(!text.contains("paused"), "{text}");
}

#[test]
fn unreadable_settings_decide_and_send_the_summaries_exactly_as_before() {
    let mut world = World::new();
    world.baseline();
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    world.settings = Err("The settings could not be read".to_owned());
    let mut default_world = World::new();
    default_world.baseline();
    default_world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));

    let response = world.run(3);
    let expected = default_world.run(3);

    let to_recipients = world.mailer.to_recipients();
    assert_eq!(to_recipients.len(), 2);
    assert!(
        to_recipients[0]
            .text
            .contains("Not checked today:\n- Celebrity: no check ran today.\n"),
        "{}",
        to_recipients[0].text
    );
    assert!(!to_recipients[0].text.contains("paused"));
    let texts = |world: &World| -> Vec<(String, String)> {
        world
            .mailer
            .to_recipients()
            .iter()
            .map(|given| (given.subject.clone(), given.text.clone()))
            .collect()
    };
    assert_eq!(texts(&world), texts(&default_world));
    // The watches' answer is the same; the admins' alert is held (E0.9-T02-S02).
    let (answer, expected) = (answer(&response), answer(&expected));
    assert_eq!(answer["watches"], expected["watches"]);
    assert_eq!(answer["admins"]["outcome"], "no_settings");
    assert_eq!(expected["admins"]["outcome"], "sent");
}

#[test]
fn a_second_run_on_the_same_day_sends_nothing_and_returns_what_the_first_decided() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    let first = answer(&world.run(3));
    assert_eq!(world.mailer.given.len(), 3, "Two summaries and one alert");
    assert_eq!(watch_report(&first, 0)["outcome"], "sent");
    assert_eq!(first["admins"]["outcome"], "sent");

    let second = answer(&world.run(3));

    assert_eq!(world.mailer.given.len(), 3, "Nothing is sent again");
    let report = watch_report(&second, 0);
    assert_eq!(report["alreadyClaimed"], true);
    assert_eq!(report["outcome"], "sent");
    assert_eq!(report["subject"], watch_report(&first, 0)["subject"]);
    assert_eq!(report["sends"], watch_report(&first, 0)["sends"]);
    assert_eq!(second["admins"]["alreadyClaimed"], true);
    assert_eq!(second["admins"]["outcome"], "sent");
    assert_eq!(second["admins"]["subject"], first["admins"]["subject"]);
    for at in 0..2 {
        assert_eq!(search_report(&second, at)["decision"], "already_decided");
    }
    assert_no_address(&second);
}

#[test]
fn a_second_quiet_run_returns_quiet_claimed() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "23:00", "20:00");
    world.run(3);
    let second = answer(&world.run(3));

    assert!(world.mailer.given.is_empty());
    let report = watch_report(&second, 0);
    assert_eq!(report["alreadyClaimed"], true);
    assert_eq!(report["outcome"], "quiet");
}

#[test]
fn a_day_claimed_with_no_result_is_reported_and_never_sent() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "22:00", "20:00");
    let claim = world
        .watches
        .claim_day(&watch_id("family"), day(3), run_at(3))
        .expect("The store claims");
    assert_eq!(claim, Claim::Claimed);

    let response = world.run(3);

    assert!(world.mailer.to_recipients().is_empty());
    let answer = answer(&response);
    let report = watch_report(&answer, 0);
    assert_eq!(report["outcome"], "no_result");
    assert_eq!(report["alreadyClaimed"], true);
    assert_eq!(field(report, "subject"), &Value::Null);
    assert_eq!(report["sends"], json!([]));
    assert_eq!(
        world.stored(3),
        None,
        "No result is written on another's claim"
    );
    assert_no_address(&answer);
}

#[test]
fn an_owner_day_claimed_with_no_result_sends_no_alert() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let claim = world
        .watches
        .claim_owner_day(day(3), run_at(3))
        .expect("The store claims");
    assert_eq!(claim, OwnerClaim::Claimed);

    let response = world.run(3);

    assert!(world.mailer.to(ADMIN).is_empty());
    let answer = answer(&response);
    assert_eq!(answer["admins"]["outcome"], "no_result");
    assert_eq!(answer["admins"]["alreadyClaimed"], true);
    assert_eq!(watch_report(&answer, 0)["outcome"], "failures_only");
    assert_no_address(&answer);
}

#[test]
fn a_send_that_fails_for_one_recipient_does_not_stop_the_other() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "22:00", "20:00");
    world
        .mailer
        .fail_for(SECOND, &format!("Email address is not verified: {SECOND}"));
    let response = world.run(3);

    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    let answer = answer(&response);
    let report = watch_report(&answer, 0);
    assert_eq!(report["outcome"], "sent");
    let sends = json!([
        { "recipient": 1, "ok": true, "error": null },
        { "recipient": 2, "ok": false, "error": "Email address is not verified: <address>" },
    ]);
    assert_eq!(report["sends"], sends);
    assert_no_address(&answer);

    let stored = world.stored(3).expect("The result is stored");
    assert_eq!(stored.outcome(), DayOutcome::Sent);
    assert_eq!(
        stored.sends(),
        [
            SendResult::succeeded(1),
            SendResult::failed(2, "Email address is not verified: <address>"),
        ]
    );
    let text = serde_json::to_string(&stored).expect("The result is JSON");
    assert!(!text.contains(SECOND), "{text}");
    assert!(!text.contains('@'), "{text}");
}

#[test]
fn a_send_that_fails_for_the_admin_is_recorded_and_hidden() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    world
        .mailer
        .fail_for(ADMIN, &format!("Email address is not verified: {ADMIN}"));
    let response = world.run(3);

    let answer = answer(&response);
    assert_eq!(answer["admins"]["outcome"], "send_failed");
    assert_eq!(answer["admins"]["ok"], false);
    assert_eq!(answer["admins"]["error"], Value::Null);
    assert_eq!(
        answer["admins"]["sends"],
        json!([{"recipient": 1, "ok": false, "error": "Email address is not verified: <address>"}])
    );
    assert_no_address(&answer);

    // The admins' day records the failed send as `send_failed`, as a watch's day does (D103).
    let stored = world
        .watches
        .owner_day_record(day(3))
        .and_then(|record| record.result.clone())
        .expect("The admins' result is stored");
    assert_eq!(stored.outcome(), DayOutcome::SendFailed);
    assert!(!stored.sends()[0].ok());

    // Not sent again by a second run: the day is the first run's.
    let second = world.run(3);
    assert_eq!(world.mailer.to(ADMIN).len(), 1);
    let second = self::answer(&second);
    assert_eq!(second["admins"]["outcome"], "send_failed");
    assert_eq!(second["admins"]["alreadyClaimed"], true);
}

/// Day 3's Celebrity failure, Norwegian read, then day 4 with Celebrity still failing, after the
/// admins' day 3 was not delivered: day 4 MUST alert the admin again, and store the state then.
fn assert_the_next_day_alerts_again(world: &mut World) {
    assert_eq!(
        world
            .watches
            .alert_state(&world.celebrity_id())
            .expect("The state reads"),
        None,
        "An alerting search's state is not stored until its email is delivered"
    );
    assert_eq!(
        world
            .watches
            .alert_state(&world.norwegian_id())
            .expect("The state reads"),
        Some(AlertState::healthy(day(3))),
        "A state with no alert due is stored as the day is settled"
    );

    world.check(0, 4, failed("The site refused the request"));
    world.check(1, 4, CheckOutcome::Read(vec![joy("20:00")]));
    let fourth = answer(&world.run(4));
    let delivered: Vec<&Given> = world
        .mailer
        .to(ADMIN)
        .into_iter()
        .filter(|given| given.subject.ends_with("2026-12-04"))
        .collect();
    assert_eq!(delivered.len(), 1, "Day 4 tells the admin once");
    assert_eq!(
        delivered[0].subject,
        "ItineraryWatch: 1 search alert on 2026-12-04"
    );
    assert!(
        delivered[0].text.contains("Celebrity: started failing."),
        "{}",
        delivered[0].text
    );
    assert_eq!(fourth["admins"]["outcome"], "sent");
    assert_eq!(fourth["admins"]["alreadyClaimed"], false);
    assert_eq!(search_report(&fourth, 0)["decision"], "decided");
    assert_eq!(search_report(&fourth, 0)["alert"], "started_failing");
    assert_eq!(
        world
            .watches
            .alert_state(&world.celebrity_id())
            .expect("The state reads"),
        Some(AlertState::failing("refused", day(4), day(4), day(4)).expect("A failing state")),
        "Delivered on day 4, its state is stored"
    );
    assert_no_address(&fourth);
}

#[test]
fn a_failed_admin_send_stores_no_alerting_state_and_the_next_day_alerts_again() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    world
        .mailer
        .fail_for(ADMIN, &format!("Email address is not verified: {ADMIN}"));
    let third = answer(&world.run(3));
    assert_eq!(third["admins"]["outcome"], "send_failed");
    assert_eq!(search_report(&third, 0)["alert"], "started_failing");

    // A second run that day loses the claim: nothing is sent, and still nothing alerting stored.
    let again = answer(&world.run(3));
    assert_eq!(again["admins"]["alreadyClaimed"], true);
    assert_eq!(world.mailer.to(ADMIN).len(), 1);

    world.mailer.failing.clear();
    assert_the_next_day_alerts_again(&mut world);
    assert_eq!(world.mailer.to(ADMIN).len(), 2);
}

#[test]
fn a_lost_admins_claim_stores_no_alerting_state_and_the_next_day_alerts_again() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let claim = world
        .watches
        .claim_owner_day(day(3), run_at(3))
        .expect("The store claims");
    assert_eq!(claim, OwnerClaim::Claimed);
    let third = answer(&world.run(3));
    assert_eq!(third["admins"]["outcome"], "no_result");
    assert_eq!(third["admins"]["alreadyClaimed"], true);
    assert_eq!(search_report(&third, 0)["alert"], "started_failing");
    assert!(
        world.mailer.to(ADMIN).is_empty(),
        "A claim with no result is never sent again by itself"
    );

    assert_the_next_day_alerts_again(&mut world);
    assert_eq!(world.mailer.to(ADMIN).len(), 1);
}

#[test]
fn with_no_admin_nothing_is_claimed_sent_or_stored_and_the_next_day_alerts_again() {
    let mut world = World::new();
    world.users = Users::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let response = world.run(3);

    assert!(world.mailer.given.is_empty());
    let answer = answer(&response);
    assert_eq!(answer["admins"]["outcome"], "no_admin");
    assert_eq!(answer["admins"]["alerts"], 1);
    assert_eq!(answer["admins"]["admins"], 0);
    assert_eq!(answer["admins"]["sends"], json!([]));
    assert_eq!(answer["admins"]["ok"], Value::Null);
    assert_eq!(search_report(&answer, 0)["alert"], "started_failing");
    assert_eq!(watch_report(&answer, 0)["outcome"], "failures_only");
    assert!(
        world.watches.owner_day_record(day(3)).is_none(),
        "The admins' day is not claimed"
    );
    // No state at all is stored, alerting or not (D153).
    for id in [world.celebrity_id(), world.norwegian_id()] {
        assert_eq!(
            world.watches.alert_state(&id).expect("The state reads"),
            None
        );
    }

    // An admin who signs in by the next day is told then.
    world.users.make_admin("admin", ADMIN, Some("Asia/Tokyo"));
    world.check(0, 4, failed("The site refused the request"));
    world.check(1, 4, CheckOutcome::Read(vec![joy("20:00")]));
    let fourth = self::answer(&world.run(4));
    assert_eq!(fourth["admins"]["outcome"], "sent");
    assert_eq!(search_report(&fourth, 0)["alert"], "started_failing");
    assert_eq!(world.mailer.to(ADMIN).len(), 1);
}

#[test]
fn a_malformed_watch_is_one_error_and_the_good_one_beside_it_is_decided() {
    let mut world = World::new();
    world.watches.put_unreadable_watch(
        "bad-watch",
        "The item holds nobody@example.com and is not a watch",
    );
    world.baseline();
    world.read(3, "22:00", "20:00");
    let response = world.run(3);

    let answer = answer(&response);
    let watches = answer["watches"].as_array().expect("A list of watches");
    assert_eq!(watches.len(), 2);
    let bad = &watches[0];
    assert_eq!(bad["position"], 1);
    assert_eq!(bad["id"], "bad-watch");
    assert_eq!(bad["outcome"], "error");
    assert!(
        field(bad, "error")
            .as_str()
            .is_some_and(|sentence| !sentence.is_empty()),
        "A sentence says why"
    );
    assert_eq!(bad["sends"], json!([]));
    let good = &watches[1];
    assert_eq!(good["position"], 2);
    assert_eq!(good["id"], "family");
    assert_eq!(good["outcome"], "sent");
    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    assert_no_address(&answer);
    assert!(
        !serde_json::to_string(&answer)
            .expect("Text")
            .contains("nobody"),
        "The malformed item's address is hidden"
    );
}

// An owned watch (E0.7-T03-S02, D104): its owner's user is its one recipient.

/// The first user's address, which no v0.6 recipient and no admin shares.
const ANN: &str = "ann@example.com";

/// The second user's address.
const BO: &str = "bo@example.com";

/// An owned watch (E0.7-T01-S03) of `owner`, titled `title`: a `UUIDv4` id from the API's own
/// maker and the user's UUID as its owner, with the Celebrity rehearsal search, so that the day's
/// change on it would make a summary.
fn owned_watch(owner: UserId, title: &str) -> Watch {
    Watch::new(
        WatchId::random(),
        title,
        vec![
            WatchSearch::new(CruiseLine::Celebrity, REHEARSAL_CELEBRITY_URL)
                .expect("A Celebrity URL"),
        ],
        Audience::Owner(owner.to_uuid()),
    )
    .expect("An owned watch")
}

impl World {
    /// Stores a user at `email` and an owned watch of theirs titled `title`; the watch's id.
    fn owned_by(&mut self, subject: &str, email: &str, title: &str) -> WatchId {
        let user = self.users.make(subject, email);
        self.add_owned(user, title)
    }

    /// Stores an owned watch of `user`, whether or not a user item is stored; its id.
    fn add_owned(&mut self, user: UserId, title: &str) -> WatchId {
        let watch = owned_watch(user, title);
        let id = watch.id().clone();
        self.watches.put_watch(watch);
        id
    }

    /// The result stored on `watch`'s day `of_month`, if there is one.
    fn stored_for(&self, watch: &WatchId, of_month: u8) -> Option<DayResult> {
        self.watches
            .day_record(watch, day(of_month))
            .and_then(|record| record.result.clone())
    }
}

/// The report of the watch with `id` in an answer.
fn report_of<'a>(answer: &'a Value, id: &WatchId) -> &'a Value {
    answer["watches"]
        .as_array()
        .expect("A list of watches")
        .iter()
        .find(|report| report["id"] == id.as_str())
        .expect("The watch is reported")
}

/// A day on which the owned watches' Celebrity search changes, so that each makes a summary.
fn a_day_of_changes(world: &mut World) {
    world.baseline();
    world.read(3, "22:00", "20:00");
}

#[test]
fn an_owned_watch_is_sent_to_its_users_address_only() {
    let mut world = World::new();
    let id = world.owned_by("user_ann", ANN, "Ann's watch");
    a_day_of_changes(&mut world);
    let response = world.run(3);
    let answer = answer(&response);

    // One send, to the user's address, whatever any admin or v0.6 recipient holds.
    assert_eq!(world.mailer.to(ANN).len(), 1);
    assert!(world.mailer.to(ANN)[0].subject.contains("Ann's watch"));
    assert!(world.mailer.to(ADMIN).is_empty(), "Not to the admin");
    assert_eq!(
        world
            .mailer
            .addresses()
            .iter()
            .filter(|a| **a == ANN)
            .count(),
        1
    );
    // The v0.6 watch beside it goes to its own recipients, as before.
    assert_eq!(world.mailer.to(FIRST).len(), 1);
    assert_eq!(world.mailer.to(SECOND).len(), 1);
    assert_eq!(world.mailer.addresses().len(), 3);

    let report = report_of(&answer, &id);
    assert_eq!(report["outcome"], "sent");
    assert_eq!(report["alreadyClaimed"], false);
    assert_eq!(report["error"], Value::Null);
    assert_eq!(
        report["sends"],
        json!([{"recipient": 1, "ok": true, "error": null}])
    );
    assert_no_address(&answer);

    let stored = world.stored_for(&id, 3).expect("The result is stored");
    assert_eq!(stored.outcome(), DayOutcome::Sent);
    assert_eq!(stored.sends(), [SendResult::succeeded(1)]);
    let text = serde_json::to_string(&stored).expect("The result is JSON");
    assert!(!text.contains('@'), "{text}");

    // A second run the same day sends nothing and reports what the first decided.
    let again = answer_of(&mut world, 3);
    assert_eq!(world.mailer.addresses().len(), 3);
    let report = report_of(&again, &id);
    assert_eq!(report["alreadyClaimed"], true);
    assert_eq!(report["outcome"], "sent");
}

#[test]
fn two_users_watches_each_go_to_their_own_user_and_to_no_one_else() {
    let mut world = World::new();
    let ann = world.owned_by("user_ann", ANN, "Ann's watch");
    let bo = world.owned_by("user_bo", BO, "Bo's watch");
    a_day_of_changes(&mut world);
    let answer = answer(&world.run(3));

    let to_ann = world.mailer.to(ANN);
    let to_bo = world.mailer.to(BO);
    assert_eq!(to_ann.len(), 1);
    assert_eq!(to_bo.len(), 1);
    assert!(to_ann[0].subject.contains("Ann's watch"));
    assert!(!to_ann[0].subject.contains("Bo's watch"));
    assert!(to_bo[0].subject.contains("Bo's watch"));
    assert!(!to_bo[0].subject.contains("Ann's watch"));
    assert!(world.mailer.to(ADMIN).is_empty());
    for id in [&ann, &bo] {
        assert_eq!(report_of(&answer, id)["outcome"], "sent");
        assert_eq!(
            world.stored_for(id, 3).map(|r| r.outcome()),
            Some(DayOutcome::Sent)
        );
    }
    assert_no_address(&answer);
}

#[test]
fn an_owned_watch_whose_user_is_missing_is_an_error_unclaimed_and_the_others_are_decided() {
    let mut world = World::new();
    let ann = world.owned_by("user_ann", ANN, "Ann's watch");
    // A user whose item is gone, as one deleted by hand would be, and one never made.
    let gone = world.users.make("user_gone", "gone@example.com");
    let gone_watch = world.add_owned(gone, "Gone's watch");
    world.users.inner.remove_user(&gone);
    let never = world.add_owned(UserId::random(), "Never's watch");
    a_day_of_changes(&mut world);
    let answer = answer(&world.run(3));

    for id in [&gone_watch, &never] {
        let report = report_of(&answer, id);
        assert_eq!(report["outcome"], "error");
        assert_eq!(report["alreadyClaimed"], false);
        assert_eq!(report["sends"], json!([]));
        assert_eq!(field(report, "subject"), &Value::Null);
        let sentence = report["error"].as_str().expect("A sentence");
        assert!(sentence.contains("no user stored"), "{sentence}");
        assert!(
            world.watches.day_record(id, day(3)).is_none(),
            "Not claimed, so a later run decides it"
        );
    }
    // The others are decided: the user's watch and the v0.6 one.
    assert_eq!(report_of(&answer, &ann)["outcome"], "sent");
    assert_eq!(report_of(&answer, &watch_id("family"))["outcome"], "sent");
    assert_eq!(world.mailer.to(ANN).len(), 1);
    assert_eq!(world.mailer.to(FIRST).len(), 1);
    assert!(world.mailer.to("gone@example.com").is_empty());
    assert_no_address(&answer);
    let text = serde_json::to_string(&answer).expect("Text");
    assert!(!text.contains(&gone.to_string()), "No user's id: {text}");
}

#[test]
fn a_missing_user_is_an_error_on_a_quiet_day_too() {
    let mut world = World::new();
    let never = world.add_owned(UserId::random(), "Never's watch");
    world.baseline();
    world.read(3, "23:00", "20:00");
    let answer = answer(&world.run(3));
    assert_eq!(report_of(&answer, &never)["outcome"], "error");
    assert!(world.watches.day_record(&never, day(3)).is_none());
    assert_eq!(report_of(&answer, &watch_id("family"))["outcome"], "quiet");
}

#[test]
fn a_user_that_cannot_be_read_is_an_error_with_no_address_and_a_v0_6_watch_is_still_decided() {
    let mut world = World::new();
    world.users = Users::down();
    let user = UserId::random();
    let id = world.add_owned(user, "A user's watch");
    a_day_of_changes(&mut world);
    let answer = answer(&world.run(3));

    let report = report_of(&answer, &id);
    assert_eq!(report["outcome"], "error");
    let sentence = report["error"].as_str().expect("A sentence");
    assert!(sentence.contains("could not be read"), "{sentence}");
    assert!(
        !sentence.contains("USER#"),
        "The store's text is not in the sentence: {sentence}"
    );
    assert!(world.watches.day_record(&id, day(3)).is_none());
    assert_eq!(world.users.reads(), 1);
    assert_no_address(&answer);
    let text = serde_json::to_string(&answer).expect("Text");
    assert!(!text.contains("leak"), "{text}");
    assert!(!text.contains(&user.to_string()), "{text}");
    // The v0.6 watch is decided as before.
    assert_eq!(report_of(&answer, &watch_id("family"))["outcome"], "sent");
    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
}

#[test]
fn a_v0_6_watch_is_decided_as_before_and_its_decision_reads_no_user() {
    // The deployed notifier decides Terry's v0.6 watch (D110): with every user read failing, and
    // none stored, its sends, its stored day and its answer are what they are without any users.
    let mut with_failing_users = World::new();
    with_failing_users.users = Users::down();
    let mut without = World::new();
    // No admin in either, whose user the admins' alert would read (E0.9-T02-S02).
    without.users = Users::new();
    for world in [&mut with_failing_users, &mut without] {
        a_day_of_changes(world);
    }
    let before = answer(&without.run(3));
    let after = answer(&with_failing_users.run(3));
    assert_eq!(with_failing_users.users.reads(), 0, "No user was asked for");
    assert_eq!(without.users.reads(), 0);
    assert_eq!(before, after);
    assert_eq!(report_of(&after, &watch_id("family"))["outcome"], "sent");
    assert_eq!(
        with_failing_users.mailer.addresses(),
        without.mailer.addresses()
    );
    assert_eq!(with_failing_users.mailer.addresses(), [FIRST, SECOND]);
    assert_eq!(
        with_failing_users.stored(3).map(|result| result.outcome()),
        Some(DayOutcome::Sent)
    );
    // And the second run the same day reads none either.
    let again = answer_of(&mut with_failing_users, 3);
    assert_eq!(
        report_of(&again, &watch_id("family"))["alreadyClaimed"],
        true
    );
    assert_eq!(with_failing_users.users.reads(), 0);
}

#[test]
fn each_owned_watch_reads_its_user_once_and_a_v0_6_watch_none() {
    let mut world = World::new();
    world.owned_by("user_ann", ANN, "Ann's watch");
    world.owned_by("user_bo", BO, "Bo's watch");
    a_day_of_changes(&mut world);
    world.run(3);
    assert_eq!(
        world.users.reads(),
        3,
        "One read each for the two owned watches, and one for the one admin"
    );
}

// A watch whose every send failed records `send_failed` (E0.7-T03-S02, D103).

#[test]
fn an_owned_watch_whose_one_send_fails_records_send_failed_and_is_not_sent_again() {
    let mut world = World::new();
    let id = world.owned_by("user_ann", ANN, "Ann's watch");
    a_day_of_changes(&mut world);
    world
        .mailer
        .fail_for(ANN, &format!("Email address is not verified: {ANN}"));
    let answer = answer(&world.run(3));

    let report = report_of(&answer, &id);
    assert_eq!(report["outcome"], "send_failed");
    assert_eq!(report["error"], Value::Null);
    assert_eq!(
        report["sends"],
        json!([{"recipient": 1, "ok": false,
                "error": "Email address is not verified: <address>"}])
    );
    assert_ne!(
        report["subject"],
        Value::Null,
        "The summary was made, and tried"
    );
    assert_no_address(&answer);
    let stored = world.stored_for(&id, 3).expect("The result is stored");
    assert_eq!(stored.outcome(), DayOutcome::SendFailed);
    assert_eq!(stored.sends().len(), 1);
    assert!(!stored.sends()[0].ok());
    let text = serde_json::to_string(&stored).expect("The result is JSON");
    assert!(text.contains("\"send_failed\""), "{text}");
    assert!(!text.contains('@'), "{text}");

    // Not sent again by a second run: the day is the first run's, and it still says so.
    let again = answer_of(&mut world, 3);
    assert_eq!(world.mailer.to(ANN).len(), 1);
    let report = report_of(&again, &id);
    assert_eq!(report["alreadyClaimed"], true);
    assert_eq!(report["outcome"], "send_failed");
}

#[test]
fn a_v0_6_watch_whose_every_recipient_fails_records_send_failed() {
    let mut world = World::new();
    a_day_of_changes(&mut world);
    world.mailer.fail_for(FIRST, "Not verified");
    world.mailer.fail_for(SECOND, "Not verified either");
    let answer = answer(&world.run(3));

    // Both were tried, in order.
    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    let report = watch_report(&answer, 0);
    assert_eq!(report["outcome"], "send_failed");
    assert_eq!(report["sends"].as_array().expect("Sends").len(), 2);
    assert_eq!(report["sends"][0]["ok"], false);
    assert_eq!(report["sends"][1]["ok"], false);
    let stored = world.stored(3).expect("The result is stored");
    assert_eq!(stored.outcome(), DayOutcome::SendFailed);
    assert_eq!(stored.sends().len(), 2);
    assert_no_address(&answer);
}

#[test]
fn a_watch_with_one_send_that_worked_of_two_stays_sent() {
    for failing in [FIRST, SECOND] {
        let mut world = World::new();
        a_day_of_changes(&mut world);
        world.mailer.fail_for(failing, "Not verified");
        let answer = answer(&world.run(3));
        assert_eq!(watch_report(&answer, 0)["outcome"], "sent", "{failing}");
        assert_eq!(
            world.stored(3).map(|result| result.outcome()),
            Some(DayOutcome::Sent),
            "{failing}"
        );
    }
}

#[test]
fn a_day_with_nothing_to_send_is_never_send_failed() {
    let mut world = World::new();
    world.baseline();
    world.read(3, "23:00", "20:00");
    world.mailer.fail_for(FIRST, "Not verified");
    world.mailer.fail_for(SECOND, "Not verified");
    let answer = answer(&world.run(3));
    assert_eq!(watch_report(&answer, 0)["outcome"], "quiet");
    assert_eq!(world.mailer.addresses().len(), 0, "Nothing was sent");
    assert_eq!(
        world.stored(3).map(|result| result.outcome()),
        Some(DayOutcome::Quiet)
    );
}

/// The answer of another run.
fn answer_of(world: &mut World, of_month: u8) -> Value {
    answer(&world.run(of_month))
}

#[test]
fn a_watch_whose_summary_cannot_be_made_is_left_unclaimed_and_the_other_is_still_sent() {
    const THIRD: &str = "third@example.com";
    let mut world = World::new();
    // A title with a newline, which the watch crate keeps and the summary refuses; its id sorts
    // first, so the good watch is decided after it.
    let bad = Watch::new(
        watch_id("aa-bad"),
        "Bad\ntitle",
        vec![
            WatchSearch::new(CruiseLine::Celebrity, REHEARSAL_CELEBRITY_URL)
                .expect("A Celebrity URL"),
        ],
        Audience::Recipients(vec![
            Recipient::new(address(THIRD), None).expect("A recipient"),
        ]),
    )
    .expect("The watch crate keeps the title");
    world.watches.put_watch(bad);
    world.baseline();
    world.read(3, "22:00", "20:00");
    let response = world.run(3);

    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    let answer = answer(&response);
    let report = watch_report(&answer, 0);
    assert_eq!(report["id"], "aa-bad");
    assert_eq!(report["outcome"], "error");
    assert_eq!(report["alreadyClaimed"], false);
    assert_eq!(report["sends"], json!([]));
    assert!(
        world
            .watches
            .day_record(&watch_id("aa-bad"), day(3))
            .is_none(),
        "A watch that cannot be decided is not claimed, so a later run decides it"
    );
    assert_eq!(watch_report(&answer, 1)["outcome"], "sent");
    assert_no_address(&answer);
}

#[test]
fn a_claim_that_fails_sends_nothing_and_a_later_run_sends_it_once() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    world.watches.cut_off_after(0);
    let first = answer(&world.run(3));

    assert!(
        world.mailer.given.is_empty(),
        "Nothing is sent before a claim"
    );
    assert_eq!(watch_report(&first, 0)["outcome"], "error");
    assert_eq!(first["admins"]["outcome"], "error");
    assert_eq!(world.stored(3), None);
    assert!(world.watches.owner_day_record(day(3)).is_none());
    assert_eq!(
        world
            .watches
            .alert_state(&world.celebrity_id())
            .expect("The state reads"),
        None,
        "No state is stored while the admins' day is not settled"
    );
    assert_no_address(&first);

    // Once the store takes writes again, the day is decided once, and the alert is not lost.
    world.watches.reconnect();
    let second = answer(&world.run(3));
    assert_eq!(world.mailer.addresses(), [FIRST, SECOND, ADMIN]);
    assert_eq!(watch_report(&second, 0)["outcome"], "sent");
    assert_eq!(second["admins"]["outcome"], "sent");
    assert_eq!(search_report(&second, 0)["alert"], "started_failing");
    world.run(3);
    assert_eq!(world.mailer.given.len(), 3, "Nothing is sent again");
}

// The admins' alert, over four days.

#[test]
fn the_admin_is_alerted_once_when_a_search_starts_failing_and_again_when_it_recovers() {
    let mut world = World::new();
    world.baseline();

    // Day 3: Celebrity fails.
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    let third = answer(&world.run(3));
    assert_eq!(world.mailer.to(ADMIN).len(), 1);
    assert_eq!(search_report(&third, 0)["alert"], "started_failing");
    assert_eq!(third["admins"]["outcome"], "sent");
    assert_eq!(
        world
            .watches
            .alert_state(&world.celebrity_id())
            .expect("The state reads"),
        Some(AlertState::failing("refused", day(3), day(3), day(3)).expect("A failing state"))
    );
    assert_eq!(
        world
            .watches
            .alert_state(&world.norwegian_id())
            .expect("The state reads"),
        Some(AlertState::healthy(day(3)))
    );

    // Day 3 again: nothing is sent to anyone.
    let again = answer(&world.run(3));
    assert_eq!(world.mailer.given.len(), 1);
    assert_eq!(again["admins"]["alreadyClaimed"], true);
    assert_eq!(search_report(&again, 0)["decision"], "already_decided");

    // Day 4: still failing, with the admin told the day before, so no email (not yet 7 days).
    world.check(0, 4, failed("The site refused the request"));
    world.check(1, 4, CheckOutcome::Read(vec![joy("20:00")]));
    let fourth = answer(&world.run(4));
    assert_eq!(world.mailer.given.len(), 1);
    assert_eq!(fourth["admins"]["outcome"], "quiet");
    assert_eq!(fourth["admins"]["alreadyClaimed"], false);
    let celebrity = search_report(&fourth, 0);
    assert_eq!(celebrity["decision"], "decided");
    assert_eq!(celebrity["state"], "failing");
    assert_eq!(celebrity["reason"], "refused");
    assert_eq!(field(celebrity, "alert"), &Value::Null);

    // Day 5: Celebrity is read again.
    world.check(0, 5, CheckOutcome::Read(vec![eclipse("23:00")]));
    world.check(1, 5, CheckOutcome::Read(vec![joy("20:00")]));
    let fifth = answer(&world.run(5));
    let to_admin = world.mailer.to(ADMIN);
    assert_eq!(to_admin.len(), 2);
    assert_eq!(
        to_admin[1].subject,
        "ItineraryWatch: 1 search alert on 2026-12-05"
    );
    assert!(to_admin[1].text.contains("Celebrity: recovered."));
    assert!(
        to_admin[1]
            .text
            .contains("It had failed for 2 days, since 2026-12-03."),
        "{}",
        to_admin[1].text
    );
    let celebrity = search_report(&fifth, 0);
    assert_eq!(celebrity["state"], "healthy");
    assert_eq!(celebrity["alert"], "recovered");
    assert_eq!(fifth["admins"]["outcome"], "sent");
    assert_eq!(watch_report(&fifth, 0)["outcome"], "quiet");
    assert!(world.mailer.to_recipients().is_empty());
    assert_no_address(&fifth);
}

#[test]
fn the_admins_email_shows_a_check_in_the_admins_own_zone() {
    let mut world = World::new();
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    world.run(3);

    // Celebrity's check was made at 10:00am UTC, which is 7:00pm in Tokyo.
    let to_admin = world.mailer.to(ADMIN);
    assert!(
        to_admin[0].text.contains("Checked: 2026-12-03 7:00pm JST"),
        "{}",
        to_admin[0].text
    );
}

// The payload.

#[test]
fn an_empty_object_is_the_days_run_and_a_step_from_1_to_4_is_a_rehearsal() {
    assert_eq!(mode(&json!({})).expect("The day's run"), Mode::Day);
    for number in 1..=4 {
        let step = rehearsal_lambda::Step::new(number).expect("A step");
        assert_eq!(
            mode(&json!({ "rehearsal": number })).expect("A rehearsal"),
            Mode::Rehearsal(step)
        );
    }
}

#[test]
fn any_other_payload_is_refused_and_its_text_is_not_repeated() {
    for payload in [
        json!([]),
        json!("x"),
        json!(null),
        json!(5),
        json!(-1),
        json!(true),
        json!("2"),
        json!(2.0),
        json!({ "rehearsal": 0 }),
        json!({ "rehearsal": 5 }),
        json!({ "rehearsal": -1 }),
        json!({ "rehearsal": 256 }),
        json!({ "rehearsal": "2" }),
        json!({ "rehearsal": 2.0 }),
        json!({ "rehearsal": 2.5 }),
        json!({ "rehearsal": null }),
        json!({ "rehearsal": true }),
        json!({ "rehearsal": [2] }),
        json!({ "rehearsal": 1, "x": 1 }),
        json!({ "rehearsal": 1, "secret-key-zz": 1 }),
        json!({ "x": 1 }),
        json!({ "search": 0 }),
        json!({ "step": 2 }),
        json!({ "Rehearsal": 2 }),
        json!({ "secret-key-zz": 1 }),
        json!(["secret-value-zz"]),
        json!("secret-value-zz"),
    ] {
        let refused = mode(&payload).expect_err(&format!("{payload} is refused"));
        let text = format!("{refused:?}");
        assert!(!text.contains("secret-key-zz"), "{text}");
        assert!(!text.contains("secret-value-zz"), "{text}");
    }
}

// The rehearsal, end to end.

/// What one rehearsal step sent: each email's subject and text, and the answer.
struct StepRan {
    answer: Value,
    emails: Vec<Given>,
    /// Each watch's count of sailings sent without a link, which the answer does not hold.
    unlinked: Vec<usize>,
}

/// Steps 1 to `last` of the rehearsal in order, each followed by the notifier on the step's day,
/// with the rehearsal's watch store made fresh at step 1, as step 1 empties the table. Returns
/// what each step sent, and the watch store after the last.
fn rehearse(last: u8) -> (Vec<StepRan>, MemoryWatchStore) {
    rehearse_with_origin(last, None)
}

/// [`rehearse`], with the web origin the function's environment gives, and a data table that holds
/// no sailing's id.
fn rehearse_with_origin(
    last: u8,
    web_origin: Option<&WebOrigin>,
) -> (Vec<StepRan>, MemoryWatchStore) {
    rehearse_with_ids(last, web_origin, &MemoryStore::new())
}

/// [`rehearse_with_origin`], with `live` as the data table, whose ids each link names (D141, 3).
fn rehearse_with_ids(
    last: u8,
    web_origin: Option<&WebOrigin>,
    live: &MemoryStore,
) -> (Vec<StepRan>, MemoryWatchStore) {
    rehearse_with_users(last, web_origin, live, &|| {
        let mut users = Users::new();
        users.make_admin("admin", ADMIN, Some("Asia/Tokyo"));
        users
    })
}

/// [`rehearse_with_ids`], with the data table's users and admins made fresh by `users` for each
/// step.
fn rehearse_with_users(
    last: u8,
    web_origin: Option<&WebOrigin>,
    live: &MemoryStore,
    users: &dyn Fn() -> Users,
) -> (Vec<StepRan>, MemoryWatchStore) {
    let searches = rehearsal_searches().expect("The rehearsal's two searches");
    let mut history = Memory::default();
    let mut watches = MemoryWatchStore::new();
    let mut ran = Vec::new();
    for number in 1..=last {
        let step = rehearsal_lambda::Step::new(number).expect("A step");
        run_step(&mut history, step).expect("The step returns an answer");
        if number == 1 {
            watches = MemoryWatchStore::new();
        }
        let mut mailer = FakeMailer::default();
        let run = Run {
            day: step.day(),
            mode: Mode::Rehearsal(step),
            searches: searches.clone(),
            now: UtcSeconds(step.read_at().0 + 1800),
            web_origin: web_origin.cloned(),
        };
        // A rehearsal's watch has the admins as its recipients: each admin's user is read, once,
        // and no other user.
        let users = users();
        let response = notify(
            &run,
            &Ok(Settings::default()),
            &history,
            &mut watches,
            &users,
            live,
            &mut mailer,
        );
        assert_eq!(
            users.reads(),
            users.inner.admins().expect("Reads").len(),
            "A rehearsal reads its admins' users only"
        );
        ran.push(StepRan {
            answer: answer(&response),
            emails: mailer.given,
            unlinked: response
                .watches
                .iter()
                .map(|watch| watch.unlinked)
                .collect(),
        });
    }
    (ran, watches)
}

/// The rehearsal watch's title, as it heads each summary's subject.
const REHEARSAL_TITLE: &str = "Jan 2028 Caribbean";

/// A rehearsal email's subject: `Rehearsal: ItineraryWatch: <rest>`.
fn rehearsal_subject(rest: &str) -> String {
    format!("{REHEARSAL_PREFIX}ItineraryWatch: {rest}")
}

/// The one email whose subject is `subject`.
fn the_email<'a>(step: &'a StepRan, subject: &str) -> &'a Given {
    let found: Vec<&Given> = step
        .emails
        .iter()
        .filter(|given| given.subject == subject)
        .collect();
    assert_eq!(found.len(), 1, "One email has the subject {subject}");
    found[0]
}

/// Every email of the step went to the admin alone, and its subject starts `Rehearsal: `.
fn assert_admin_only(step: &StepRan) {
    for given in &step.emails {
        assert_eq!(given.to, ADMIN);
        assert!(
            given.subject.starts_with(REHEARSAL_PREFIX),
            "{}",
            given.subject
        );
    }
}

#[test]
fn rehearsal_step_1_sends_nothing() {
    let (ran, watches) = rehearse(1);
    let step = &ran[0];
    assert!(step.emails.is_empty());
    assert_eq!(step.answer["mode"], "rehearsal");
    assert_eq!(step.answer["step"], 1);
    assert_eq!(step.answer["day"], "2026-12-01");
    let report = watch_report(&step.answer, 0);
    assert_eq!(report["id"], REHEARSAL_WATCH_ID);
    assert_eq!(report["outcome"], "quiet");
    assert_eq!(step.answer["admins"]["outcome"], "quiet");
    assert_eq!(step.answer["searches"].as_array().expect("A list").len(), 2);
    assert_no_address(&step.answer);
    let record = watches
        .day_record(&watch_id(REHEARSAL_WATCH_ID), day(1))
        .expect("The day is claimed");
    assert_eq!(
        record.result,
        Some(DayResult::new(DayOutcome::Quiet, None, Vec::new()).expect("A result"))
    );
}

#[test]
fn rehearsal_step_2_sends_the_admin_one_summary_of_celebritys_changes() {
    let (ran, watches) = rehearse(2);
    let step = &ran[1];
    assert_eq!(step.emails.len(), 1);
    assert_admin_only(step);
    let subject = rehearsal_subject(&format!("{REHEARSAL_TITLE}: 3 changes on 2026-12-02"));
    let text = &the_email(step, &subject).text;
    for line in [
        "Jan 2028 Caribbean\nChanges found on 2026-12-02, UTC.\n",
        "Changed: Celebrity Eclipse, departs 2028-01-17: ",
        "  2028-01-20: Oranjestad, Aruba: departs 10:00pm, was 11:00pm\n",
        "New: Celebrity Eclipse, 2028-01-08 to 2028-01-17: ",
        "(EC09D138)\n",
        "Removed: Celebrity Eclipse, 2028-01-05 to 2028-01-17: ",
        "(EC12D058)\n",
        "Norwegian\nhttps://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14\nNo changes.\n",
        "\nItineraryWatch checks each search once a day and writes only when something changed.\n",
    ] {
        assert!(text.contains(line), "{line:?} is not in\n{text}");
    }
    assert!(!text.contains("Not checked today"), "{text}");

    let answer = &step.answer;
    assert_eq!(answer["step"], 2);
    let report = watch_report(answer, 0);
    assert_eq!(report["outcome"], "sent");
    assert_eq!(report["subject"], subject);
    assert_eq!(
        report["sends"],
        json!([{ "recipient": 1, "ok": true, "error": null }])
    );
    assert_eq!(answer["admins"]["outcome"], "quiet");
    assert_no_address(answer);
    let record = watches
        .day_record(&watch_id(REHEARSAL_WATCH_ID), day(2))
        .expect("The day is claimed");
    assert_eq!(
        record.result,
        Some(
            DayResult::new(
                DayOutcome::Sent,
                Some(subject),
                vec![SendResult::succeeded(1)]
            )
            .expect("A result")
        )
    );
}

#[test]
fn rehearsal_step_3_sends_norwegians_change_noting_celebrity_and_an_alert_for_celebrity() {
    let (ran, watches) = rehearse(3);
    let step = &ran[2];
    assert_eq!(step.emails.len(), 2);
    assert_admin_only(step);

    let summary_subject = rehearsal_subject(&format!("{REHEARSAL_TITLE}: 1 change on 2026-12-03"));
    let summary = &the_email(step, &summary_subject).text;
    for line in [
        "Jan 2028 Caribbean\nChanges found on 2026-12-03, UTC.\n",
        "Norwegian\nhttps://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14\nChanged: Norwegian Joy, departs 2028-01-31: ",
        "(JOY9MIANASCBRORJWILFMHMIA)\n",
        "  2028-02-04: Oranjestad, Aruba: departs 10:00pm, was 8:00pm\n",
        "Not checked today:\n- Celebrity: couldn't be checked today (the site answered for another market).\n",
    ] {
        assert!(summary.contains(line), "{line:?} is not in\n{summary}");
    }
    assert!(
        !summary.contains("Celebrity\nhttps"),
        "Celebrity has no section: {summary}"
    );

    let alert_subject = rehearsal_subject("1 search alert on 2026-12-03");
    let alert = &the_email(step, &alert_subject).text;
    for line in [
        "Search alerts for the UTC day 2026-12-03.\n",
        "Celebrity: started failing.\n",
        "Reason: the site answered for another market, or did not say which (other_market).\n",
        "Detail: ",
        "Checked: 2026-12-03 7:00pm JST\n",
    ] {
        assert!(alert.contains(line), "{line:?} is not in\n{alert}");
    }

    let answer = &step.answer;
    let report = watch_report(answer, 0);
    assert_eq!(report["outcome"], "sent");
    assert_eq!(report["subject"], summary_subject);
    let celebrity = search_report(answer, 0);
    assert_eq!(celebrity["state"], "failing");
    assert_eq!(celebrity["reason"], "other_market");
    assert_eq!(celebrity["alert"], "started_failing");
    assert_eq!(search_report(answer, 1)["state"], "healthy");
    assert_eq!(answer["admins"]["outcome"], "sent");
    assert_eq!(answer["admins"]["alerts"], 1);
    assert_eq!(answer["admins"]["subject"], alert_subject);
    assert_no_address(answer);
    assert!(
        !serde_json::to_string(answer)
            .expect("Text")
            .contains("priced in CAD"),
        "A failure's detail is not in the answer"
    );
    let record = watches
        .day_record(&watch_id(REHEARSAL_WATCH_ID), day(3))
        .expect("The day is claimed");
    assert_eq!(
        record
            .result
            .as_ref()
            .and_then(|result| result.subject().map(str::to_owned)),
        Some(summary_subject)
    );
}

#[test]
fn rehearsal_step_4_sends_only_the_note_that_celebrity_is_back() {
    let (ran, watches) = rehearse(4);
    let step = &ran[3];
    assert_eq!(step.emails.len(), 1);
    assert_admin_only(step);
    let subject = rehearsal_subject("1 search alert on 2026-12-04");
    let text = &the_email(step, &subject).text;
    for line in [
        "Search alerts for the UTC day 2026-12-04.\n",
        "Celebrity: recovered.\n",
        "It had failed for 1 day, since 2026-12-03.\n",
        "Checked: 2026-12-04 7:00pm JST\n",
    ] {
        assert!(text.contains(line), "{line:?} is not in\n{text}");
    }

    let answer = &step.answer;
    let report = watch_report(answer, 0);
    assert_eq!(report["outcome"], "quiet", "No summary: the day is quiet");
    assert_eq!(field(report, "subject"), &Value::Null);
    let celebrity = search_report(answer, 0);
    assert_eq!(celebrity["state"], "healthy");
    assert_eq!(celebrity["alert"], "recovered");
    assert_eq!(answer["admins"]["outcome"], "sent");
    assert_eq!(answer["admins"]["subject"], subject);
    assert_no_address(answer);
    let record = watches
        .day_record(&watch_id(REHEARSAL_WATCH_ID), day(4))
        .expect("The day is claimed");
    assert_eq!(
        record.result,
        Some(DayResult::new(DayOutcome::Quiet, None, Vec::new()).expect("A result"))
    );
}

// The renderer's answer.

/// Where `scripts/history_summary.py`'s tests read the notifier's answer from.
const RENDERER_ANSWER: &str = "../../infra/tests/data/notifier-answer.json";

/// The third recipient, the one recipient of the second test watch.
const THIRD: &str = "third@example.com";

/// `scripts/history_summary.py summary` is tested on an answer this crate gives, so that the two
/// cannot drift without a test failing (E0.6-T03-S01). `ITINERARYWATCH_WRITE_ANSWER=1` writes it
/// again after a change to the answer's shape, which MUST then be reviewed with the renderer.
///
/// It is day 4's run after day 3's: on day 3 Celebrity's read fails and Norwegian's is unchanged;
/// on day 4 Celebrity's read is back with a changed sailing and Norwegian's fails. So day 4's
/// answer holds a sent summary whose send to its second recipient fails, a second watch, of
/// Norwegian's search only, that is `failures_only`, Celebrity's `recovered` and Norwegian's
/// `started_failing`, and the admins' emails of two alerts, to two admins, the second of whose
/// sends fails, beside an `ADMINS` entry skipped for having no user (E0.9-T02-S02).
#[test]
fn the_renderers_test_answer_is_day_4s_run_after_day_3s() {
    let mut world = World::new();
    world.watches.put_watch(
        Watch::new(
            watch_id("solo"),
            "Norwegian <only> | `watch`",
            vec![
                WatchSearch::new(CruiseLine::Norwegian, REHEARSAL_NORWEGIAN_URL)
                    .expect("A Norwegian URL"),
            ],
            Audience::Recipients(vec![
                Recipient::new(address(THIRD), Some("Europe/London".to_owned()))
                    .expect("A recipient"),
            ]),
        )
        .expect("A real watch"),
    );
    world.baseline();
    world.check(0, 3, failed("detail-day-3-xyz"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
    world.run(3);
    world.check(0, 4, CheckOutcome::Read(vec![eclipse("22:00")]));
    world.check(1, 4, failed("detail-day-4-xyz"));
    world
        .mailer
        .fail_for(SECOND, &format!("Email address is not verified: {SECOND}"));
    world.add_second_admin();
    // The admin at position 2, whichever the random ids make it.
    let second_admin = world.admins_in_order()[1].clone();
    world.users.inner.mark_admin_by_hand(UserId::random(), true);
    world.mailer.fail_for(
        &second_admin,
        &format!("Email address is not verified: {second_admin}"),
    );
    let response = world.run(4);

    let answer = answer(&response);
    assert_no_address(&answer);
    let text = serde_json::to_string(&answer).expect("Text");
    assert!(!text.contains("detail-day-"), "{text}");
    assert_eq!(watch_report(&answer, 0)["outcome"], "sent");
    assert_eq!(watch_report(&answer, 0)["sends"][1]["ok"], false);
    assert_eq!(watch_report(&answer, 1)["outcome"], "failures_only");
    assert_eq!(search_report(&answer, 0)["alert"], "recovered");
    assert_eq!(search_report(&answer, 1)["alert"], "started_failing");
    assert_eq!(answer["admins"]["outcome"], "sent");
    assert_eq!(answer["admins"]["alerts"], 2);
    assert_eq!(answer["admins"]["skipped"], 1);
    assert_eq!(answer["admins"]["sends"][1]["ok"], false);

    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(RENDERER_ANSWER);
    if std::env::var_os("ITINERARYWATCH_WRITE_ANSWER").is_some() {
        let text = serde_json::to_string_pretty(&answer).expect("It serialises") + "\n";
        std::fs::write(&path, text).expect("The answer is written");
    }
    let stored: Value = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .expect("The stored answer is JSON");
    assert_eq!(stored, answer);
}

// The day's searches come from the watches (E0.7-T02-S02, D104).

/// An answer's searches without their `index`, which is a place in the order, in the order of
/// their ids.
fn searches_by_id(answer: &Value) -> Vec<Value> {
    let mut searches: Vec<Value> = answer["searches"].as_array().expect("A list").clone();
    for search in &mut searches {
        search.as_object_mut().expect("An object").remove("index");
    }
    searches.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    searches
}

#[test]
fn the_days_run_reads_its_searches_from_the_watches_in_the_order_of_their_ids() {
    let world = World::new();
    let run = days_run(&world.watches, day(3), run_at(3)).expect("The watches are read");
    assert_eq!(run.day, day(3));
    assert_eq!(run.mode, Mode::Day);
    assert_eq!(run.now, run_at(3));
    let mut configured = rehearsal_searches().expect("The rehearsal's two searches");
    configured.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(run.searches, configured, "The same two searches, by id");
}

#[test]
fn terrys_two_search_watch_gives_the_same_answer_from_the_watches_as_from_the_variable() {
    let (mut configured, mut from_watches) = (World::new(), World::new());
    for world in [&mut configured, &mut from_watches] {
        world.baseline();
        world.read(3, "22:00", "20:00");
    }
    let before = answer(&configured.run(3));
    let after = answer(&from_watches.run_from_watches(3));
    assert_eq!(before["day"], after["day"]);
    assert_eq!(before["mode"], after["mode"]);
    assert_eq!(before["watches"], after["watches"]);
    assert_eq!(before["admins"], after["admins"]);
    assert_eq!(searches_by_id(&before), searches_by_id(&after));
    // Its index is its place among the day's searches.
    for (at, search) in after["searches"]
        .as_array()
        .expect("A list")
        .iter()
        .enumerate()
    {
        assert_eq!(search["index"], at);
    }
    assert_eq!(
        configured.mailer.addresses(),
        from_watches.mailer.addresses()
    );
    assert_eq!(
        configured.mailer.given[0].text,
        from_watches.mailer.given[0].text
    );
    // The same answer's keys, which `scripts/history_summary.py` checks.
    let keys = |value: &Value| -> Vec<String> {
        value
            .as_object()
            .expect("An object")
            .keys()
            .cloned()
            .collect()
    };
    assert_eq!(keys(&before), keys(&after));
    assert_eq!(keys(&before["searches"][0]), keys(&after["searches"][0]),);
}

#[test]
fn a_watchs_search_on_no_other_watch_is_still_checked() {
    let mut world = World::new();
    let solo_url = OTHER_CELEBRITY_URL;
    world.watches.put_watch(
        Watch::new(
            watch_id("solo"),
            "Solo",
            vec![WatchSearch::new(CruiseLine::Celebrity, solo_url).expect("A Celebrity URL")],
            Audience::Recipients(vec![
                Recipient::new(address(FIRST), Some("Asia/Tokyo".to_owned())).expect("A recipient"),
            ]),
        )
        .expect("A real watch"),
    );
    let solo = checker::line_search_id(CruiseLine::Celebrity, solo_url).expect("A search");
    for (of_month, departure) in [(2, "23:00"), (3, "22:00")] {
        let check = Check {
            day: day(of_month),
            read_at: run_at(of_month),
            requests: 1,
            elapsed_ms: None,
            outcome: CheckOutcome::Read(vec![eclipse(departure)]),
        };
        record_check(&mut world.history, &solo, &check).expect("Recorded");
    }
    world.baseline();
    world.read(3, "23:00", "20:00");
    let response = world.run_from_watches(3);
    let answer = answer(&response);

    let searches = answer["searches"].as_array().expect("A list");
    assert_eq!(
        searches.len(),
        3,
        "The solo watch's search is one of the day's"
    );
    let ids: Vec<&str> = searches.iter().filter_map(|s| s["id"].as_str()).collect();
    assert!(ids.contains(&solo.as_str()), "{ids:?}");
    assert!(
        searches
            .iter()
            .all(|search| search["decision"] == "decided")
    );
    // Watches are read in the order of their ids: family, then solo.
    assert_eq!(watch_report(&answer, 0)["outcome"], "quiet");
    assert_eq!(watch_report(&answer, 1)["id"], "solo");
    assert_eq!(watch_report(&answer, 1)["outcome"], "sent");
    let given = world.mailer.to(FIRST);
    assert_eq!(given.len(), 1, "Only the solo watch had a change");
    assert!(
        given[0].text.contains("departs 10:00pm, was 11:00pm"),
        "{}",
        given[0].text
    );
}

#[test]
fn a_url_its_adapter_refuses_is_not_checked_as_an_unconfigured_one_is() {
    let mut world = World::new();
    let refused = "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";
    world.watches.put_watch(family_watch(refused));
    world.baseline();
    world.read(3, "23:00", "22:00");
    let run = days_run(&world.watches, day(3), run_at(3)).expect("The watches are read");
    // The watch replaces the family's, holding the refused URL and Norwegian's search.
    assert_eq!(
        run.searches.len(),
        1,
        "The refused URL is no search of the day's"
    );
    assert_eq!(run.searches[0].cruise_line, CruiseLine::Norwegian);
    let response = world.run_from_watches(3);
    let text = &world.mailer.given[0].text;
    assert!(
        text.contains(
            "Not checked today:\n- Celebrity: this search is not one ItineraryWatch checks yet.\n"
        ),
        "{text}"
    );
    let answer = answer(&response);
    assert_eq!(answer["searches"].as_array().expect("A list").len(), 1);
    assert_eq!(watch_report(&answer, 0)["outcome"], "sent");
}

/// A watch store whose list of watches cannot be read, and which holds nothing else.
struct UnreadableStore;

impl WatchStore for UnreadableStore {
    type Error = watch::MemoryWatchError;

    fn watches(&self) -> Result<Vec<Result<Watch, watch::UnreadableWatch>>, Self::Error> {
        Err(watch::MemoryWatchError::CutOff)
    }

    fn claim_day(&mut self, _: &WatchId, _: Date, _: UtcSeconds) -> Result<Claim, Self::Error> {
        unreachable!("Nothing is claimed")
    }

    fn record_result(
        &mut self,
        _: &WatchId,
        _: Date,
        _: &DayResult,
    ) -> Result<watch::ResultWrite, Self::Error> {
        unreachable!("Nothing is recorded")
    }

    fn claim_owner_day(&mut self, _: Date, _: UtcSeconds) -> Result<OwnerClaim, Self::Error> {
        unreachable!("Nothing is claimed")
    }

    fn record_owner_result(
        &mut self,
        _: Date,
        _: &DayResult,
    ) -> Result<watch::ResultWrite, Self::Error> {
        unreachable!("Nothing is recorded")
    }

    fn alert_state(&self, _: &SearchId) -> Result<Option<AlertState>, Self::Error> {
        unreachable!("Nothing is read")
    }

    fn put_alert_state(&mut self, _: &SearchId, _: &AlertState) -> Result<(), Self::Error> {
        unreachable!("Nothing is stored")
    }
}

#[test]
fn a_run_that_cannot_read_the_watches_at_all_is_refused_before_any_claim_or_send() {
    let refused = days_run(&UnreadableStore, day(3), run_at(3)).expect_err("Refused");
    assert_eq!(refused, Refused::Watches);
    let text = refused.to_string();
    assert!(text.starts_with("The watches could not be read"), "{text}");
    assert!(!text.contains("cut off"), "No store text in it: {text}");
    // No watch and no search is no refusal.
    let run = days_run(&MemoryWatchStore::new(), day(3), run_at(3)).expect("No watch is no error");
    assert_eq!(run.searches, []);
}

// Alerts to every admin (E0.9-T02-S02; D147 3 to 5, D150, D152, D153).

/// A third admin's address, which no watch's recipient shares.
const ADMIN_THREE: &str = "third-admin@example.com";

impl World {
    /// Adds [`ADMIN_TWO`], in `Europe/Lisbon`, beside the world's admin.
    fn add_second_admin(&mut self) -> UserId {
        self.users
            .make_admin("admin_two", ADMIN_TWO, Some("Europe/Lisbon"))
    }

    /// The admins' addresses in the order of their user ids, which is their positions' order.
    fn admins_in_order(&self) -> Vec<String> {
        let mut ids = self.users.inner.admins().expect("Reads");
        ids.sort();
        ids.iter()
            .map(|id| {
                self.users
                    .inner
                    .user(id)
                    .expect("Reads")
                    .expect("A user")
                    .email()
                    .expose()
                    .to_owned()
            })
            .collect()
    }

    /// Day 3 after the baseline: Celebrity's read fails, which alerts, and Norwegian's is read
    /// unchanged.
    fn celebrity_fails(&mut self, of_month: u8) {
        self.check(0, of_month, failed("The site refused the request"));
        self.check(1, of_month, CheckOutcome::Read(vec![joy("20:00")]));
    }

    /// Celebrity's stored alert state.
    fn celebrity_state(&self) -> Option<AlertState> {
        self.watches
            .alert_state(&self.celebrity_id())
            .expect("The state reads")
    }

    /// Norwegian's stored alert state.
    fn norwegian_state(&self) -> Option<AlertState> {
        self.watches
            .alert_state(&self.norwegian_id())
            .expect("The state reads")
    }
}

/// The settings with `reminder_days` and `paused` lines.
fn settings(reminder_days: Option<u8>, paused: &[CruiseLine]) -> Settings {
    Settings::new(reminder_days, paused.iter().copied()).expect("Valid settings")
}

#[test]
fn two_admins_in_two_zones_each_get_their_own_email_in_their_own_zone() {
    let mut world = World::new();
    world.add_second_admin();
    world.baseline();
    world.celebrity_fails(3);
    let answer = answer(&world.run(3));

    let to_first = world.mailer.to(ADMIN);
    let to_second = world.mailer.to(ADMIN_TWO);
    assert_eq!((to_first.len(), to_second.len()), (1, 1));
    assert_eq!(to_first[0].subject, to_second[0].subject);
    assert_eq!(
        to_first[0].subject,
        "ItineraryWatch: 1 search alert on 2026-12-03"
    );
    assert!(
        to_first[0].text.contains("Checked: 2026-12-03 7:00pm JST"),
        "{}",
        to_first[0].text
    );
    assert!(
        to_second[0]
            .text
            .contains("Checked: 2026-12-03 10:00am WET"),
        "{}",
        to_second[0].text
    );
    // Each email goes to its admin alone, in the order of the admins' user ids.
    let alerts: Vec<String> = world
        .mailer
        .given
        .iter()
        .filter(|given| given.subject.contains("search alert"))
        .map(|given| given.to.clone())
        .collect();
    assert_eq!(alerts, world.admins_in_order());

    let admins = &answer["admins"];
    assert_eq!(admins["outcome"], "sent");
    assert_eq!(admins["admins"], 2);
    assert_eq!(admins["skipped"], 0);
    assert_eq!(admins["ok"], true);
    assert_eq!(
        admins["sends"],
        json!([
            {"recipient": 1, "ok": true, "error": null},
            {"recipient": 2, "ok": true, "error": null},
        ])
    );
    assert_no_address(&answer);
    let text = serde_json::to_string(&answer).expect("Text");
    for id in world.users.inner.admins().expect("Reads") {
        assert!(!text.contains(&id.to_string()), "No user id: {text}");
    }
    // Both accepted: the alerting state is stored, and the day records both sends.
    assert_eq!(
        world.celebrity_state(),
        Some(AlertState::failing("refused", day(3), day(3), day(3)).expect("A state"))
    );
    let stored = world
        .watches
        .owner_day_record(day(3))
        .and_then(|record| record.result.clone())
        .expect("The admins' day is recorded");
    assert_eq!(stored.outcome(), DayOutcome::Sent);
    assert_eq!(stored.sends(), sends_of(true, true));
}

#[test]
fn a_second_run_on_the_day_sends_the_admins_nothing() {
    let mut world = World::new();
    world.add_second_admin();
    world.baseline();
    world.celebrity_fails(3);
    world.run(3);
    let sent = world.mailer.given.len();
    let again = answer(&world.run(3));
    assert_eq!(world.mailer.given.len(), sent, "Nothing is sent again");
    assert_eq!(again["admins"]["alreadyClaimed"], true);
    assert_eq!(again["admins"]["outcome"], "sent");
    assert_eq!(again["admins"]["ok"], true);
    assert_eq!(
        again["admins"]["sends"].as_array().expect("A list").len(),
        2
    );
    assert_eq!(search_report(&again, 0)["decision"], "already_decided");
}

#[test]
fn an_admins_entry_with_no_user_and_one_whose_user_is_not_an_admin_are_skipped() {
    let mut world = World::new();
    // An entry whose user is gone, and one whose user's flag a cut-off login left cleared (D150).
    world.users.inner.mark_admin_by_hand(UserId::random(), true);
    let not_admin = world.users.make("not_admin", ADMIN_THREE);
    world.users.inner.mark_admin_by_hand(not_admin, true);
    world.baseline();
    world.celebrity_fails(3);
    let answer = answer(&world.run(3));

    assert_eq!(world.mailer.to(ADMIN).len(), 1);
    assert!(world.mailer.to(ADMIN_THREE).is_empty());
    let admins = &answer["admins"];
    assert_eq!(admins["outcome"], "sent");
    assert_eq!(admins["admins"], 1);
    assert_eq!(admins["skipped"], 2);
    assert_eq!(
        admins["sends"],
        json!([{"recipient": 1, "ok": true, "error": null}])
    );
    assert!(world.celebrity_state().is_some(), "Every admin was told");
    assert_no_address(&answer);
    assert!(
        !serde_json::to_string(&answer)
            .expect("Text")
            .contains(&not_admin.to_string())
    );
}

#[test]
fn every_entry_skipped_is_no_admin() {
    let mut world = World::new();
    world.users = Users::new();
    let not_admin = world.users.make("not_admin", ADMIN_THREE);
    world.users.inner.mark_admin_by_hand(not_admin, true);
    world.baseline();
    world.celebrity_fails(3);
    let answer = answer(&world.run(3));
    assert!(world.mailer.to(ADMIN_THREE).is_empty());
    assert_eq!(answer["admins"]["outcome"], "no_admin");
    assert_eq!(answer["admins"]["skipped"], 1);
    assert!(world.watches.owner_day_record(day(3)).is_none());
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), None);
}

#[test]
fn an_admin_whose_user_cannot_be_read_is_an_error_for_that_admin_alone() {
    let mut world = World::new();
    let unreadable = world.add_second_admin();
    world.users.down_for.push(unreadable);
    world.baseline();
    world.celebrity_fails(3);
    let answer = answer(&world.run(3));

    assert_eq!(world.mailer.to(ADMIN).len(), 1, "The good admin is told");
    assert!(world.mailer.to(ADMIN_TWO).is_empty());
    let admins = &answer["admins"];
    assert_eq!(admins["outcome"], "sent");
    assert_eq!(admins["admins"], 2);
    assert_eq!(admins["ok"], false);
    let order = world.admins_in_order();
    let failed_at = order
        .iter()
        .position(|address| address == ADMIN_TWO)
        .expect("A position")
        + 1;
    let sends = admins["sends"].as_array().expect("A list");
    assert_eq!(sends.len(), 2);
    let failed = &sends[failed_at - 1];
    assert_eq!(failed["recipient"], failed_at);
    assert_eq!(failed["ok"], false);
    assert_eq!(failed["error"], crate::UNREADABLE_ADMIN);
    assert_eq!(sends[2 - failed_at]["ok"], true);
    // The store's text, which names the user and an address, is nowhere in the answer.
    let text = serde_json::to_string(&answer).expect("Text");
    assert!(!text.contains("USER#") && !text.contains("leak"), "{text}");
    assert!(!text.contains(&unreadable.to_string()), "{text}");
    assert_no_address(&answer);
    // One admin has not been told: the alerting state is not stored (D153), the other one is.
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), Some(AlertState::healthy(day(3))));
}

#[test]
fn admins_that_cannot_be_listed_hold_the_alert_and_store_nothing() {
    let mut world = World::new();
    world.users.admins_down = true;
    world.baseline();
    world.celebrity_fails(3);
    let answer = answer(&world.run(3));
    assert!(world.mailer.to(ADMIN).is_empty());
    assert_eq!(answer["admins"]["outcome"], "error");
    let sentence = answer["admins"]["error"].as_str().expect("A sentence");
    assert!(
        sentence.starts_with("The admins could not be read"),
        "{sentence}"
    );
    assert!(!sentence.contains("USER#"), "{sentence}");
    assert!(world.watches.owner_day_record(day(3)).is_none());
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), None);
    assert_no_address(&answer);
}

#[test]
fn one_admins_send_failing_keeps_the_day_sent_but_stores_no_alerting_state() {
    let mut world = World::new();
    world.add_second_admin();
    world.baseline();
    world.celebrity_fails(3);
    world.mailer.fail_for(
        ADMIN_TWO,
        &format!("Email address is not verified: {ADMIN_TWO}"),
    );
    let answer = answer(&world.run(3));

    let admins = &answer["admins"];
    assert_eq!(
        admins["outcome"], "sent",
        "One admin's email was accepted (D113)"
    );
    assert_eq!(admins["ok"], false);
    let order = world.admins_in_order();
    let failed_at = order
        .iter()
        .position(|a| a == ADMIN_TWO)
        .expect("A position")
        + 1;
    let failed = &admins["sends"][failed_at - 1];
    assert_eq!(failed["recipient"], failed_at);
    assert_eq!(failed["error"], "Email address is not verified: <address>");
    assert_no_address(&answer);
    let stored = world
        .watches
        .owner_day_record(day(3))
        .and_then(|record| record.result.clone())
        .expect("Recorded");
    assert_eq!(stored.outcome(), DayOutcome::Sent);
    // An admin has lost it: no alerting state is stored, so every admin is told again the next
    // day (D153); the state with no alert due is stored.
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), Some(AlertState::healthy(day(3))));

    world.mailer.failing.clear();
    world.celebrity_fails(4);
    let fourth = self::answer(&world.run(4));
    assert_eq!(search_report(&fourth, 0)["alert"], "started_failing");
    for address in [ADMIN, ADMIN_TWO] {
        assert_eq!(
            world
                .mailer
                .to(address)
                .iter()
                .filter(|given| given.subject.ends_with("2026-12-04"))
                .count(),
            1,
            "{address} is told on day 4"
        );
    }
    assert_eq!(
        world.celebrity_state(),
        Some(AlertState::failing("refused", day(4), day(4), day(4)).expect("A state"))
    );
}

#[test]
fn every_admins_send_failing_is_send_failed_and_stores_no_alerting_state() {
    let mut world = World::new();
    world.add_second_admin();
    world.baseline();
    world.celebrity_fails(3);
    for address in [ADMIN, ADMIN_TWO] {
        world.mailer.fail_for(
            address,
            &format!("Email address is not verified: {address}"),
        );
    }
    let answer = answer(&world.run(3));
    assert_eq!(answer["admins"]["outcome"], "send_failed");
    assert_eq!(answer["admins"]["ok"], false);
    assert_eq!(
        answer["admins"]["sends"].as_array().expect("A list").len(),
        2
    );
    let stored = world
        .watches
        .owner_day_record(day(3))
        .and_then(|record| record.result.clone())
        .expect("Recorded");
    assert_eq!(stored.outcome(), DayOutcome::SendFailed);
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), Some(AlertState::healthy(day(3))));
    assert_no_address(&answer);
}

#[test]
fn a_paused_lines_search_is_not_decided_and_its_state_is_untouched() {
    for celebrity in [
        Some(failed("The site refused the request")),
        Some(CheckOutcome::Read(vec![eclipse("23:00")])),
        None,
    ] {
        let mut world = World::new();
        world.settings = Ok(settings(Some(7), &[CruiseLine::Celebrity]));
        world.baseline();
        // A failing state from before the pause, which the pause leaves as it is.
        let before = AlertState::failing("challenge", day(1), day(1), day(2)).expect("A state");
        world
            .watches
            .put_alert_state(&world.celebrity_id(), &before)
            .expect("Stored");
        if let Some(outcome) = celebrity {
            world.check(0, 3, outcome);
        }
        world.check(1, 3, CheckOutcome::Read(vec![joy("20:00")]));
        let answer = answer(&world.run(3));

        let report = search_report(&answer, 0);
        assert_eq!(report["decision"], "paused");
        assert_eq!(report["state"], Value::Null);
        assert_eq!(report["alert"], Value::Null);
        assert_eq!(report["error"], Value::Null);
        assert_eq!(world.celebrity_state(), Some(before), "Untouched");
        // Norwegian is decided as before, and nothing alerts.
        assert_eq!(search_report(&answer, 1)["decision"], "decided");
        assert_eq!(world.norwegian_state(), Some(AlertState::healthy(day(3))));
        assert_eq!(answer["admins"]["outcome"], "quiet");
        assert_eq!(answer["admins"]["alerts"], 0);
        assert!(world.mailer.to(ADMIN).is_empty());
    }
}

#[test]
fn a_paused_lines_failure_alerts_as_before_once_the_line_is_resumed() {
    let mut world = World::new();
    world.settings = Ok(settings(Some(7), &[CruiseLine::Celebrity]));
    world.baseline();
    world.celebrity_fails(3);
    world.run(3);
    assert!(world.mailer.to(ADMIN).is_empty());
    world.settings = Ok(Settings::default());
    world.celebrity_fails(4);
    let fourth = answer(&world.run(4));
    assert_eq!(search_report(&fourth, 0)["alert"], "started_failing");
    assert_eq!(world.mailer.to(ADMIN).len(), 1);
}

#[test]
fn unreadable_settings_hold_the_alert_store_no_state_and_still_send_the_summaries() {
    let mut world = World::new();
    world.settings = Err("The item \"SETTINGS\", \"META\" cannot be read".to_owned());
    world.baseline();
    world.check(0, 3, failed("The site refused the request"));
    world.check(1, 3, CheckOutcome::Read(vec![joy("22:00")]));
    let answer = answer(&world.run(3));

    // The users' summaries are decided and sent (D152).
    assert_eq!(watch_report(&answer, 0)["outcome"], "sent");
    assert_eq!(world.mailer.addresses(), [FIRST, SECOND]);
    // The admins' alert is held: no claim, no email, and the run says why.
    let admins = &answer["admins"];
    assert_eq!(admins["outcome"], "no_settings");
    assert_eq!(admins["alerts"], 1);
    assert_eq!(admins["sends"], json!([]));
    let sentence = admins["error"].as_str().expect("A sentence");
    assert!(
        sentence.starts_with("The settings could not be read"),
        "{sentence}"
    );
    assert!(world.watches.owner_day_record(day(3)).is_none());
    // No state at all is stored, since the run cannot tell which line is paused.
    assert_eq!(world.celebrity_state(), None);
    assert_eq!(world.norwegian_state(), None);

    // Once they read, the alert is sent: none was lost.
    world.settings = Ok(Settings::default());
    world.celebrity_fails(4);
    let fourth = self::answer(&world.run(4));
    assert_eq!(fourth["admins"]["outcome"], "sent");
    assert_eq!(search_report(&fourth, 0)["alert"], "started_failing");
}

/// The December days on which the admin was emailed an alert, Celebrity failing for `refused`
/// from day 3 to `last`, under `reminder_days`.
fn alert_days(reminder_days: Option<u8>, last: u8) -> Vec<u8> {
    let mut world = World::new();
    world.settings = Ok(settings(reminder_days, &[]));
    world.baseline();
    for of_month in 3..=last {
        world.celebrity_fails(of_month);
        world.run(of_month);
    }
    days_told(&world)
}

/// The December days of the admin's alert emails, from their subjects.
fn days_told(world: &World) -> Vec<u8> {
    world
        .mailer
        .to(ADMIN)
        .iter()
        .map(|given| {
            given.subject[given.subject.len() - 2..]
                .parse()
                .expect("A day of the month")
        })
        .collect()
}

#[test]
fn the_reminder_interval_comes_from_the_settings() {
    assert_eq!(alert_days(Some(1), 7), [3, 4, 5, 6, 7]);
    assert_eq!(alert_days(Some(2), 9), [3, 5, 7, 9]);
    assert_eq!(alert_days(Some(7), 18), [3, 10, 17]);
    assert_eq!(alert_days(Some(30), 31), [3]);
    assert_eq!(alert_days(None, 31), [3]);
    // No settings item is the default, every 7 days.
    let mut world = World::new();
    world.baseline();
    for of_month in 3..=18 {
        world.celebrity_fails(of_month);
        world.run(of_month);
    }
    assert_eq!(days_told(&world), [3, 10, 17]);
}

#[test]
fn never_reminding_still_tells_the_first_day_a_changed_reason_and_the_recovery() {
    let mut world = World::new();
    world.settings = Ok(settings(None, &[]));
    world.baseline();
    for of_month in 3..=10 {
        world.celebrity_fails(of_month);
        world.run(of_month);
    }
    // Days 11 to 20: no check of Celebrity, a changed reason (`no_check`).
    for of_month in 11..=20 {
        world.check(1, of_month, CheckOutcome::Read(vec![joy("20:00")]));
        world.run(of_month);
    }
    world.read(21, "23:00", "20:00");
    let last = answer(&world.run(21));
    assert_eq!(search_report(&last, 0)["alert"], "recovered");
    assert_eq!(days_told(&world), [3, 11, 21]);
}

#[test]
fn the_rehearsal_sends_to_every_admin_and_with_none_sends_nothing() {
    let two = || {
        let mut users = Users::new();
        users.make_admin("admin", ADMIN, Some("Asia/Tokyo"));
        users.make_admin("admin_two", ADMIN_TWO, None);
        users
    };
    let (ran, _) = rehearse_with_users(3, None, &MemoryStore::new(), &two);
    let step = &ran[2];
    // Step 3: the summary and the alert, each to both admins.
    assert_eq!(step.emails.len(), 4);
    for address in [ADMIN, ADMIN_TWO] {
        let to: Vec<&Given> = step
            .emails
            .iter()
            .filter(|given| given.to == address)
            .collect();
        assert_eq!(to.len(), 2, "{address}");
        assert!(
            to.iter()
                .all(|given| given.subject.starts_with(REHEARSAL_PREFIX))
        );
    }
    let alert = rehearsal_subject("1 search alert on 2026-12-03");
    let in_utc = step
        .emails
        .iter()
        .find(|given| given.to == ADMIN_TWO && given.subject == alert)
        .expect("The second admin's alert");
    assert!(
        in_utc.text.contains("Checked: 2026-12-03 10:00am UTC"),
        "An admin with no zone reads UTC, labelled: {}",
        in_utc.text
    );
    assert_eq!(
        watch_report(&step.answer, 0)["sends"]
            .as_array()
            .expect("A list")
            .len(),
        2
    );
    assert_eq!(step.answer["admins"]["outcome"], "sent");
    assert_eq!(step.answer["admins"]["admins"], 2);
    assert_no_address(&step.answer);

    let (ran, _) = rehearse_with_users(3, None, &MemoryStore::new(), &Users::new);
    for step in &ran {
        assert!(step.emails.is_empty(), "No admin, nothing sent");
        let report = watch_report(&step.answer, 0);
        assert_eq!(report["outcome"], "error");
        assert_eq!(
            report["error"],
            "No admin is stored, so the rehearsal's watch has no recipient"
        );
        assert_eq!(step.answer["admins"]["outcome"], "no_admin");
    }
}
