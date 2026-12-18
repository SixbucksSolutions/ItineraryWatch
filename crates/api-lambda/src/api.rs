//! The routes: `POST /login`, `GET` and `PATCH /users/{id}`, the watches' five (`GET`
//! and `POST /watches`, `GET`, `PATCH` and `DELETE /watches/{id}`), which [`crate::watches`]
//! answers, and the sailings' two (`GET /sailings/{id}` and `GET /sailings?watch={id}`), which
//! [`crate::sailings`] answers. **`/sailings/{line}/{ship}/{date}` is no route** since
//! E0.8-T06-S01 (D140, 3): it is the one 404, with no redirect. The admin routes' five (`GET
//! /admin/searches`, `GET /admin/lines`, `GET` and `PATCH /admin/settings`, E0.9-T02-S01, and `GET
//! /admin/users`, E0.12-T02-S05), which [`crate::admin`] answers, each after [`Api::admin`]'s
//! check.
//!
//! **`X-Act-As` is checked in one place, [`Api::acting`]** (E0.12-T02-S05, D212, D252), on every
//! request that carries it, after the preflight, the routing and the 405, and before any route
//! reads anything. Anything but an admin acting as a user who is not one is the one 404; while
//! acting, every route answers as the acted user, and the admin routes and `POST /login` are the
//! one 404, with nothing written.

use account::{AccountStore, MadeUser, TimeZone, User, UserId};
use dispatcher_lambda::{Failed, Queue};
use history::SailingIds;
use serde_json::{Map, Value, json};
use store::SettingsStore;
use watch::{EmailAddress, OwnedWatchStore, Watch};

use crate::checks::ChecksFacts;
use crate::config::{ConfigError, TokenSettings};
use crate::event::{ApiRequest, ApiResponse};
use crate::log::{Level, LogLine};
use crate::token::{Caller, Refusal, Verifier};
use crate::{admin, sailings, watches};

/// The route pattern of a path no route has, for the log line.
const NO_ROUTE: &str = "other";

/// The API: its verifier.
#[derive(Clone, Debug)]
pub struct Api {
    verifier: Verifier,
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
    /// How many searches that no watch held before the write were not queued since their cruise
    /// line is paused (E0.9-T02-S03, D152); the dispatcher skips them too, until the line is
    /// resumed.
    pub paused: usize,
    /// Whom an admin acted as, when the request carried `X-Act-As` and passed its check
    /// (E0.12-T02-S05, D252): the two user ids, for the log line, and nothing else of either.
    pub acting: Option<Acted>,
}

/// The two user ids of a request made while acting, for its log line (E0.12-T02-S05, D212, D252):
/// **the admin's and the acted user's, and nothing else of either**, no address, `sub` or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Acted {
    /// The admin's own user id, the one their identity points at.
    pub admin: UserId,
    /// The id of the user the admin acted as.
    pub user: UserId,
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
            paused: 0,
            acting: None,
        }
    }

    /// The request's log lines, for `method` as [`method_name`](crate::method_name) gives it: **one
    /// line holding the method, the route's pattern, the status, on a 401 the refusal's name, the
    /// count of searches queued, and, while acting, the admin's user id and the acted user's**
    /// (E0.12-T02-S05, D252), and nothing else; then one line for searches held back, one for
    /// searches of a paused line, and one warning for each search the queue did not take, by its
    /// id and its error's code only. **No line holds an address, a token, a `sub`, a body, a
    /// header's value but the two ids, a URL, a queue's address or a client's address.**
    #[must_use]
    pub fn log_lines(&self, method: &str) -> Vec<LogLine> {
        let status = self.response.status;
        let route = self.route;
        let queued = self.queued;
        let acting = self.acting.map_or_else(String::new, |acted| {
            format!(", admin {}, acting as {}", acted.admin, acted.user)
        });
        let first = match self.refusal {
            Some(refusal) => LogLine::new(
                Level::Info,
                format!("Request {method} {route}: status {status}, refusal {refusal}{acting}"),
            ),
            None if status >= 500 => LogLine::new(
                Level::Error,
                format!("Request {method} {route}: status {status}{acting}"),
            ),
            None if queued > 0 => LogLine::new(
                Level::Info,
                format!("Request {method} {route}: status {status}, queued {queued}{acting}"),
            ),
            None => LogLine::new(
                Level::Info,
                format!("Request {method} {route}: status {status}{acting}"),
            ),
        };
        let mut lines = vec![first];
        if self.held_back > 0 {
            lines.push(LogLine::new(
                Level::Info,
                format!(
                    "Request {method} {route}: {} new searches held back for the next day's \
                     dispatcher",
                    self.held_back
                ),
            ));
        }
        if self.paused > 0 {
            lines.push(LogLine::new(
                Level::Info,
                format!(
                    "Request {method} {route}: {} new searches of a paused line not queued",
                    self.paused
                ),
            ));
        }
        for failed in &self.unqueued {
            lines.push(LogLine::new(
                Level::Warn,
                format!(
                    "Request {method} {route}: search {} was not queued: code {}",
                    failed.search_id, failed.code
                ),
            ));
        }
        lines
    }
}

