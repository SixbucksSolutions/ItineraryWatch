//! The routes: `GET /`, `POST /login`, `GET` and `PATCH /users/{id}`, the watches' five (`GET`
//! and `POST /watches`, `GET`, `PATCH` and `DELETE /watches/{id}`), which [`crate::watches`]
//! answers, and the sailings' two (`GET /sailings/{line}/{ship}/{date}` and
//! `GET /sailings?watch={id}`), which [`crate::sailings`] answers.

use account::{AccountStore, MadeUser, TimeZone, User, UserId};
use dispatcher_lambda::{Failed, Queue};
use history::Store;
use serde_json::{Map, Value, json};
use watch::{EmailAddress, OwnedWatchStore, Watch};

use crate::config::{ConfigError, TokenSettings, check_publishable_key};
use crate::event::{ApiRequest, ApiResponse, CACHE_CONTROL};
use crate::page::page;
use crate::token::{Caller, Refusal, Verifier};
use crate::{sailings, watches};

/// The route pattern of a path no route has, for the log line.
const NO_ROUTE: &str = "other";

/// The API: its verifier and its demo page.
#[derive(Clone, Debug)]
pub struct Api {
    verifier: Verifier,
    html: String,
    policy: String,
}

/// What [`Api::respond`] did, for the log line: the response, the route's pattern, the refusal's
/// name and what was queued, none of which holds an address, a token, a `sub` or a URL outside the
/// response's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handled {
    /// The response.
    pub response: ApiResponse,
    /// The route's pattern, such as `/users/{id}`, never the raw path; `other` for no route.
    pub route: &'static str,
    /// On a 401, why: a [`Refusal`]'s name, or `email` for a login whose token has no valid
    /// `email` claim.
    pub refusal: Option<&'static str>,
    /// How many searches that no watch held before the write were queued for their check
    /// (E0.7-T03-S01, D104).
    pub queued: usize,
    /// Each such search the queue did not take, by its id and its error's code only, never a URL,
    /// a queue's address or an error's message. **The watch's write stands**, and the response
    /// is still a success: the next day's dispatcher queues the search.
    pub unqueued: Vec<Failed>,
    /// How many searches that no watch held before the write were not sent, since the request
    /// came in the last 20 minutes of its UTC day; the next day's dispatcher queues them.
    pub held_back: usize,
}

impl Handled {
    /// What a request that queued nothing did.
    const fn of(response: ApiResponse, route: &'static str, refusal: Option<&'static str>) -> Self {
        Self {
            response,
            route,
            refusal,
            queued: 0,
            unqueued: Vec::new(),
            held_back: 0,
        }
    }
}

/// A route, from the path alone.
enum Route<'a> {
    /// `/`, the demo page.
    Page,
    /// `/login`.
    Login,
    /// `/users/{id}`, with the segment as sent.
    User(&'a str),
    /// `/watches`.
    Watches,
    /// `/watches/{id}`, with the segment as sent.
    Watch(&'a str),
    /// `/sailings/{line}/{ship}/{date}`, with the three segments as sent.
    Sailing(&'a str, &'a str, &'a str),
    /// `/sailings`, whose query names a watch.
    Sailings,
}

impl Route<'_> {
    /// The pattern, for the log line.
    const fn pattern(&self) -> &'static str {
        match self {
            Self::Page => "/",
            Self::Login => "/login",
            Self::User(_) => "/users/{id}",
            Self::Watches => "/watches",
            Self::Watch(_) => "/watches/{id}",
            Self::Sailing(..) => "/sailings/{line}/{ship}/{date}",
            Self::Sailings => "/sailings",
        }
    }

    /// The methods the route answers, as an `Allow` header lists them.
    const fn allow(&self) -> &'static str {
        match self {
            Self::Page | Self::Sailing(..) | Self::Sailings => "GET",
            Self::Login => "POST",
            Self::User(_) => "GET, PATCH",
            Self::Watches => "GET, POST",
            Self::Watch(_) => "GET, PATCH, DELETE",
        }
    }
}

