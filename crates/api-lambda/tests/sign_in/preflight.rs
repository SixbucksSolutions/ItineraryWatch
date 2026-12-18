//! The CORS preflight (E0.8-T01-S01, D127, D152): `OPTIONS` on every path, an unknown one included
//! since E0.9-T02-S01, is a 204 with no body, before routing, authentication and the 405, and it
//! reads no token, no store, no history and no queue. Every other method on an unknown path stays
//! the one 404, and every other method's 405 and `Allow` are unchanged.

use std::collections::BTreeMap;

use account::{AccountStore, Identity, MadeUser, TimeZone, User, UserId};
use api_lambda::{Api, ApiResponse};
use dispatcher_lambda::{Delivery, Message, Queue};
use history::{Change, CheckRecord, SearchId, SearchState, UtcSeconds, Version, Write};
use sailing::{Date, SailingKey};
use uuid::Uuid;
use watch::{
    AlertState, Claim, DayResult, EmailAddress, OwnedWatch, OwnedWatchStore, OwnerClaim,
    ResultWrite, UnreadableWatch, Watch, WatchId, WatchStore, WatchWrite,
};

use crate::admin_routes_support::Calls;
use crate::common::{
    Harness, NOW, Token, check_every_response, other_key, random_id, request, settings,
};
use crate::watches::{CELEBRITY, search};

/// One path for each route the API has, with the route's `Allow` list.
fn routes() -> Vec<(String, &'static str)> {
    vec![
        ("/login".to_owned(), "POST"),
        (format!("/users/{}", random_id()), "GET, PATCH"),
        ("/watches".to_owned(), "GET, POST"),
        (format!("/watches/{}", random_id()), "GET, PATCH, DELETE"),
        ("/sailings".to_owned(), "GET"),
        (format!("/sailings/{}", random_id()), "GET"),
    ]
}

/// The `Authorization` headers a preflight might carry, none of them a token the API accepts:
/// none, an empty one, garbage, a bearer of garbage, and a well-formed token signed by a key the
/// API does not trust.
fn bad_authorizations() -> Vec<Option<String>> {
    vec![
        None,
        Some(String::new()),
        Some("garbage".to_owned()),
        Some("Bearer garbage".to_owned()),
        Some(Token::alice().signed_by(other_key()).bearer()),
    ]
}

/// Asserts that `response` is the preflight's: 204, no body, `Cache-Control` alone, with no
/// `Allow` and no CORS header.
fn assert_preflight(response: &ApiResponse, context: &str) {
    assert_eq!(response.status, 204, "{context}");
    assert_eq!(response.body, "", "{context}");
    assert_eq!(
        response.headers,
        [("Cache-Control".to_owned(), "private, no-store".to_owned())],
        "{context}"
    );
    assert_eq!(response.header("allow"), None, "{context}");
}

#[test]
fn options_is_204_with_no_body_on_every_route_with_no_token_or_a_bad_one() {
    let mut harness = Harness::new();
    for (path, _) in routes() {
        for authorization in bad_authorizations() {
            let mut request = request("OPTIONS", &path, None, None);
            request.authorization.clone_from(&authorization);
            let context = format!("OPTIONS {path} with {authorization:?}");

            let handled = harness.respond(&request);

            assert_preflight(&handled.response, &context);
            assert_eq!(handled.refusal, None, "{context}");
            assert_eq!(handled.queued, 0, "{context}");
        }
    }
}

#[test]
fn options_with_a_good_token_or_a_body_is_the_same_204() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    for path in [
        "/login".to_owned(),
        format!("/users/{id}"),
        "/watches".to_owned(),
        format!("/watches/{}", random_id()),
        "/sailings".to_owned(),
        format!("/sailings/{}", random_id()),
    ] {
        let reply = harness.call("OPTIONS", &path, Some(&Token::alice()), Some("{}"));
        assert_preflight(&reply.0, &format!("OPTIONS {path}"));
    }
}

#[test]
fn the_log_line_names_the_route_pattern_never_the_path() {
    let mut harness = Harness::new();
    let user = random_id();
    let watch = random_id();
    let sailing = random_id();
    for (path, pattern) in [
        ("/login".to_owned(), "/login"),
        (format!("/users/{user}"), "/users/{id}"),
        ("/watches".to_owned(), "/watches"),
        (format!("/watches/{watch}"), "/watches/{id}"),
        ("/sailings".to_owned(), "/sailings"),
        (format!("/sailings/{sailing}"), "/sailings/{id}"),
    ] {
        let handled = harness.respond(&request("OPTIONS", &path, None, None));
        assert_eq!(handled.route, pattern, "OPTIONS {path}");
    }
}

