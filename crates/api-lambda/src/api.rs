//! The routes: `GET /`, `POST /login`, and `GET` and `PATCH /users/{id}`.

use account::{AccountStore, MadeUser, TimeZone, User, UserId};
use serde_json::{Map, Value};
use watch::EmailAddress;

use crate::config::{ConfigError, TokenSettings, check_publishable_key};
use crate::event::{ApiRequest, ApiResponse, CACHE_CONTROL};
use crate::page::page;
use crate::token::{Caller, Refusal, Verifier};

/// The route pattern of a path no route has, for the log line.
const NO_ROUTE: &str = "other";

/// The API: its verifier and its demo page.
#[derive(Clone, Debug)]
pub struct Api {
    verifier: Verifier,
    html: String,
    policy: String,
}

/// What [`Api::respond`] did, for the log line: the response, the route's pattern and the
/// refusal's name, which hold no address, token or `sub`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handled {
    /// The response.
    pub response: ApiResponse,
    /// The route's pattern, such as `/users/{id}`, never the raw path; `other` for no route.
    pub route: &'static str,
    /// On a 401, why: a [`Refusal`]'s name, or `email` for a login whose token has no valid
    /// `email` claim.
    pub refusal: Option<&'static str>,
}

/// A route, from the path alone.
enum Route<'a> {
    /// `/`, the demo page.
    Page,
    /// `/login`.
    Login,
    /// `/users/{id}`, with the segment as sent.
    User(&'a str),
}

impl Route<'_> {
    /// The pattern, for the log line.
    const fn pattern(&self) -> &'static str {
        match self {
            Self::Page => "/",
            Self::Login => "/login",
            Self::User(_) => "/users/{id}",
        }
    }

    /// The methods the route answers, as an `Allow` header lists them.
    const fn allow(&self) -> &'static str {
        match self {
            Self::Page => "GET",
            Self::Login => "POST",
            Self::User(_) => "GET, PATCH",
        }
    }
}

/// The route of `path`: exact, with no trailing slash, and `/users/` followed by one segment.
fn route(path: &str) -> Option<Route<'_>> {
    match path {
        "/" => Some(Route::Page),
        "/login" => Some(Route::Login),
        _ => path
            .strip_prefix("/users/")
            .filter(|id| !id.is_empty() && !id.contains('/'))
            .map(Route::User),
    }
}

/// How a route ended other than with the caller's user.
enum Failure {
    /// The token was refused, or lacks what the route needs: 401, with the log's name.
    Unauthorized(&'static str),
    /// No such user, or not the caller's: 404.
    NotFound,
    /// The body is not the route's shape: 400.
    InvalidBody,
    /// The time zone is not in the database: 400.
    InvalidTimeZone,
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

    /// Answers one request at `now`, in Unix seconds. **It never panics on any input; a store
    /// error is a 500 with no detail.**
    pub fn handle<A: AccountStore>(
        &self,
        store: &mut A,
        request: &ApiRequest,
        now: u64,
    ) -> ApiResponse {
        self.respond(store, request, now).response
    }

    /// Answers one request as [`Api::handle`] does, with what the log line needs.
    pub fn respond<A: AccountStore>(
        &self,
        store: &mut A,
        request: &ApiRequest,
        now: u64,
    ) -> Handled {
        let Some(route) = route(&request.path) else {
            return Handled {
                response: not_found(),
                route: NO_ROUTE,
                refusal: None,
            };
        };
        let pattern = route.pattern();
        let method = request.method.as_str();
        let outcome = match (&route, method) {
            (Route::Page, "GET") => {
                return Handled {
                    response: self.page_response(),
                    route: pattern,
                    refusal: None,
                };
            }
            (Route::Login, "POST") => self.login(store, request, now),
            (Route::User(id), "GET") => self.read_user(store, request, id, now),
            (Route::User(id), "PATCH") => self.set_time_zone(store, request, id, now),
            _ => {
                let mut response = ApiResponse::error(
                    405,
                    "method_not_allowed",
                    "This path does not answer that method.",
                );
                response
                    .headers
                    .push(("Allow".to_owned(), route.allow().to_owned()));
                return Handled {
                    response,
                    route: pattern,
                    refusal: None,
                };
            }
        };
        let (response, refusal) = match outcome {
            Ok(user) => (user_response(&user), None),
            Err(Failure::Unauthorized(name)) => (unauthorized(), Some(name)),
            Err(Failure::NotFound) => (not_found(), None),
            Err(Failure::InvalidBody) => (
                ApiResponse::error(
                    400,
                    "invalid_body",
                    "The body MUST be exactly {\"timeZone\": \"<IANA name>\"} or \
                     {\"timeZone\": null}.",
                ),
                None,
            ),
            Err(Failure::InvalidTimeZone) => (
                ApiResponse::error(
                    400,
                    "invalid_time_zone",
                    "The time zone is not a name in the IANA time zone database.",
                ),
                None,
            ),
            Err(Failure::Store) => (
                ApiResponse::error(500, "internal_error", "The request could not be completed."),
                None,
            ),
        };
        Handled {
            response,
            route: pattern,
            refusal,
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

    /// `GET /users/{id}`: the caller's own user, and 404 for any other id.
    fn read_user<A: AccountStore>(
        &self,
        store: &A,
        request: &ApiRequest,
        id: &str,
        now: u64,
    ) -> Result<User, Failure> {
        let caller = self.caller(request, now)?;
        own_user(store, &caller, id)
    }

    /// `PATCH /users/{id}`: sets or clears the caller's own time zone, and 404 for any other id.
    fn set_time_zone<A: AccountStore>(
        &self,
        store: &mut A,
        request: &ApiRequest,
        id: &str,
        now: u64,
    ) -> Result<User, Failure> {
        let caller = self.caller(request, now)?;
        let user = own_user(store, &caller, id)?;
        let zone = time_zone_of(request.body.as_deref())?;
        store
            .set_time_zone(user.id(), zone.as_ref())
            .map_err(|_| Failure::Store)?
            .ok_or(Failure::Store)
    }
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

/// The user the caller's identity points at, when `id` is its id. **No other user is read**
/// (D108): a malformed id, another id and a caller with no user are each 404.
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
        Err(_) => ApiResponse::error(500, "internal_error", "The request could not be completed."),
    }
}

/// The one 401, whatever the refusal, so that a caller learns nothing from it.
fn unauthorized() -> ApiResponse {
    ApiResponse::error(
        401,
        "unauthorized",
        "The request needs a valid session token in its Authorization header.",
    )
}

/// The one 404, for a path no route has and a user that is not the caller's alike.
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
        for path in [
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
        ] {
            assert!(route(path).is_none(), "{path}");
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