/// The route of `path`: exact, with no trailing slash; `/users/` or `/watches/` followed by one
/// non-empty segment; and `/sailings/` followed by exactly three segments, which MAY be empty, so
/// that the route's own 404 comes after authentication.
fn route(path: &str) -> Option<Route<'_>> {
    match path {
        "/" => Some(Route::Page),
        "/login" => Some(Route::Login),
        "/watches" => Some(Route::Watches),
        "/sailings" => Some(Route::Sailings),
        _ => segment(path, "/users/")
            .map(Route::User)
            .or_else(|| segment(path, "/watches/").map(Route::Watch))
            .or_else(|| sailing_segments(path)),
    }
}

/// `/sailings/{line}/{ship}/{date}`: the three segments after `/sailings/`, each as sent.
fn sailing_segments(path: &str) -> Option<Route<'_>> {
    let mut parts = path.strip_prefix("/sailings/")?.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(line), Some(ship), Some(date), None) => Some(Route::Sailing(line, ship, date)),
        _ => None,
    }
}

/// The answer to `OPTIONS`, the CORS preflight's method, on a path [`route`] knows (D127): a 204
/// with no body and only `Cache-Control`, before authentication and before the 405. **It reads
/// no token, no store, the history's included, and no queue.** It carries no `Allow` and no CORS header: API Gateway adds
/// the CORS configuration's headers to it, its max-age of a day among them, which is what lets a
/// browser cache the preflight. `None` for every other method, which the route answers as before.
/// The method is matched exactly, as every route's is.
fn preflight(method: &str) -> Option<ApiResponse> {
    (method == "OPTIONS").then(ApiResponse::no_content)
}

/// The one non-empty segment after `prefix`, with no `/` in it.
fn segment<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix)
        .filter(|id| !id.is_empty() && !id.contains('/'))
}

/// What a route answered with, on success.
pub(crate) enum Answer {
    /// The caller's own user: 200.
    User(User),
    /// One of the caller's watches: 201 with its `Location` when `made`, and 200 otherwise, with
    /// what its write queued.
    Watch {
        /// Whether `POST /watches` made it.
        made: bool,
        /// The watch, as stored.
        watch: Watch,
        /// The searches queued for their check, and those the queue did not take.
        queued: Queued,
    },
    /// The caller's watches: 200.
    Watches(Vec<Watch>),
    /// The caller's watch was removed: 204.
    Removed,
    /// A sailing's history: 200, cached by the caller's browser for `max_age` seconds.
    Sailing {
        /// The answer's body.
        body: Value,
        /// The seconds until the next 12:00:00 UTC.
        max_age: u64,
    },
    /// The sailings a watch's searches have listed: 200.
    Sailings(Value),
}

/// What a watch's write queued.
#[derive(Default)]
pub(crate) struct Queued {
    /// How many searches the queue took.
    pub(crate) sent: usize,
    /// Each search it did not, by its id and its error's code.
    pub(crate) failed: Vec<Failed>,
    /// How many new searches were not sent, from 23:40:00 UTC on, for the next day's dispatcher.
    pub(crate) held_back: usize,
}

/// How a route ended other than with an [`Answer`].
pub(crate) enum Failure {
    /// The token was refused, or lacks what the route needs: 401, with the log's name.
    Unauthorized(&'static str),
    /// No such user, watch or sailing, or not the caller's: 404.
    NotFound,
    /// The body is not the route's shape: 400.
    InvalidBody,
    /// The time zone is not in the database: 400.
    InvalidTimeZone,
    /// A watch's body breaks a rule: 400, with its code and a sentence that holds nothing the
    /// body held.
    InvalidWatch {
        /// The error's code, such as `invalid_title`.
        code: &'static str,
        /// The sentence.
        message: String,
    },
    /// The caller has no user yet, so cannot make a watch: 409.
    NoUser,
    /// The store failed, or holds what it MUST NOT: 500, with no detail.
    Store,
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        Self::Unauthorized(refusal.name())
    }
}

