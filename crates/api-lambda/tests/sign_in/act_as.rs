//! An admin acting as another user (E0.12-T02-S05; D113, D125, D212, D252): `X-Act-As: <user id>`,
//! checked in one place on every request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Anything but an admin acting as a stored user who is not an admin is the one 404**, on every
//!   route, byte for byte an unknown path's: a caller who is no admin, a missing or refused token,
//!   a malformed or doubled value, a missing user, an admin, and the admin themselves alike. **A
//!   malformed value is refused before anything is read.**
//! - **While acting, the admin routes, `GET /admin/users` among them, and `POST /login` are the
//!   one 404**, with nothing written.
//! - **Every other route answers as the acted user**: their user, their time zone, their watches,
//!   their sailings, and `?user=` on a sailing names them.
//! - **The log line names the admin's user id and the acted user's, and nothing else of either.**

use account::{AccountStore, UserId};
use api_lambda::{Acted, ApiRequest, Handled, Level, LogLine};
use serde_json::{Value, json};
use store::SettingsStore;
use watch::WatchStore;

use crate::admin_routes_support::{Untouchable, admin, non_admins};
use crate::common::{
    ALICE_EMAIL, ALICE_SUBJECT, BOB_EMAIL, BOB_SUBJECT, Harness, Reply, Token, random_id, request,
};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, body, search};

/// A path no route has, whose 404 is the one every refusal here MUST match.
const NOWHERE: &str = "/nowhere";

/// An admin, Alice, and a user who is not one, Bob, each signed in, and a watch of each.
struct World {
    harness: Harness,
    admin: UserId,
    bob: UserId,
    admins_watch: String,
    bobs_watch: String,
}

impl World {
    fn new() -> Self {
        let mut harness = Harness::new();
        let admin_id = harness.login_as(&admin());
        let bob = harness.login_as(&Token::bob());
        let admins_watch = harness.make_watch(
            &admin(),
            "Alice's own",
            &[search("celebrity", CELEBRITY_OTHER)],
        );
        let bobs_watch =
            harness.make_watch(&Token::bob(), "Bob's", &[search("celebrity", CELEBRITY)]);
        Self {
            harness,
            admin: admin_id,
            bob,
            admins_watch,
            bobs_watch,
        }
    }

    /// `method path` with `authorization` as the whole header (or none), `X-Act-As: act_as` and
    /// `body`, checked as every answer is.
    fn act(
        &mut self,
        method: &str,
        path: &str,
        authorization: Option<&str>,
        act_as: &str,
        body: Option<&str>,
    ) -> Reply {
        self.harness
            .send(&acting(method, path, authorization, act_as, body))
    }

    /// `method path` as the admin, acting as Bob.
    fn as_bob(&mut self, method: &str, path: &str, body: Option<&str>) -> Reply {
        let bob = self.bob.to_string();
        self.act(method, path, Some(&admin().bearer()), &bob, body)
    }

    /// The one 404, for an unknown path with the same caller.
    fn unknown(&mut self, authorization: Option<&str>) -> Reply {
        let mut request = request("GET", NOWHERE, None, None);
        request.authorization = authorization.map(str::to_owned);
        self.harness.send(&request)
    }