/// An admin acting as another user, checked by [`Api::acting`] (E0.12-T02-S05, D252).
pub(crate) struct Acting {
    /// The admin's own user id, the one their identity points at.
    admin: UserId,
    /// The user acted as, as their own item holds them: stored, and not an admin.
    user: User,
}

impl Acting {
    /// The two ids, for the log line.
    fn acted(&self) -> Acted {
        Acted {
            admin: self.admin,
            user: *self.user.id(),
        }
    }
}

/// Whom a route answers for (E0.12-T02-S05, D252): **the caller, through the user their own
/// identity points at** (D108), **or the user an admin acts as**, already checked by
/// [`Api::acting`], whose own item was read there.
pub(crate) enum Who<'a> {
    /// The caller, as their token says, with no `X-Act-As`.
    Caller(Caller),
    /// An admin acting as another user.
    Acting(&'a Acting),
}

impl Who<'_> {
    /// The user the route answers for, if there is one: the one the caller's identity points at
    /// (D108), or the acted user. A caller with no user yet has none.
    pub(crate) fn user<A: AccountStore>(&self, accounts: &A) -> Result<Option<User>, Failure> {
        match self {
            Self::Caller(caller) => accounts
                .user_for_identity(caller.identity())
                .map_err(|_| Failure::Store),
            Self::Acting(acting) => Ok(Some(acting.user.clone())),
        }
    }
}

/// A route, from the path alone.
enum Route<'a> {
    /// `/login`.
    Login,
    /// `/users/{id}`, with the segment as sent.
    User(&'a str),
    /// `/watches`.
    Watches,
    /// `/watches/{id}`, with the segment as sent.
    Watch(&'a str),
    /// `/sailings/{id}`, with the segment as sent.
    Sailing(&'a str),
    /// `/sailings`, whose query names a watch.
    Sailings,
    /// `/admin/searches`.
    AdminSearches,
    /// `/admin/lines`.
    AdminLines,
    /// `/admin/settings`.
    AdminSettings,
    /// `/admin/users` (E0.12-T02-S05).
    AdminUsers,
}

impl Route<'_> {
    /// The pattern, for the log line.
    const fn pattern(&self) -> &'static str {
        match self {
            Self::Login => "/login",
            Self::User(_) => "/users/{id}",
            Self::Watches => "/watches",
            Self::Watch(_) => "/watches/{id}",
            Self::Sailing(_) => "/sailings/{id}",
            Self::Sailings => "/sailings",
            Self::AdminSearches => "/admin/searches",
            Self::AdminLines => "/admin/lines",
            Self::AdminSettings => "/admin/settings",
            Self::AdminUsers => "/admin/users",
        }
    }

    /// Whether the route serves `method`, matched exactly: the methods [`Route::allow`] lists, and
    /// an admin route's own, which it lists to no one.
    fn serves(&self, method: &str) -> bool {
        match self {
            Self::Sailing(_)
            | Self::Sailings
            | Self::AdminSearches
            | Self::AdminLines
            | Self::AdminUsers => method == "GET",
            Self::Login => method == "POST",
            Self::User(_) | Self::AdminSettings => matches!(method, "GET" | "PATCH"),
            Self::Watches => matches!(method, "GET" | "POST"),
            Self::Watch(_) => matches!(method, "GET" | "PATCH" | "DELETE"),
        }
    }

    /// Whether the route is an admin route, which answers only an admin who is not acting.
    const fn is_admin(&self) -> bool {
        matches!(
            self,
            Self::AdminSearches | Self::AdminLines | Self::AdminSettings | Self::AdminUsers
        )
    }

    /// The methods the route answers, as an `Allow` header lists them; `None` for an admin
    /// route, **which answers a method it does not serve with the one 404**, with no 405 and no
    /// `Allow`, exactly as a path no route has (D152), so that no one can tell it exists.
    const fn allow(&self) -> Option<&'static str> {
        match self {
            Self::Sailing(_) | Self::Sailings => Some("GET"),
            Self::Login => Some("POST"),
            Self::User(_) => Some("GET, PATCH"),
            Self::Watches => Some("GET, POST"),
            Self::Watch(_) => Some("GET, PATCH, DELETE"),
            Self::AdminSearches | Self::AdminLines | Self::AdminSettings | Self::AdminUsers => None,
        }
    }
}