impl Api {
    /// The API for `settings` and Clerk's `publishable_key`, each checked as the variables are.
    ///
    /// # Errors
    ///
    /// A [`ConfigError`] naming the variable whose setting breaks its rule.
    pub fn new(settings: &TokenSettings, publishable_key: &str) -> Result<Self, ConfigError> {
        let verifier = Verifier::new(settings)?;
        check_publishable_key(publishable_key)?;
        let (html, policy) = page(&settings.issuer, publishable_key);
        Ok(Self {
            verifier,
            html,
            policy,
        })
    }

    /// The demo page's HTML and its Content-Security-Policy header value, as `GET /` sends them.
    #[must_use]
    pub fn page(&self) -> (&str, &str) {
        (&self.html, &self.policy)
    }

    /// Answers one request at `now`, in Unix seconds, over the users in `accounts`, the watches in
    /// `watches`, the searches' and sailings' history in `history`, which it only reads, and the
    /// checks queue `queue`. **It never panics on any input; a store error is a 500 with no
    /// detail.**
    pub fn handle<A, W, H, Q>(
        &self,
        accounts: &mut A,
        watches: &mut W,
        history: &H,
        queue: &mut Q,
        request: &ApiRequest,
        now: u64,
    ) -> ApiResponse
    where
        A: AccountStore,
        W: OwnedWatchStore,
        H: Store,
        Q: Queue,
    {
        self.respond(accounts, watches, history, queue, request, now)
            .response
    }

    /// Answers one request as [`Api::handle`] does, with what the log line needs.
    pub fn respond<A, W, H, Q>(
        &self,
        accounts: &mut A,
        watches: &mut W,
        history: &H,
        queue: &mut Q,
        request: &ApiRequest,
        now: u64,
    ) -> Handled
    where
        A: AccountStore,
        W: OwnedWatchStore,
        H: Store,
        Q: Queue,
    {
        let Some(route) = route(&request.path) else {
            return Handled::of(not_found(), NO_ROUTE, None);
        };
        let pattern = route.pattern();
        if let Some(response) = preflight(&request.method) {
            return Handled::of(response, pattern, None);
        }
        let body = request.body.as_deref();
        let caller = || self.caller(request, now);
        let outcome = match (&route, request.method.as_str()) {
            (Route::Page, "GET") => return Handled::of(self.page_response(), pattern, None),
            (Route::Login, "POST") => self.login(accounts, request, now).map(Answer::User),
            (Route::User(id), "GET") => caller()
                .and_then(|caller| own_user(accounts, &caller, id))
                .map(Answer::User),
            (Route::User(id), "PATCH") => caller()
                .and_then(|caller| set_time_zone(accounts, &caller, id, body))
                .map(Answer::User),
            (Route::Watches, "GET") => {
                caller().and_then(|caller| watches::list(accounts, watches, &caller))
            }
            (Route::Watches, "POST") => caller()
                .and_then(|caller| watches::make(accounts, watches, queue, &caller, body, now)),
            (Route::Watch(id), "GET") => {
                caller().and_then(|caller| watches::read(accounts, watches, &caller, id))
            }
            (Route::Watch(id), "PATCH") => caller().and_then(|caller| {
                watches::change(accounts, watches, queue, &caller, id, body, now)
            }),
            (Route::Watch(id), "DELETE") => {
                caller().and_then(|caller| watches::remove(accounts, watches, &caller, id))
            }
            (Route::Sailing(line, ship, date), "GET") => caller().and_then(|caller| {
                sailings::sailing(
                    accounts,
                    watches,
                    history,
                    &caller,
                    (line, ship, date),
                    &request.query,
                    now,
                )
            }),
            (Route::Sailings, "GET") => caller().and_then(|caller| {
                sailings::of_watch(accounts, watches, history, &caller, &request.query)
            }),
            _ => {
                let mut response = ApiResponse::error(
                    405,
                    "method_not_allowed",
                    "This path does not answer that method.",
                );
                response
                    .headers
                    .push(("Allow".to_owned(), route.allow().to_owned()));
                return Handled::of(response, pattern, None);
            }
        };
        match outcome {
            Ok(answer) => answered(answer, pattern),
            Err(failure) => {
                let (response, refusal) = failed(failure);
                Handled::of(response, pattern, refusal)
            }
        }
    }