    /// Every route a user or an admin calls, with a body where it takes one.
    fn every_route(&self) -> Vec<(&'static str, String, Option<String>)> {
        let watch_body = body("New", &[search("celebrity", CELEBRITY_OTHER)]);
        vec![
            ("POST", "/login".to_owned(), None),
            ("GET", format!("/users/{}", self.bob), None),
            (
                "PATCH",
                format!("/users/{}", self.bob),
                Some(r#"{"timeZone": "America/Denver"}"#.to_owned()),
            ),
            ("GET", "/watches".to_owned(), None),
            ("POST", "/watches".to_owned(), Some(watch_body)),
            ("GET", format!("/watches/{}", self.bobs_watch), None),
            (
                "PATCH",
                format!("/watches/{}", self.bobs_watch),
                Some(r#"{"title": "Changed"}"#.to_owned()),
            ),
            ("DELETE", format!("/watches/{}", self.bobs_watch), None),
            ("GET", format!("/sailings?watch={}", self.bobs_watch), None),
            (
                "GET",
                format!("/sailings/{}?user={}", random_id(), self.bob),
                None,
            ),
            ("GET", "/admin/searches".to_owned(), None),
            ("GET", "/admin/lines".to_owned(), None),
            ("GET", "/admin/settings".to_owned(), None),
            (
                "PATCH",
                "/admin/settings".to_owned(),
                Some(r#"{"reminderDays": 14, "pausedLines": ["norwegian"]}"#.to_owned()),
            ),
            ("GET", "/admin/users".to_owned(), None),
        ]
    }

    /// What a request could have changed: the users, the admins, the users' items, Bob's time
    /// zone, the watches and the queue.
    fn state(&self) -> String {
        let store = &self.harness.store;
        let mut watches: Vec<String> = self
            .harness
            .watches
            .watches()
            .expect("The store reads")
            .iter()
            .flatten()
            .map(|watch| format!("{} {} {:?}", watch.id(), watch.title(), watch.owner()))
            .collect();
        watches.sort();
        format!(
            "{:?} {:?} {:?} {:?} {:?} {} {}",
            store.user_ids(),
            store.admins(),
            store.users(),
            store.user(&self.bob),
            watches,
            self.harness.queue.sent.len(),
            self.harness
                .settings
                .settings()
                .map_or_else(|_| "unreadable".to_owned(), |s| format!("{s:?}")),
        )
    }
}

/// A request with `X-Act-As: act_as`.
fn acting(
    method: &str,
    path: &str,
    authorization: Option<&str>,
    act_as: &str,
    body: Option<&str>,
) -> ApiRequest {
    let mut request = request(method, path, None, body);
    request.authorization = authorization.map(str::to_owned);
    request.act_as = Some(act_as.to_owned());
    request
}

/// Asserts that `reply` is `unknown`, the one 404, in status, headers and body.
fn assert_the_one_404(reply: &Reply, unknown: &Reply, what: &str) {
    unknown.assert_error(404, "not_found");
    assert_eq!(reply.0, unknown.0, "{what}: {}", reply.body());
}

/// Values of `X-Act-As` that are not one user id as the API makes it, around `id`.
fn malformed(id: &UserId) -> Vec<(&'static str, String)> {
    let text = id.to_string();
    let mut version_1 = text.clone().into_bytes();
    version_1[14] = b'1';
    let mut variant = text.clone().into_bytes();
    variant[19] = b'c';
    vec![
        ("empty", String::new()),
        ("uppercase", text.to_uppercase()),
        ("no hyphens", text.replace('-', "")),
        ("braces", format!("{{{text}}}")),
        ("a URN", format!("urn:uuid:{text}")),
        ("version 1", String::from_utf8(version_1).expect("ASCII")),
        (
            "another variant",
            String::from_utf8(variant).expect("ASCII"),
        ),
        (
            "the nil UUID",
            "00000000-0000-0000-0000-000000000000".to_owned(),
        ),
        ("a space before", format!(" {text}")),
        ("a space after", format!("{text} ")),
        ("two joined", format!("{text},{text}")),
        ("an address", BOB_EMAIL.to_owned()),
        ("a Clerk subject", BOB_SUBJECT.to_owned()),
    ]
}

#[test]
fn a_caller_who_is_no_admin_sending_the_header_gets_the_one_404_on_every_route() {
    let mut world = World::new();
    let before = world.state();
    let bob = world.bob.to_string();
    for (who, authorization) in non_admins() {
        let unknown = world.unknown(authorization.as_deref());
        for (method, path, body) in world.every_route() {
            let reply = world.act(
                method,
                &path,
                authorization.as_deref(),
                &bob,
                body.as_deref(),
            );
            assert_the_one_404(&reply, &unknown, &format!("{method} {path} for {who}"));
        }
    }
    assert_eq!(world.state(), before, "Something was written");
}

#[test]
fn an_admin_acting_as_an_admin_or_as_themselves_gets_the_one_404() {
    let mut world = World::new();
    // Bob becomes an admin at his next login.
    world
        .harness
        .login_as(&Token::bob().with("admin", json!(true)));
    let before = world.state();
    let authorization = admin().bearer();
    let unknown = world.unknown(Some(&authorization));
    for (whom, id) in [("another admin", world.bob), ("themselves", world.admin)] {
        for (method, path, body) in world.every_route() {
            let reply = world.act(
                method,
                &path,
                Some(&authorization),
                &id.to_string(),
                body.as_deref(),
            );
            assert_the_one_404(&reply, &unknown, &format!("{method} {path} as {whom}"));
        }
    }
    assert_eq!(world.state(), before, "Something was written");
}

#[test]
fn an_admin_acting_as_a_missing_user_gets_the_one_404() {
    let mut world = World::new();
    let authorization = admin().bearer();
    let unknown = world.unknown(Some(&authorization));
    let free = random_id();
    for (method, path, body) in world.every_route() {
        let reply = world.act(method, &path, Some(&authorization), &free, body.as_deref());
        assert_the_one_404(&reply, &unknown, &format!("{method} {path} as a free id"));
    }
    // A user whose item is gone, though their users' item and identity remain.
    let bob = world.bob;
    world.harness.store.remove_user(&bob);
    let before = world.state();
    for (method, path, body) in world.every_route() {
        let reply = world.act(
            method,
            &path,
            Some(&authorization),
            &bob.to_string(),
            body.as_deref(),
        );
        assert_the_one_404(
            &reply,
            &unknown,
            &format!("{method} {path} as a removed user"),
        );
    }
    assert_eq!(world.state(), before, "Something was written");
}

#[test]
fn an_admin_with_no_user_of_their_own_gets_the_one_404() {
    let mut world = World::new();
    // An admin's token whose identity has never signed in.
    let stranger =
        Token::for_user("user_test90", Some("stranger@example.com")).with("admin", json!(true));
    let authorization = stranger.bearer();
    let unknown = world.unknown(Some(&authorization));
    let bob = world.bob.to_string();
    let reply = world.act("GET", "/watches", Some(&authorization), &bob, None);
    assert_the_one_404(&reply, &unknown, "An admin with no user");
}

#[test]
fn an_admin_acting_with_a_malformed_id_gets_the_one_404_on_every_route() {
    let mut world = World::new();
    let before = world.state();
    let authorization = admin().bearer();
    let unknown = world.unknown(Some(&authorization));
    let bob = world.bob;
    for (what, value) in malformed(&bob) {
        for (method, path, body) in world.every_route() {
            let reply = world.act(method, &path, Some(&authorization), &value, body.as_deref());
            assert_the_one_404(&reply, &unknown, &format!("{method} {path} with {what}"));
        }
    }
    assert_eq!(world.state(), before, "Something was written");
}

#[test]
fn a_malformed_id_and_a_caller_who_is_no_admin_are_refused_before_anything_is_read() {
    let mut harness = Harness::with_store(Untouchable::default());
    let bob = UserId::random();
    let mut values = malformed(&bob);
    values.push(("a good id, from no admin", bob.to_string()));
    for (what, value) in values {
        for authorization in [
            Some(admin().bearer()),
            Some(Token::bob().bearer()),
            None,
            Some("Bearer garbage".to_owned()),
        ] {
            if what.starts_with("a good id") && authorization == Some(admin().bearer()) {
                continue;
            }
            let reply = harness.send(&acting(
                "GET",
                "/watches",
                authorization.as_deref(),
                &value,
                None,
            ));
            reply.assert_error(404, "not_found");
        }
    }
    assert_eq!(harness.store.calls.get(), 0, "The users' store was read");
    // The counter counts: a good id from an admin is read, and the store's failure is a 500.
    let reply = harness.send(&acting(
        "GET",
        "/watches",
        Some(&admin().bearer()),
        &bob.to_string(),
        None,
    ));
    reply.assert_error(500, "internal_error");
    assert!(harness.store.calls.get() > 0);
}

/// The architect's first addition (D252): **a malformed header, a doubled header and a missing
/// token, each with `X-Act-As`, give the one 404 byte for byte**, status, headers and body, so that
/// the header tells no one anything. The doubled header comes through the event's parse, as API
/// Gateway's payload gives it.
#[test]
fn a_malformed_or_doubled_header_or_a_missing_token_is_byte_for_byte_an_unknown_paths_404() {
    let mut world = World::new();
    let bob = world.bob.to_string();
    let authorization = admin().bearer();
    let unknown = world.unknown(Some(&authorization));
    let unknown_signed_out = world.unknown(None);
    // The 404s of an unknown path are the same signed in and out.
    assert_eq!(unknown.0, unknown_signed_out.0);

    let event = |headers: Value| {
        json!({
            "version": "2.0",
            "rawPath": format!("/users/{bob}"),
            "rawQueryString": "",
            "headers": headers,
            "requestContext": {"http": {"method": "GET"}},
        })
    };
    // One header, in either case, is read: the route answers as Bob.
    for name in ["X-Act-As", "x-act-as", "X-ACT-AS"] {
        let request = ApiRequest::from_event(&event(json!({
            "authorization": authorization,
            name: bob,
        })))
        .expect("A request");
        assert_eq!(request.act_as.as_deref(), Some(bob.as_str()));
        let reply = world.harness.send(&request);
        assert_eq!(reply.status(), 200, "{name}: {}", reply.body());
        assert_eq!(reply.json()["email"], BOB_EMAIL);
    }
    // Twice, the same value both times: joined, malformed.
    let doubled = ApiRequest::from_event(&event(json!({
        "authorization": authorization,
        "X-Act-As": bob,
        "x-act-as": bob,
    })))
    .expect("A request");
    assert_eq!(doubled.act_as, Some(format!("{bob},{bob}")));
    assert_the_one_404(&world.harness.send(&doubled), &unknown, "A doubled header");
    // API Gateway's own join of a header sent twice.
    let joined = acting(
        "GET",
        &format!("/users/{bob}"),
        Some(&authorization),
        &format!("{bob},{bob}"),
        None,
    );
    assert_the_one_404(
        &world.harness.send(&joined),
        &unknown,
        "A header API Gateway joined",
    );
    // Malformed.
    for (what, value) in malformed(&world.bob) {
        let reply = world.act(
            "GET",
            &format!("/users/{bob}"),
            Some(&authorization),
            &value,
            None,
        );
        assert_the_one_404(&reply, &unknown, what);
    }
    // No token, and a refused one, with a good id: the one 404, never the 401.
    for (what, header) in [
        ("no token", None),
        ("a refused token", Some("Bearer garbage".to_owned())),
        (
            "an expired admin's token",
            Some(admin().with("exp", json!(1)).bearer()),
        ),
    ] {
        let reply = world.act(
            "GET",
            &format!("/users/{bob}"),
            header.as_deref(),
            &bob,
            None,
        );
        assert_the_one_404(&reply, &unknown, what);
    }
    // Without the header, the same missing token is still the 401: only the header changes it.
    world
        .harness
        .get(&format!("/users/{bob}"), None)
        .assert_error(401, "unauthorized");
}

#[test]
fn each_admin_route_while_acting_is_the_one_404_and_changes_nothing() {
    let mut world = World::new();
    world.harness.set_settings(Some(3), &[]);
    let before = world.state();
    let unknown = world.unknown(Some(&admin().bearer()));
    for (method, path, body) in [
        ("GET", "/admin/searches", None),
        ("GET", "/admin/lines", None),
        ("GET", "/admin/settings", None),
        (
            "PATCH",
            "/admin/settings",
            Some(r#"{"reminderDays": 14, "pausedLines": ["norwegian"]}"#),
        ),
        ("PATCH", "/admin/settings", Some("not json")),
        ("GET", "/admin/users", None),
        // A method an admin path does not serve stays the one 404 too.
        ("DELETE", "/admin/users", None),
    ] {
        let reply = world.as_bob(method, path, body);
        assert_the_one_404(&reply, &unknown, &format!("{method} {path} while acting"));
    }
    assert_eq!(world.state(), before, "Something was written");
    // Without the header, the same admin gets each.
    assert_eq!(world.harness.admin_get("/admin/settings").status(), 200);
}

/// The architect's second addition (D252): `GET /admin/users` while acting is the one 404, like
/// every admin route, and lists no one.
#[test]
fn get_admin_users_while_acting_is_the_one_404() {
    let mut world = World::new();
    let unknown = world.unknown(Some(&admin().bearer()));
    let reply = world.as_bob("GET", "/admin/users", None);
    assert_the_one_404(&reply, &unknown, "GET /admin/users while acting");
    assert!(!reply.body().contains('@'));
    // And the same admin, not acting, is answered the list, with Bob in it.
    let listed = world.harness.admin_get("/admin/users");
    assert_eq!(
        listed.json(),
        json!({ "users": [{ "id": world.bob.to_string(), "email": BOB_EMAIL }] })
    );
}

#[test]
fn post_login_while_acting_is_the_one_404_and_writes_nothing() {
    let mut world = World::new();
    let before = world.state();
    let unknown = world.unknown(Some(&admin().bearer()));
    // No write is let through: a login that wrote would be a 500.
    world.harness.store.cut_off_after(0);
    let reply = world.as_bob("POST", "/login", None);
    assert_the_one_404(&reply, &unknown, "POST /login while acting");
    world.harness.store.reconnect();
    assert_eq!(world.state(), before, "Something was written");
    // Its log line names the two ids.
    let handled = world.harness.respond(&acting(
        "POST",
        "/login",
        Some(&admin().bearer()),
        &world.bob.to_string(),
        None,
    ));
    assert_eq!(
        handled.acting,
        Some(Acted {
            admin: world.admin,
            user: world.bob
        })
    );
}

#[test]
fn while_acting_the_user_routes_answer_as_the_acted_user() {
    let mut world = World::new();
    let bob = world.bob;
    let admin_id = world.admin;

    // `GET /users/{id}`: Bob, and the admin's own id is the one 404.
    let user = world.as_bob("GET", &format!("/users/{bob}"), None);
    assert_eq!(user.status(), 200, "{}", user.body());
    assert_eq!(user.user_id(), bob);
    assert_eq!(user.json()["email"], BOB_EMAIL);
    assert_eq!(user.json()["admin"], false);
    let own = world.as_bob("GET", &format!("/users/{admin_id}"), None);
    assert_eq!(own.status(), 404);

    // `PATCH /users/{id}`: Bob's time zone, and not the admin's.
    let patched = world.as_bob(
        "PATCH",
        &format!("/users/{bob}"),
        Some(r#"{"timeZone": "America/Denver"}"#),
    );
    assert_eq!(patched.time_zone().as_deref(), Some("America/Denver"));
    let refused = world.as_bob(
        "PATCH",
        &format!("/users/{admin_id}"),
        Some(r#"{"timeZone": "Asia/Tokyo"}"#),
    );
    assert_eq!(refused.status(), 404);
    let store = &world.harness.store;
    let zone_of = |id: &UserId| {
        store
            .user(id)
            .expect("Reads")
            .expect("A user")
            .time_zone()
            .map(|zone| zone.as_str().to_owned())
    };
    assert_eq!(zone_of(&bob).as_deref(), Some("America/Denver"));
    assert_eq!(zone_of(&admin_id), None);
}

#[test]
fn while_acting_the_watch_routes_answer_as_the_acted_user() {
    let mut world = World::new();
    let bobs = world.bobs_watch.clone();
    let admins = world.admins_watch.clone();

    // `GET /watches`: Bob's, never the admin's.
    let listed = world.as_bob("GET", "/watches", None);
    let ids: Vec<String> = listed.json()["watches"]
        .as_array()
        .expect("A list")
        .iter()
        .map(|watch| watch["id"].as_str().expect("An id").to_owned())
        .collect();
    assert_eq!(ids, std::slice::from_ref(&bobs));

    // Each route on Bob's watch answers, and on the admin's own is the one 404.
    let title = Some(r#"{"title": "Changed"}"#);
    for (method, path, body, status) in [
        ("GET", format!("/watches/{bobs}"), None, 200),
        ("GET", format!("/watches/{admins}"), None, 404),
        ("GET", format!("/sailings?watch={bobs}"), None, 200),
        ("GET", format!("/sailings?watch={admins}"), None, 404),
        ("PATCH", format!("/watches/{admins}"), title, 404),
        ("DELETE", format!("/watches/{admins}"), None, 404),
        ("PATCH", format!("/watches/{bobs}"), title, 200),
        ("DELETE", format!("/watches/{bobs}"), None, 204),
    ] {
        let reply = world.as_bob(method, &path, body);
        assert_eq!(reply.status(), status, "{method} {path}: {}", reply.body());
    }
    // Bob's watch is gone for Bob; the admin's own is still theirs.
    let gone = world
        .harness
        .get(&format!("/watches/{bobs}"), Some(&Token::bob()));
    assert_eq!(gone.status(), 404);
    let kept = world
        .harness
        .get(&format!("/watches/{admins}"), Some(&admin()));
    assert_eq!(kept.status(), 200);
    assert_eq!(kept.json()["title"], "Alice's own");
}

#[test]
fn a_watch_made_while_acting_belongs_to_the_acted_user() {
    let mut world = World::new();
    let made = world.as_bob(
        "POST",
        "/watches",
        Some(&body(
            "Made for Bob",
            &[search("celebrity", CELEBRITY_OTHER)],
        )),
    );
    assert_eq!(made.status(), 201, "{}", made.body());
    let id = made.json()["id"].as_str().expect("An id").to_owned();
    let stored = world
        .harness
        .watches
        .watches()
        .expect("The store reads")
        .into_iter()
        .flatten()
        .find(|watch| watch.id().as_str() == id)
        .expect("The watch is stored");
    assert_eq!(stored.owner(), Some(world.bob.into()));
    // Bob sees it as his own; the admin, signed in as themselves, does not.
    assert_eq!(
        world
            .harness
            .get(&format!("/watches/{id}"), Some(&Token::bob()))
            .status(),
        200
    );
    assert_eq!(
        world
            .harness
            .get(&format!("/watches/{id}"), Some(&admin()))
            .status(),
        404
    );
}

/// The log lines of `handled`, for `method`.
fn lines(handled: &Handled, method: &str) -> Vec<LogLine> {
    handled.log_lines(method)
}

/// Asserts that `handled` logs exactly one line, at info, of `text`, and that no line holds an
/// address, a `sub`, a token or a URL.
fn assert_one_line(handled: &Handled, method: &str, text: &str) {
    let logged = lines(handled, method);
    assert_eq!(
        logged,
        [LogLine {
            level: Level::Info,
            text: text.to_owned(),
        }]
    );
    let token = admin().bearer();
    for line in logged {
        for secret in [
            ALICE_EMAIL,
            BOB_EMAIL,
            ALICE_SUBJECT,
            BOB_SUBJECT,
            "@",
            "Bearer",
            token.as_str(),
            "https://",
        ] {
            assert!(!line.text.contains(secret), "{secret} in {}", line.text);
        }
    }
}

impl World {
    /// `method path` with `body` as the admin acting as Bob, through `Api::respond`.
    fn respond_as_bob(&mut self, method: &str, path: &str, body: Option<&str>) -> Handled {
        let bob = self.bob.to_string();
        self.harness
            .respond(&acting(method, path, Some(&admin().bearer()), &bob, body))
    }
}

#[test]
fn the_log_line_names_the_admins_and_the_acted_users_ids_and_nothing_else_of_either() {
    let mut world = World::new();
    let (admin_id, bob) = (world.admin, world.bob);
    let acted = format!("admin {admin_id}, acting as {bob}");

    let listed = world.respond_as_bob("GET", "/watches", None);
    assert_eq!(
        listed.acting,
        Some(Acted {
            admin: admin_id,
            user: bob
        })
    );
    assert_one_line(
        &listed,
        "GET",
        &format!("Request GET /watches: status 200, {acted}"),
    );

    let watch = body(
        "Queued for Bob",
        &[search("norwegian", crate::watches::NORWEGIAN)],
    );
    let made = world.respond_as_bob("POST", "/watches", Some(&watch));
    assert_one_line(
        &made,
        "POST",
        &format!("Request POST /watches: status 201, queued 1, {acted}"),
    );

    let refused = world.respond_as_bob("GET", "/admin/users", None);
    assert_one_line(
        &refused,
        "GET",
        &format!("Request GET /admin/users: status 404, {acted}"),
    );

    // A route's own 404 while acting still names them.
    let free = world.respond_as_bob("GET", &format!("/watches/{}", random_id()), None);
    assert_one_line(
        &free,
        "GET",
        &format!("Request GET /watches/{{id}}: status 404, {acted}"),
    );
}

#[test]
fn a_header_that_fails_the_check_logs_no_user() {
    let mut world = World::new();
    let bob = world.bob.to_string();
    for (what, authorization, value) in [
        ("no admin", Some(Token::bob().bearer()), bob.clone()),
        ("no token", None, bob.clone()),
        ("a malformed id", Some(admin().bearer()), bob.to_uppercase()),
        ("a missing user", Some(admin().bearer()), random_id()),
    ] {
        let failed = world.harness.respond(&acting(
            "GET",
            "/watches",
            authorization.as_deref(),
            &value,
            None,
        ));
        assert_eq!(failed.acting, None, "{what}");
        assert_one_line(&failed, "GET", "Request GET /watches: status 404");
    }
}

#[test]
fn without_the_header_the_log_line_names_no_user() {
    let mut world = World::new();
    let handled = world
        .harness
        .respond(&request("GET", "/watches", Some(&admin()), None));
    assert_eq!(handled.acting, None);
    assert_eq!(
        lines(&handled, "GET"),
        [LogLine {
            level: Level::Info,
            text: "Request GET /watches: status 200".to_owned(),
        }]
    );
}

#[test]
fn a_requests_debug_hides_the_headers_value() {
    let id = UserId::random().to_string();
    let request = acting("GET", "/watches", Some(&admin().bearer()), &id, None);
    let text = format!("{request:?}");
    assert!(!text.contains(&id), "{text}");
    assert!(text.contains("act_as: Some(\"..\")"), "{text}");
}