#[test]
fn options_on_an_unknown_path_is_the_same_204() {
    // D152 changed D127's "an unknown path staying the one 404" for `OPTIONS`, so that a preflight
    // never tells one path from another.
    let mut harness = Harness::new();
    let known = harness.respond(&request("OPTIONS", "/login", None, None));
    assert_preflight(&known.response, "OPTIONS /login");
    for path in [
        "/nope".to_owned(),
        // The demo page's path, no route since E0.8-T04-S01 (D139).
        "/".to_owned(),
        "/login/".to_owned(),
        "/users".to_owned(),
        "/users/".to_owned(),
        "/watches/".to_owned(),
        format!("/watches/{}/extra", random_id()),
        "//".to_owned(),
        "/Watches".to_owned(),
        "/sailings/".to_owned(),
        "/sailings/a/b".to_owned(),
        // The old path by line, ship and date, no route since E0.8-T06-S01 (D143).
        "/sailings/celebrity/Celebrity Eclipse/2028-01-17".to_owned(),
        "/sailings/a/b/c/d".to_owned(),
        String::new(),
    ] {
        for authorization in bad_authorizations() {
            let mut request = request("OPTIONS", &path, None, None);
            request.authorization.clone_from(&authorization);

            let handled = harness.respond(&request);

            assert_preflight(&handled.response, &format!("OPTIONS {path:?}"));
            assert_eq!(handled.response, known.response, "OPTIONS {path:?}");
            assert_eq!(handled.route, "other", "OPTIONS {path:?}");
            assert_eq!(handled.refusal, None, "OPTIONS {path:?}");
            assert_eq!(handled.queued, 0, "OPTIONS {path:?}");
        }
    }
}

#[test]
fn every_other_method_a_route_does_not_answer_is_still_405_with_its_allow() {
    let mut harness = Harness::new();
    for (path, allow) in routes() {
        for method in ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "options"] {
            if allow.split(", ").any(|allowed| allowed == method) {
                continue;
            }
            let reply = harness.call(method, &path, None, None);
            reply.assert_error(405, "method_not_allowed");
            assert_eq!(reply.header("allow"), Some(allow), "{method} {path}");
            assert!(!allow.contains("OPTIONS"), "{method} {path}");
        }
    }
}

#[test]
fn every_method_a_route_answers_still_needs_a_token() {
    let mut harness = Harness::new();
    for (path, allow) in routes() {
        for method in allow.split(", ") {
            harness
                .call(method, &path, None, Some("{}"))
                .assert_error(401, "unauthorized");
        }
    }
}

/// A store, a history and a queue that count every call made to them, and fail each one, so that
/// the preflight's tests can prove it makes none.
#[derive(Debug, Default)]
struct Untouchable {
    calls: Calls,
}

impl Untouchable {
    /// Counts one call, and fails it.
    fn touched<T>(&self) -> Result<T, Touched> {
        self.calls.add_one();
        Err(Touched)
    }
}

/// The error every call to [`Untouchable`] gives.
#[derive(Debug)]
struct Touched;

impl std::fmt::Display for Touched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The store was touched")
    }
}

impl std::error::Error for Touched {}

impl AccountStore for Untouchable {
    type Error = Touched;

    fn user_for_identity(&self, _identity: &Identity) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn user(&self, _id: &UserId) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn make_user(
        &mut self,
        _identity: &Identity,
        _email: &EmailAddress,
    ) -> Result<MadeUser, Touched> {
        self.touched()
    }

    fn refresh_email(
        &mut self,
        _id: &UserId,
        _email: &EmailAddress,
    ) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn set_time_zone(
        &mut self,
        _id: &UserId,
        _time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn set_admin(&mut self, _id: &UserId, _admin: bool) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn admins(&self) -> Result<Vec<UserId>, Touched> {
        self.touched()
    }

    fn list_user(&mut self, _id: &UserId) -> Result<(), Touched> {
        self.touched()
    }

    fn users(&self) -> Result<Vec<UserId>, Touched> {
        self.touched()
    }
}

impl WatchStore for Untouchable {
    type Error = Touched;

    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, Touched> {
        self.touched()
    }