    /// The demo page, with its policy.
    fn page_response(&self) -> ApiResponse {
        ApiResponse {
            status: 200,
            headers: vec![
                (CACHE_CONTROL.0.to_owned(), CACHE_CONTROL.1.to_owned()),
                (
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                ),
                ("Content-Security-Policy".to_owned(), self.policy.clone()),
            ],
            body: self.html.clone(),
        }
    }

    /// The caller, verified.
    fn caller(&self, request: &ApiRequest, now: u64) -> Result<Caller, Failure> {
        Ok(self
            .verifier
            .verify(request.authorization.as_deref(), now)?)
    }

    /// `POST /login`: the caller's user, found through its identity or made, with its address
    /// brought up to the token's.
    fn login<A: AccountStore>(
        &self,
        store: &mut A,
        request: &ApiRequest,
        now: u64,
    ) -> Result<User, Failure> {
        let caller = self.caller(request, now)?;
        let email = caller.email().ok_or(Failure::Unauthorized("email"))?;
        let identity = caller.identity();
        match store
            .user_for_identity(identity)
            .map_err(|_| Failure::Store)?
        {
            Some(user) if user.email() == email => Ok(user),
            Some(user) => refresh(store, user.id(), email),
            None => match store
                .make_user(identity, email)
                .map_err(|_| Failure::Store)?
            {
                MadeUser::Made(user) => Ok(user),
                // Another login made it first: its user, with this token's address.
                MadeUser::Existing(id) => refresh(store, &id, email),
            },
        }
    }
}

/// The response and the log's refusal for a route's success.
fn answered(answer: Answer, route: &'static str) -> Handled {
    match answer {
        Answer::User(user) => Handled::of(user_response(&user), route, None),
        Answer::Watches(list) => {
            let watches: Option<Vec<Value>> = list.iter().map(watch_json).collect();
            let response = watches.map_or_else(internal_error, |watches| {
                ApiResponse::json(200, &json!({ "watches": watches }))
            });
            Handled::of(response, route, None)
        }
        Answer::Watch {
            made,
            watch,
            queued,
        } => {
            let response = watch_json(&watch).map_or_else(internal_error, |json| {
                let mut response = ApiResponse::json(if made { 201 } else { 200 }, &json);
                if made {
                    response
                        .headers
                        .push(("Location".to_owned(), format!("/watches/{}", watch.id())));
                }
                response
            });
            Handled {
                response,
                route,
                refusal: None,
                queued: queued.sent,
                unqueued: queued.failed,
                held_back: queued.held_back,
            }
        }
        Answer::Removed => Handled::of(ApiResponse::no_content(), route, None),
        Answer::Sailing { body, max_age } => Handled::of(
            ApiResponse::json_cached(200, &body, &format!("private, max-age={max_age}")),
            route,
            None,
        ),
        Answer::Sailings(body) => Handled::of(ApiResponse::json(200, &body), route, None),
    }
}

/// The response and the log's refusal for a route's failure.
fn failed(failure: Failure) -> (ApiResponse, Option<&'static str>) {
    match failure {
        Failure::Unauthorized(name) => (unauthorized(), Some(name)),
        Failure::NotFound => (not_found(), None),
        Failure::InvalidBody => (
            ApiResponse::error(
                400,
                "invalid_body",
                "The body MUST be exactly {\"timeZone\": \"<IANA name>\"} or \
                 {\"timeZone\": null}.",
            ),
            None,
        ),
        Failure::InvalidTimeZone => (
            ApiResponse::error(
                400,
                "invalid_time_zone",
                "The time zone is not a name in the IANA time zone database.",
            ),
            None,
        ),
        Failure::InvalidWatch { code, message } => (ApiResponse::error(400, code, &message), None),
        Failure::NoUser => (
            ApiResponse::error(
                409,
                "no_user",
                "The caller has no user yet: POST /login makes it.",
            ),
            None,
        ),
        Failure::Store => (internal_error(), None),
    }
}