/// The route of `path`: exact, with no trailing slash; and `/users/`, `/watches/` or `/sailings/`
/// followed by one non-empty segment. **`/sailings/{line}/{ship}/{date}`, the path before
/// E0.8-T06-S01, is three segments, and so no route** (D140, 3). The admin paths are exact, as
/// `/login` is (E0.9-T02-S01).
fn route(path: &str) -> Option<Route<'_>> {
    match path {
        "/login" => Some(Route::Login),
        "/watches" => Some(Route::Watches),
        "/sailings" => Some(Route::Sailings),
        "/admin/searches" => Some(Route::AdminSearches),
        "/admin/lines" => Some(Route::AdminLines),
        "/admin/settings" => Some(Route::AdminSettings),
        "/admin/users" => Some(Route::AdminUsers),
        _ => segment(path, "/users/")
            .map(Route::User)
            .or_else(|| segment(path, "/watches/").map(Route::Watch))
            .or_else(|| segment(path, "/sailings/").map(Route::Sailing)),
    }
}

/// The answer to `OPTIONS`, the CORS preflight's method, **on every path, one no route has
/// included** (D127, D152): a 204 with no body and only `Cache-Control`, before the path is
/// routed, before authentication and before the 405, so that a preflight never tells one path
/// from another, an admin path from an unknown one included. **It reads no token, no store, the
/// history's and the settings' included, and no queue.** It carries no `Allow` and no CORS
/// header: API Gateway adds the CORS configuration's headers to it, its max-age of a day among
/// them, which is what lets a browser cache the preflight. `None` for every other method, which
/// the path answers as before. The method is matched exactly, as every route's is.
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
    /// The caller's watches, and whether the instance's checks have stopped: 200.
    Watches {
        /// The caller's own watches.
        watches: Vec<Watch>,
        /// The instance's `lastCheckDay` and `checksStopped` (D247).
        checks: ChecksFacts,
    },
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
    /// An admin route's answer: 200.
    Admin(Value),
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
    /// How many new searches were not queued since their cruise line is paused (E0.9-T02-S03).
    pub(crate) paused: usize,
}