    fn claim_day(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<Claim, Touched> {
        self.touched()
    }

    fn record_result(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _result: &DayResult,
    ) -> Result<ResultWrite, Touched> {
        self.touched()
    }

    fn claim_owner_day(
        &mut self,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<OwnerClaim, Touched> {
        self.touched()
    }

    fn record_owner_result(
        &mut self,
        _day: Date,
        _result: &DayResult,
    ) -> Result<ResultWrite, Touched> {
        self.touched()
    }

    fn alert_state(&self, _search: &SearchId) -> Result<Option<AlertState>, Touched> {
        self.touched()
    }

    fn put_alert_state(&mut self, _search: &SearchId, _state: &AlertState) -> Result<(), Touched> {
        self.touched()
    }
}

impl OwnedWatchStore for Untouchable {
    fn owned_watch(&self, _owner: Uuid, _id: &WatchId) -> Result<Option<OwnedWatch>, Touched> {
        self.touched()
    }

    fn put_owned_watch(&mut self, _watch: &OwnedWatch) -> Result<WatchWrite, Touched> {
        self.touched()
    }

    fn replace_owned_watch(&mut self, _watch: &OwnedWatch) -> Result<WatchWrite, Touched> {
        self.touched()
    }

    fn delete_owned_watch(&mut self, _owner: Uuid, _id: &WatchId) -> Result<WatchWrite, Touched> {
        self.touched()
    }
}

impl history::Store for Untouchable {
    type Error = Touched;

    fn search_state(&self, _search: &SearchId) -> Result<SearchState, Touched> {
        self.touched()
    }

    fn listing(
        &self,
        _search: &SearchId,
        _key: &SailingKey,
    ) -> Result<Option<history::Listing>, Touched> {
        self.touched()
    }

    fn listings(
        &self,
        _search: &SearchId,
    ) -> Result<BTreeMap<SailingKey, history::Listing>, Touched> {
        self.touched()
    }

    fn latest_check(&self, _search: &SearchId) -> Result<Option<CheckRecord>, Touched> {
        self.touched()
    }

    fn latest_versions(
        &self,
        _keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Touched> {
        self.touched()
    }

    fn version(&self, _key: &SailingKey, _number: u32) -> Result<Option<Version>, Touched> {
        self.touched()
    }

    fn check(&self, _search: &SearchId, _day: Date) -> Result<Option<CheckRecord>, Touched> {
        self.touched()
    }

    fn put(&mut self, _search: &SearchId, _write: &Write) -> Result<(), Touched> {
        self.touched()
    }

    fn put_check_if_absent(
        &mut self,
        _search: &SearchId,
        _check: &CheckRecord,
    ) -> Result<bool, Touched> {
        self.touched()
    }

    fn checks(&self, _search: &SearchId) -> Result<Vec<CheckRecord>, Touched> {
        self.touched()
    }

    fn changes(&self, _search: &SearchId) -> Result<Vec<Change>, Touched> {
        self.touched()
    }

    fn versions(&self, _key: &SailingKey) -> Result<Vec<Version>, Touched> {
        self.touched()
    }
}

impl history::SailingIds for Untouchable {
    fn sailing_id(&self, _key: &SailingKey) -> Result<Option<Uuid>, Touched> {
        self.touched()
    }

    fn sailing_lookup(&self, _id: Uuid) -> Result<Option<SailingKey>, Touched> {
        self.touched()
    }
}

impl store::SettingsStore for Untouchable {
    type Error = Touched;

    fn settings(&self) -> Result<store::Settings, Touched> {
        self.touched()
    }

    fn put_settings(&mut self, _settings: &store::Settings) -> Result<(), Touched> {
        self.touched()
    }
}

impl Queue for Untouchable {
    fn send_batch(&mut self, _batch: &[Message]) -> Result<Vec<Delivery>, String> {
        self.calls.add_one();
        Err("touched".to_owned())
    }
}

#[test]
fn options_touches_no_store_and_no_queue() {
    let api = Api::new(&settings()).expect("The settings are good");
    let mut accounts = Untouchable::default();
    let mut watches = Untouchable::default();
    let history = Untouchable::default();
    let mut queue = Untouchable::default();
    let mut settings = Untouchable::default();
    for (path, _) in routes() {
        for authorization in bad_authorizations()
            .into_iter()
            .chain([Some(Token::alice().bearer())])
        {
            let mut request = request("OPTIONS", &path, None, Some("{}"));
            request.authorization.clone_from(&authorization);

            let response = api.handle(
                &mut accounts,
                &mut watches,
                &history,
                &mut queue,
                &mut settings,
                &request,
                NOW,
            );

            check_every_response(&request, &response);
            assert_preflight(&response, &format!("OPTIONS {path}"));
        }
    }
    assert_eq!(accounts.calls.get(), 0, "The users' store was called");
    assert_eq!(watches.calls.get(), 0, "The watches' store was called");
    assert_eq!(history.calls.get(), 0, "The history was called");
    assert_eq!(queue.calls.get(), 0, "The queue was called");
    assert_eq!(settings.calls.get(), 0, "The settings were read");
}

#[test]
fn the_untouchable_store_counts_a_call() {
    // Proves each counter above can find a call before its zero is believed.
    let api = Api::new(&settings()).expect("The settings are good");
    let mut accounts = Untouchable::default();
    let mut watches = Untouchable::default();
    let history = Untouchable::default();
    let mut queue = Untouchable::default();
    let mut settings = Untouchable::default();
    let request = request("GET", "/watches", Some(&Token::alice()), None);

    let response = api.handle(
        &mut accounts,
        &mut watches,
        &history,
        &mut queue,
        &mut settings,
        &request,
        NOW,
    );

    assert_eq!(response.status, 500);
    assert!(accounts.calls.get() + watches.calls.get() > 0);

    // The history is read for a watch's sailings once the caller's own watch is found.
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let request = crate::common::request(
        "GET",
        &format!("/sailings?watch={id}"),
        Some(&Token::alice()),
        None,
    );

    let response = harness.api.handle(
        &mut harness.store,
        &mut harness.watches,
        &history,
        &mut harness.queue,
        &mut harness.settings,
        &request,
        NOW,
    );

    assert_eq!(response.status, 500);
    assert!(history.calls.get() > 0);
}