/// A watch as its owner reads it: `{"id", "title", "searches": [{"cruiseLine", "url"}]}`, the
/// watch crate's JSON for a search. **It holds no `owner`**, which is the caller's own id.
fn watch_json(watch: &Watch) -> Option<Value> {
    let searches = serde_json::to_value(watch.searches()).ok()?;
    Some(json!({
        "id": watch.id().as_str(),
        "title": watch.title(),
        "searches": searches,
    }))
}

/// Gives the user `id` the address `email`, through the store.
fn refresh<A: AccountStore>(
    store: &mut A,
    id: &UserId,
    email: &EmailAddress,
) -> Result<User, Failure> {
    store
        .refresh_email(id, email)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::Store)
}

/// `GET /users/{id}`: the user the caller's identity points at, when `id` is its id. **No other
/// user is read** (D108): a malformed id, another id and a caller with no user are each 404.
fn own_user<A: AccountStore>(store: &A, caller: &Caller, id: &str) -> Result<User, Failure> {
    let wanted = UserId::parse(id).map_err(|_| Failure::NotFound)?;
    let user = store
        .user_for_identity(caller.identity())
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?;
    if *user.id() == wanted {
        Ok(user)
    } else {
        Err(Failure::NotFound)
    }
}

/// `PATCH /users/{id}`: sets or clears the caller's own time zone, and 404 for any other id.
fn set_time_zone<A: AccountStore>(
    store: &mut A,
    caller: &Caller,
    id: &str,
    body: Option<&[u8]>,
) -> Result<User, Failure> {
    let user = own_user(store, caller, id)?;
    let zone = time_zone_of(body)?;
    store
        .set_time_zone(user.id(), zone.as_ref())
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::Store)
}

/// The time zone a `PATCH /users/{id}` body sets: exactly `{"timeZone": "<IANA name>"}`, in the
/// database's spelling, or `{"timeZone": null}` for none.
fn time_zone_of(body: Option<&[u8]>) -> Result<Option<TimeZone>, Failure> {
    let body: Map<String, Value> = serde_json::from_slice(body.ok_or(Failure::InvalidBody)?)
        .map_err(|_| Failure::InvalidBody)?;
    if body.len() != 1 {
        return Err(Failure::InvalidBody);
    }
    match body.get("timeZone") {
        Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => {
            let zone = jiff::tz::db()
                .get(name)
                .map_err(|_| Failure::InvalidTimeZone)?;
            let name = zone.iana_name().unwrap_or(name);
            TimeZone::new(name)
                .map(Some)
                .map_err(|_| Failure::InvalidTimeZone)
        }
        _ => Err(Failure::InvalidBody),
    }
}

/// The caller's own user, as JSON: `{"id", "email", "timeZone"}`.
fn user_response(user: &User) -> ApiResponse {
    match serde_json::to_value(user) {
        Ok(json) => ApiResponse::json(200, &json),
        Err(_) => internal_error(),
    }
}

/// The one 500, with no detail.
fn internal_error() -> ApiResponse {
    ApiResponse::error(500, "internal_error", "The request could not be completed.")
}

/// The one 401, whatever the refusal, so that a caller learns nothing from it.
fn unauthorized() -> ApiResponse {
    ApiResponse::error(
        401,
        "unauthorized",
        "The request needs a valid session token in its Authorization header.",
    )
}