/// How a route ended other than with an [`Answer`].
#[derive(Debug)]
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
    /// A settings body breaks a rule: 400, with its code and a sentence that holds nothing the
    /// body held (E0.9-T02-S01, D150).
    InvalidSettings {
        /// The error's code, such as `reminder_days_out_of_range`.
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
    /// The API for `settings`, checked as the variables are.
    ///
    /// # Errors
    ///
    /// A [`ConfigError`] naming the variable whose setting breaks its rule.
    pub fn new(settings: &TokenSettings) -> Result<Self, ConfigError> {
        let verifier = Verifier::new(settings)?;
        Ok(Self { verifier })
    }

    /// Answers one request at `now`, in Unix seconds, over the users in `accounts`, the watches in
    /// `watches`, the searches' and sailings' history in `history`, which it only reads, and the
    /// checks queue `queue`, and the instance's settings in `settings` (E0.9-T02-S03, D152). **It
    /// never panics on any input; a store error is a 500 with no detail.**
    #[expect(
        clippy::too_many_arguments,
        reason = "Each store and the queue is one argument, as D152's design gives the handler"
    )]
    pub fn handle<A, W, H, Q, S>(
        &self,
        accounts: &mut A,
        watches: &mut W,
        history: &H,
        queue: &mut Q,
        settings: &mut S,
        request: &ApiRequest,
        now: u64,
    ) -> ApiResponse
    where
        A: AccountStore + Sync,
        W: OwnedWatchStore,
        H: SailingIds + Sync,
        Q: Queue,
        S: SettingsStore,
    {
        self.respond(accounts, watches, history, queue, settings, request, now)
            .response
    }

    /// Answers one request as [`Api::handle`] does, with what the log line needs.
    #[expect(
        clippy::too_many_arguments,
        reason = "Each store and the queue is one argument, as D152's design gives the handler"
    )]
    pub fn respond<A, W, H, Q, S>(
        &self,
        accounts: &mut A,
        watches: &mut W,
        history: &H,
        queue: &mut Q,
        settings: &mut S,
        request: &ApiRequest,
        now: u64,
    ) -> Handled
    where
        A: AccountStore + Sync,
        W: OwnedWatchStore,
        H: SailingIds + Sync,
        Q: Queue,
        S: SettingsStore,
    {
        let route = route(&request.path);
        // The preflight comes first, on every path, an unknown one included (D152).
        if let Some(response) = preflight(&request.method) {
            return Handled::of(
                response,
                route.as_ref().map_or(NO_ROUTE, Route::pattern),
                None,
            );
        }
        let Some(route) = route else {
            return Handled::of(not_found(), NO_ROUTE, None);
        };
        let pattern = route.pattern();
        let method = request.method.as_str();
        if !route.serves(method) {
            return unserved(&route);
        }
        // `X-Act-As`, checked here and nowhere else, before any route reads anything (D252).
        let acting = match self.act_as(accounts, request, &route, now) {
            Ok(acting) => acting,
            Err(handled) => return *handled,
        };
        let acted = acting.as_ref().map(Acting::acted);
        let body = request.body.as_deref();
        let who = || -> Result<Who<'_>, Failure> {
            match &acting {
                Some(acting) => Ok(Who::Acting(acting)),
                None => Ok(Who::Caller(self.caller(request, now)?)),
            }
        };
        let outcome = match (&route, method) {
            (Route::Login, "POST") => self.login(accounts, request, now).map(Answer::User),
            (Route::User(id), "GET") => who()
                .and_then(|who| own_user(accounts, &who, id))
                .map(Answer::User),
            (Route::User(id), "PATCH") => who()
                .and_then(|who| set_time_zone(accounts, &who, id, body))
                .map(Answer::User),
            (Route::Watches, "GET") => {
                who().and_then(|who| watches::list(accounts, watches, history, settings, &who, now))
            }
            (Route::Watches, "POST") => who()
                .and_then(|who| watches::make(accounts, watches, queue, settings, &who, body, now)),
            (Route::Watch(id), "GET") => {
                who().and_then(|who| watches::read(accounts, watches, &who, id))
            }
            (Route::Watch(id), "PATCH") => who().and_then(|who| {
                watches::change(accounts, watches, queue, settings, &who, id, body, now)
            }),
            (Route::Watch(id), "DELETE") => {
                who().and_then(|who| watches::remove(accounts, watches, &who, id))
            }
            (Route::Sailing(id), "GET") => who().and_then(|who| {
                sailings::sailing(accounts, watches, history, &who, id, &request.query, now)
            }),
            (Route::Sailings, "GET") => who().and_then(|who| {
                sailings::of_watch(
                    accounts,
                    watches,
                    history,
                    settings,
                    &who,
                    &request.query,
                    now,
                )
            }),
            // Every admin route makes the admin check first, before it reads anything (D147, 1).
            (Route::AdminSearches, "GET") => self
                .admin(request, now)
                .and_then(|_| admin::searches(watches, history, settings)),
            (Route::AdminLines, "GET") => self
                .admin(request, now)
                .and_then(|_| admin::lines(watches, history, settings, now)),
            (Route::AdminSettings, "GET") => self
                .admin(request, now)
                .and_then(|_| admin::settings(settings)),
            // The check comes before the body is read, so a bad body is the one 404 too.
            (Route::AdminSettings, "PATCH") => self
                .admin(request, now)
                .and_then(|_| admin::change_settings(settings, body)),
            (Route::AdminUsers, "GET") => self
                .admin(request, now)
                .and_then(|_| admin::users(accounts)),
            // `Route::serves` let through only the pairs above.
            _ => Err(Failure::NotFound),
        };
        let mut handled = match outcome {
            Ok(answer) => answered(answer, pattern),
            Err(failure) => {
                let (response, refusal) = failed(failure);
                Handled::of(response, pattern, refusal)
            }
        };
        handled.acting = acted;
        handled
    }

    /// The request's `X-Act-As`, for `route`: `None` with no header; the admin and the acted user
    /// when [`Api::acting`] passes and the route is one the acted user could call; and otherwise
    /// what to answer at once: the check's one 404 (or a store's 500), or, **while acting, the one
    /// 404 of an admin route and of `POST /login`**, with nothing read beyond the check and nothing
    /// written, its log line naming the two ids (D212, D252).
    fn act_as<A: AccountStore>(
        &self,
        accounts: &A,
        request: &ApiRequest,
        route: &Route<'_>,
        now: u64,
    ) -> Result<Option<Acting>, Box<Handled>> {
        let Some(value) = request.act_as.as_deref() else {
            return Ok(None);
        };
        let pattern = route.pattern();
        let acting = self
            .acting(accounts, request, value, now)
            .map_err(|failure| {
                let (response, refusal) = failed(failure);
                Box::new(Handled::of(response, pattern, refusal))
            })?;
        if route.is_admin() || matches!(route, Route::Login) {
            let mut handled = Handled::of(not_found(), pattern, None);
            handled.acting = Some(acting.acted());
            return Err(Box::new(handled));
        }
        Ok(Some(acting))
    }

    /// The check of `X-Act-As` (E0.12-T02-S05, D212, D252), **the one place it is made**, on every
    /// request that carries it, whose `value` is the header's. **Anything but the following is
    /// the one 404** (D113), the same in headers and body as an unknown path's, so that the header
    /// tells no one anything:
    ///
    /// 1. **The caller's token is verified and its `admin` claim is `true`**; a missing or refused
    ///    token is the one 404 here, not the 401.
    /// 2. **The value is one `UUIDv4` in lowercase with hyphens**, checked as every user id is
    ///    (`account::UserId::parse`, D108), before anything is read: empty, uppercase, no hyphens,
    ///    braces, a URN, another version, or two values joined by a comma are each refused.
    /// 3. **The admin has a user of their own**, the one their identity points at, whose id the log
    ///    line names.
    /// 4. **The named user's own item is stored and is not an admin's** (its `admin` flag), and is
    ///    not the admin's own. A leftover user item (D108) passes, as D252 accepts.
    ///
    /// A store that cannot be read is the 500 any store error is.
    fn acting<A: AccountStore>(
        &self,
        accounts: &A,
        request: &ApiRequest,
        value: &str,
        now: u64,
    ) -> Result<Acting, Failure> {
        let caller = self.caller(request, now).map_err(|_| Failure::NotFound)?;
        if !caller.is_admin() {
            return Err(Failure::NotFound);
        }
        let wanted = UserId::parse(value).map_err(|_| Failure::NotFound)?;
        let admin = accounts
            .user_for_identity(caller.identity())
            .map_err(|_| Failure::Store)?
            .ok_or(Failure::NotFound)?;
        let user = accounts
            .user(&wanted)
            .map_err(|_| Failure::Store)?
            .ok_or(Failure::NotFound)?;
        if user.is_admin() || user.id() == admin.id() {
            return Err(Failure::NotFound);
        }
        Ok(Acting {
            admin: *admin.id(),
            user,
        })
    }

    /// The caller, verified.
    fn caller(&self, request: &ApiRequest, now: u64) -> Result<Caller, Failure> {
        Ok(self
            .verifier
            .verify(request.authorization.as_deref(), now)?)
    }

    /// The caller of an admin route (E0.9-T01-S03, D147, 1): **the one check every admin route
    /// MUST make, before it reads anything**. A caller whose verified token's `admin` claim is
    /// the JSON value `true` is given back; **every other caller gets the one 404** (D113), the
    /// same in headers and body as every other 404: one who is signed in and not an admin, and one
    /// whose token is missing or refused alike, so that no one else can tell an admin route
    /// exists. It reads no store: **the token alone decides** (the v0.9 epic's design calls).
    /// Every admin route calls it first (E0.9-T02-S01).
    fn admin(&self, request: &ApiRequest, now: u64) -> Result<Caller, Failure> {
        match self.caller(request, now) {
            Ok(caller) if caller.is_admin() => Ok(caller),
            _ => Err(Failure::NotFound),
        }
    }

    /// `POST /login`: the caller's user, found through its identity or made, with its address
    /// brought up to the token's, in lower case (D200), **marked an admin or not from the token's
    /// `admin` claim** (E0.9-T01-S03, D147, 3), and **named by its users' item** (E0.12-T02-S05,
    /// D252), on the first login and every later one alike.
    fn login<A: AccountStore>(
        &self,
        store: &mut A,
        request: &ApiRequest,
        now: u64,
    ) -> Result<User, Failure> {
        let caller = self.caller(request, now)?;
        // The address in lower case (E0.10-T01-S04, D200), from here on: the comparison with the
        // stored address and every write below use it, so that a stored address with a capital is
        // rewritten by `refresh` at this login. A lower-cased text that is not an address is the
        // claim's absence, as an invalid claim is.
        let email = caller
            .email()
            .and_then(|email| EmailAddress::new(email.expose().to_lowercase()).ok())
            .ok_or(Failure::Unauthorized("email"))?;
        let email = &email;
        let identity = caller.identity();
        let user = match store
            .user_for_identity(identity)
            .map_err(|_| Failure::Store)?
        {
            Some(user) if user.email() == email => user,
            Some(user) => refresh(store, user.id(), email)?,
            None => match store
                .make_user(identity, email)
                .map_err(|_| Failure::Store)?
            {
                MadeUser::Made(user) => user,
                // Another login made it first: its user, with this token's address.
                MadeUser::Existing(id) => refresh(store, &id, email)?,
            },
        };
        // The flag, then the admins' item, which `set_admin` writes on every login, so that a
        // login cut off between them is put right by the next.
        let user = store
            .set_admin(user.id(), caller.is_admin())
            .map_err(|_| Failure::Store)?
            .ok_or(Failure::Store)?;
        // Last, the users' item (E0.12-T02-S05, D252), on every login, so that a login cut off
        // before it is put right by the next.
        store.list_user(user.id()).map_err(|_| Failure::Store)?;
        Ok(user)
    }
}