/// The one 404, for a path no route has, and a user, a watch or a sailing that is not the caller's
/// alike (D113).
fn not_found() -> ApiResponse {
    ApiResponse::error(404, "not_found", "Nothing is here.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_routed_exactly() {
        assert!(matches!(route("/"), Some(Route::Page)));
        assert!(matches!(route("/login"), Some(Route::Login)));
        assert!(matches!(route("/users/abc"), Some(Route::User("abc"))));
        assert!(matches!(route("/watches"), Some(Route::Watches)));
        assert!(matches!(route("/watches/abc"), Some(Route::Watch("abc"))));
        assert!(matches!(route("/sailings"), Some(Route::Sailings)));
        assert!(matches!(
            route("/sailings/celebrity/Celebrity Eclipse/2028-01-17"),
            Some(Route::Sailing(
                "celebrity",
                "Celebrity Eclipse",
                "2028-01-17"
            ))
        ));
        // A segment is given to its route as API Gateway hands it over, never decoded (D128).
        assert!(matches!(
            route("/sailings/celebrity/Celebrity%20Eclipse/2028-01-17"),
            Some(Route::Sailing(
                "celebrity",
                "Celebrity%20Eclipse",
                "2028-01-17"
            ))
        ));
        // Empty segments are routed, so that their 404 comes after authentication.
        assert!(matches!(
            route("/sailings/celebrity//2028-01-17"),
            Some(Route::Sailing("celebrity", "", "2028-01-17"))
        ));
        for path in [
            "/watches/",
            "/watches/a/b",
            "/watches/a/",
            "/Watches",
            "/watches?x=1",
            "",
            "/login/",
            "/LOGIN",
            "/users",
            "/users/",
            "/users/a/b",
            "/users/a/",
            "//",
            "/index.html",
            "/login?x=1",
            "/sailings/",
            "/sailings/celebrity",
            "/sailings/celebrity/Eclipse",
            "/sailings/celebrity/Eclipse/2028-01-17/",
            "/sailings/celebrity/Eclipse/2028-01-17/x",
            // A ship named `A/B`, whose `%2F` API Gateway has made a segment break (D128).
            "/sailings/celebrity/A/B/2028-01-17",
            "/Sailings",
            "/sailings?watch=x",
        ] {
            assert!(route(path).is_none(), "{path}");
        }
    }

    #[test]
    fn options_is_a_204_with_no_body_and_only_cache_control() {
        let response = preflight("OPTIONS").expect("OPTIONS is answered");
        assert_eq!(response.status, 204);
        assert_eq!(response.body, "");
        // `Cache-Control` alone: no `Allow`, and no CORS header, which API Gateway adds.
        assert_eq!(
            response.headers,
            [(CACHE_CONTROL.0.to_owned(), CACHE_CONTROL.1.to_owned())]
        );
    }

    #[test]
    fn only_options_exactly_is_a_preflight() {
        for method in [
            "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "TRACE", "CONNECT", "options",
            "Options", "OPTIONS ", "",
        ] {
            assert!(preflight(method).is_none(), "{method:?}");
        }
    }

    #[test]
    fn no_allow_list_names_options() {
        for path in [
            "/",
            "/login",
            "/users/abc",
            "/watches",
            "/watches/abc",
            "/sailings",
            "/sailings/celebrity/Celebrity Eclipse/2028-01-17",
        ] {
            let route = route(path).expect("A known path");
            assert!(!route.allow().contains("OPTIONS"), "{path}");
        }
    }

    #[test]
    fn a_body_is_exactly_one_time_zone_or_null() {
        let zone = |body: &str| time_zone_of(Some(body.as_bytes()));
        assert!(matches!(zone(r#"{"timeZone": null}"#), Ok(None)));
        assert!(matches!(
            zone(r#"{"timeZone": "Europe/Paris"}"#),
            Ok(Some(name)) if name.as_str() == "Europe/Paris"
        ));
        // The database's spelling is stored.
        assert!(matches!(
            zone(r#"{"timeZone": "europe/paris"}"#),
            Ok(Some(name)) if name.as_str() == "Europe/Paris"
        ));
        for body in [
            "",
            "null",
            "[]",
            "{}",
            r#"{"timeZone": 1}"#,
            r#"{"timeZone": ["Asia/Tokyo"]}"#,
            r#"{"timezone": "Asia/Tokyo"}"#,
            r#"{"timeZone": "Asia/Tokyo", "email": "one@example.com"}"#,
            "{\"timeZone\": \"Asia/Tokyo\"",
        ] {
            assert!(matches!(zone(body), Err(Failure::InvalidBody)), "{body}");
        }
        assert!(matches!(time_zone_of(None), Err(Failure::InvalidBody)));
        for name in [
            "Mars/Olympus_Mons",
            "",
            "Europe/Paris ",
            "+05:00",
            "EST5EDT,M3.2.0",
        ] {
            let body = serde_json::json!({ "timeZone": name }).to_string();
            assert!(
                matches!(zone(&body), Err(Failure::InvalidTimeZone)),
                "{name}"
            );
        }
    }
}