/// The answer to a method `route` does not serve: a 405 with `Allow`, **and on an admin path the
/// one 404, with no `Allow`** (D152).
fn unserved(route: &Route<'_>) -> Handled {
    let pattern = route.pattern();
    let Some(allow) = route.allow() else {
        return Handled::of(not_found(), pattern, None);
    };
    let mut response = ApiResponse::error(
        405,
        "method_not_allowed",
        "This path does not answer that method.",
    );
    response
        .headers
        .push(("Allow".to_owned(), allow.to_owned()));
    Handled::of(response, pattern, None)
}

/// The response and the log's refusal for a route's success.
fn answered(answer: Answer, route: &'static str) -> Handled {
    match answer {
        Answer::User(user) => Handled::of(user_response(&user), route, None),
        Answer::Watches { watches, checks } => {
            let list: Option<Vec<Value>> = watches.iter().map(watch_json).collect();
            let response = list.map_or_else(internal_error, |list| {
                let mut fields = Map::new();
                fields.insert("watches".to_owned(), Value::Array(list));
                checks.put_into(&mut fields);
                ApiResponse::json(200, &Value::Object(fields))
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
                paused: queued.paused,
                acting: None,
            }
        }
        Answer::Removed => Handled::of(ApiResponse::no_content(), route, None),
        Answer::Sailing { body, max_age } => Handled::of(
            ApiResponse::json_cached(200, &body, &format!("private, max-age={max_age}")),
            route,
            None,
        ),
        Answer::Sailings(body) | Answer::Admin(body) => {
            Handled::of(ApiResponse::json(200, &body), route, None)
        }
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
        Failure::InvalidWatch { code, message } | Failure::InvalidSettings { code, message } => {
            (ApiResponse::error(400, code, &message), None)
        }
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

/// `GET /users/{id}`: the user the caller's identity points at, or the acted user while acting
/// (D252), when `id` is its id. **No other user is read** (D108): a malformed id, another id and a
/// caller with no user are each 404.
fn own_user<A: AccountStore>(store: &A, who: &Who<'_>, id: &str) -> Result<User, Failure> {
    let wanted = UserId::parse(id).map_err(|_| Failure::NotFound)?;
    let user = who.user(store)?.ok_or(Failure::NotFound)?;
    if *user.id() == wanted {
        Ok(user)
    } else {
        Err(Failure::NotFound)
    }
}

/// `PATCH /users/{id}`: sets or clears the caller's own time zone, or the acted user's while
/// acting (D252), and 404 for any other id.
fn set_time_zone<A: AccountStore>(
    store: &mut A,
    who: &Who<'_>,
    id: &str,
    body: Option<&[u8]>,
) -> Result<User, Failure> {
    let user = own_user(store, who, id)?;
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

/// The caller's own user, as JSON: `{"id", "email", "timeZone", "admin"}`, **`admin` always
/// present, a boolean** (E0.9-T01-S03), from the user item, which `POST /login` has just brought
/// up to the token's claim, so that the web app shows the link to `/admin` only to an admin, with
/// no second call. `GET` and `PATCH /users/{id}` answer the item's flag as stored, which is the
/// claim of the caller's last login.
fn user_response(user: &User) -> ApiResponse {
    match user_json(user) {
        Some(json) => ApiResponse::json(200, &json),
        None => internal_error(),
    }
}

/// The user's JSON, with `admin` always present: the user item leaves it out unless it is `true`.
fn user_json(user: &User) -> Option<Value> {
    let Ok(Value::Object(mut fields)) = serde_json::to_value(user) else {
        return None;
    };
    fields.insert("admin".to_owned(), Value::Bool(user.is_admin()));
    Some(Value::Object(fields))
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
    use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::rsa::{KeyPair, KeySize};
    use aws_lc_rs::signature::{self, KeyPair as _};
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};

    use super::*;
    use crate::event::CACHE_CONTROL;

    /// The fixed time the admin check's tokens are verified at.
    const NOW: u64 = 1_800_000_000;

    /// A key made at test time, never Clerk's, and an API that trusts it.
    fn key_and_api() -> (KeyPair, Api) {
        let pair = KeyPair::generate(KeySize::Rsa2048).expect("A key is made");
        let der: PublicKeyX509Der<'static> =
            pair.public_key().as_der().expect("The public key as DER");
        let body = STANDARD.encode(der.as_ref());
        let mut pem = String::from("-----BEGIN PUBLIC KEY-----\n");
        for line in body.as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).expect("Base64 is ASCII"));
            pem.push('\n');
        }
        pem.push_str("-----END PUBLIC KEY-----\n");
        let api = Api::new(&TokenSettings {
            issuer: "https://clerk.example.com".to_owned(),
            public_key_pem: pem,
            authorized_parties: vec!["https://app.example.com".to_owned()],
        })
        .expect("The settings are good");
        (pair, api)
    }

    /// A request to an admin route's path with a good token signed by `pair`, whose `admin` claim
    /// is `admin`, or absent for `None`.
    fn admin_request(pair: &KeyPair, admin: Option<Value>) -> ApiRequest {
        let mut claims = json!({
            "iss": "https://clerk.example.com",
            "azp": "https://app.example.com",
            "sts": "active",
            "sub": "user_2exampleAdmin",
            "email": "one@example.com",
            "exp": NOW + 60,
            "nbf": NOW - 5,
            "iat": NOW - 5,
        });
        if let Some(admin) = admin {
            claims["admin"] = admin;
        }
        let encode =
            |value: &Value| URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).expect("JSON"));
        let input = format!(
            "{}.{}",
            encode(&json!({"alg": "RS256", "typ": "JWT"})),
            encode(&claims)
        );
        let mut signed = vec![0; pair.public_modulus_len()];
        pair.sign(
            &signature::RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            input.as_bytes(),
            &mut signed,
        )
        .expect("Signed");
        admin_request_with(Some(format!(
            "Bearer {input}.{}",
            URL_SAFE_NO_PAD.encode(signed)
        )))
    }

    /// A request to an admin route's path with `authorization` as its header.
    fn admin_request_with(authorization: Option<String>) -> ApiRequest {
        ApiRequest {
            method: "GET".to_owned(),
            path: "/admin/settings".to_owned(),
            query: String::new(),
            authorization,
            act_as: None,
            body: None,
        }
    }

    #[test]
    fn only_a_token_whose_admin_claim_is_true_passes_the_admin_check() {
        let (pair, api) = key_and_api();
        let caller = api
            .admin(&admin_request(&pair, Some(json!(true))), NOW)
            .unwrap_or_else(|_| panic!("An admin passes"));
        assert!(caller.is_admin());
        // Every other value, and none, is a caller who is not an admin: the one 404, never a 401.
        for admin in [
            None,
            Some(json!(null)),
            Some(json!(false)),
            Some(json!("true")),
            Some(json!(1)),
            Some(json!([true])),
            Some(json!({"admin": true})),
        ] {
            let request = admin_request(&pair, admin.clone());
            // The token is good: the same caller is verified, and not an admin.
            let verified = api
                .caller(&request, NOW)
                .unwrap_or_else(|_| panic!("A good token, admin {admin:?}"));
            assert!(!verified.is_admin(), "{admin:?}");
            assert!(
                matches!(api.admin(&request, NOW), Err(Failure::NotFound)),
                "{admin:?}"
            );
        }
    }

    #[test]
    fn a_signed_out_caller_or_a_refused_token_gets_the_one_404_from_the_admin_check() {
        let (pair, api) = key_and_api();
        let (_, other) = key_and_api();
        for request in [
            admin_request_with(None),
            admin_request_with(Some("Bearer not.a.token".to_owned())),
            admin_request_with(Some("Basic abc".to_owned())),
        ] {
            assert!(matches!(api.admin(&request, NOW), Err(Failure::NotFound)));
        }
        // An admin's token signed by a key the API does not trust, and one that has expired.
        let admin = admin_request(&pair, Some(json!(true)));
        assert!(matches!(other.admin(&admin, NOW), Err(Failure::NotFound)));
        assert!(matches!(
            api.admin(&admin, NOW + 3_600),
            Err(Failure::NotFound)
        ));
    }

    #[test]
    fn the_admin_checks_404_is_the_one_404_in_headers_and_body() {
        let (pair, api) = key_and_api();
        let Err(failure) = api.admin(&admin_request(&pair, Some(json!(false))), NOW) else {
            panic!("Not an admin");
        };
        let (response, refusal) = failed(failure);
        assert_eq!(refusal, None);
        // A path no route has is the one 404 every other case answers (D113).
        let mut accounts = account::MemoryAccountStore::new();
        let mut watches = watch::MemoryWatchStore::new();
        let history = history::MemoryStore::new();
        let mut queue = NoQueue;
        let mut settings = store::MemorySettingsStore::new();
        let elsewhere = api.handle(
            &mut accounts,
            &mut watches,
            &history,
            &mut queue,
            &mut settings,
            &admin_request_with(None),
            NOW,
        );
        assert_eq!(elsewhere.status, 404);
        assert_eq!(response, elsewhere);
        assert_eq!(response, not_found());
    }

    /// A queue no test here sends to.
    struct NoQueue;

    impl Queue for NoQueue {
        fn send_batch(
            &mut self,
            _batch: &[dispatcher_lambda::Message],
        ) -> Result<Vec<dispatcher_lambda::Delivery>, String> {
            unreachable!("Nothing is queued")
        }
    }

    #[test]
    fn a_path_is_routed_exactly() {
        assert!(matches!(route("/login"), Some(Route::Login)));
        assert!(matches!(route("/users/abc"), Some(Route::User("abc"))));
        assert!(matches!(route("/watches"), Some(Route::Watches)));
        assert!(matches!(route("/watches/abc"), Some(Route::Watch("abc"))));
        assert!(matches!(route("/sailings"), Some(Route::Sailings)));
        assert!(matches!(
            route("/admin/searches"),
            Some(Route::AdminSearches)
        ));
        assert!(matches!(route("/admin/lines"), Some(Route::AdminLines)));
        assert!(matches!(
            route("/admin/settings"),
            Some(Route::AdminSettings)
        ));
        assert!(matches!(route("/admin/users"), Some(Route::AdminUsers)));
        assert!(matches!(
            route("/sailings/3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13"),
            Some(Route::Sailing("3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13"))
        ));
        // A malformed id is routed, so that its 404 comes from the route, after authentication.
        assert!(matches!(
            route("/sailings/abc"),
            Some(Route::Sailing("abc"))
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
            // The demo page's path: `/` is no route since E0.8-T04-S01 (D120 9, D139), so it is
            // the one 404.
            "/",
            "/login?x=1",
            "/sailings/",
            "/sailings/a/",
            "/sailings/a/b",
            // The path before E0.8-T06-S01 (D140, 3), and its forms with a segment empty.
            "/sailings/celebrity/Celebrity Eclipse/2028-01-17",
            "/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
            "/sailings/celebrity//2028-01-17",
            "/sailings/celebrity/Eclipse/2028-01-17/",
            "/Sailings",
            "/sailings?watch=x",
            // The admin paths are exact (E0.9-T02-S01).
            "/admin",
            "/admin/",
            "/admin/searches/",
            "/admin/searches/x",
            "/admin/Lines",
            "/ADMIN/settings",
            "/admin/settings/",
            "/admin/users/",
            "/admin/Users",
            "/admin//settings",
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
            "/login",
            "/users/abc",
            "/watches",
            "/watches/abc",
            "/sailings",
            "/sailings/3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13",
        ] {
            let route = route(path).expect("A known path");
            let allow = route.allow().expect("An `Allow` list");
            assert!(!allow.contains("OPTIONS"), "{path}");
        }
    }

    #[test]
    fn an_admin_path_has_no_allow_list() {
        for path in [
            "/admin/searches",
            "/admin/lines",
            "/admin/settings",
            "/admin/users",
        ] {
            let route = route(path).expect("A known path");
            assert_eq!(route.allow(), None, "{path}");
            assert!(route.is_admin(), "{path}");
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
