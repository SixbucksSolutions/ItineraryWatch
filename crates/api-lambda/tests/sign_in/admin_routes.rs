//! The admin routes' routing (E0.9-T02-S01; D111, D113, D127, D147, 1, D150, D152): the one 404
//! for everyone who is not an admin, a method an admin path does not serve, and `OPTIONS`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every admin route answers the one 404 to a caller who is not an admin** (D113, D147, 1):
//!   signed out, refused, or signed in without `admin` being the JSON value `true`. Its status,
//!   headers and body are an unknown path's, for the same method and caller.
//! - **A method an admin path does not serve is the one 404 for every caller**, with no `405` and no
//!   `Allow` (D152). Other paths keep D111's `405`.
//! - **`OPTIONS` is a `204` with no body and `Cache-Control` alone, on every path** (D127, D152), so
//!   a preflight tells no path from another.
//! - **The admin check is made before anything is read** (D150): a non-admin's request calls no
//!   store, whatever its body.

use api_lambda::Api;
use serde_json::json;

use crate::admin_routes_support::{Untouchable, admin, non_admins};
use crate::common::{Harness, NOW, Token, check_every_response, request, settings};

/// The admin paths, each with the methods it serves.
const ADMIN_ROUTES: [(&str, &[&str]); 4] = [
    ("/admin/searches", &["GET"]),
    ("/admin/lines", &["GET"]),
    ("/admin/settings", &["GET", "PATCH"]),
    // E0.12-T02-S05 (D252).
    ("/admin/users", &["GET"]),
];

/// The methods the matrix tries.
const METHODS: [&str; 5] = ["GET", "PATCH", "POST", "PUT", "DELETE"];

/// A path no route has.
const NOWHERE: &str = "/nowhere";

/// A body `PATCH /admin/settings` accepts.
const GOOD_BODY: &str = r#"{"reminderDays": 14, "pausedLines": ["norwegian"]}"#;

/// The body a call of `method` carries: a good settings body for `PATCH`, none otherwise.
fn body_for(method: &str) -> Option<&'static str> {
    (method == "PATCH").then_some(GOOD_BODY)
}

/// Asserts that an admin path answers the one 404 as an unknown path does, for `method` and the
/// caller `authorization`.
fn assert_the_one_404(
    harness: &mut Harness,
    path: &str,
    method: &str,
    authorization: Option<&str>,
    who: &str,
) {
    let unknown = harness.call_as(method, NOWHERE, authorization, body_for(method));
    unknown.assert_error(404, "not_found");

    let reply = harness.call_as(method, path, authorization, body_for(method));

    assert_eq!(
        reply.0, unknown.0,
        "{method} {path} for {who} is not an unknown path's 404"
    );
    assert_eq!(reply.header("allow"), None, "{method} {path} for {who}");
}

/// **D113, D147, 1: a caller who is not an admin gets the one 404 on every admin path and every
/// method**, signed out, refused or signed in, identical to an unknown path's answer.
#[test]
fn a_caller_who_is_not_an_admin_gets_the_one_404_on_every_route_and_method() {
    let mut harness = Harness::new();
    for (path, _) in ADMIN_ROUTES {
        for method in METHODS {
            for (who, authorization) in non_admins() {
                assert_the_one_404(&mut harness, path, method, authorization.as_deref(), who);
            }
        }
    }
}

/// **D113: the 404 is the same with data stored**: a non-admin learns nothing from the searches,
/// the settings or the history being there.
#[test]
fn a_non_admins_404_is_the_same_with_watches_checks_and_settings_stored() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness.make_watch(
        &Token::alice(),
        "Alice's watch",
        &[crate::admin_routes_support::search_json(
            "celebrity",
            crate::watches::CELEBRITY,
        )],
    );
    harness.set_settings(Some(3), &[sailing::CruiseLine::Norwegian]);
    for (path, _) in ADMIN_ROUTES {
        for (who, authorization) in non_admins() {
            assert_the_one_404(&mut harness, path, "GET", authorization.as_deref(), who);
        }
    }
}

/// **D113, D152: an admin gets the one 404 for a method the path does not serve**, with no `405`
/// and no `Allow`, as an unknown path does for the same method and token.
#[test]
fn an_admin_gets_the_one_404_for_a_method_the_path_does_not_serve() {
    let mut harness = Harness::new();
    let token = admin().bearer();
    for (path, served) in ADMIN_ROUTES {
        for method in METHODS.into_iter().chain(["HEAD"]) {
            if served.contains(&method) {
                continue;
            }
            assert_the_one_404(&mut harness, path, method, Some(&token), "an admin");
        }
    }
}

/// **The matrix above is no vacuous pass**: an admin gets a `200` from each route and method the
/// path serves, so that a route that is missing, and answers the 404 to all, is found.
#[test]
fn an_admin_gets_a_200_from_each_served_route() {
    let mut harness = Harness::new();
    let token = admin().bearer();
    for (path, served) in ADMIN_ROUTES {
        for method in served {
            let reply = harness.call_as(method, path, Some(&token), body_for(method));
            assert_eq!(reply.status(), 200, "{method} {path} gave {}", reply.body());
        }
    }
}

/// **D152: a path is matched exactly**: a trailing slash, another case and a longer path are
/// unknown paths, for an admin as for anyone.
#[test]
fn an_admin_path_with_a_trailing_slash_or_another_case_is_an_unknown_path() {
    let mut harness = Harness::new();
    let token = admin().bearer();
    for path in [
        "/admin",
        "/admin/",
        "/admin/searches/",
        "/admin/lines/",
        "/admin/settings/",
        "/Admin/searches",
        "/admin/Settings",
        "/admin/searches/extra",
        "/admin/settings/reminderDays",
    ] {
        assert_the_one_404(&mut harness, path, "GET", Some(&token), "an admin");
        assert_the_one_404(&mut harness, path, "PATCH", Some(&token), "an admin");
    }
}

/// The `204` a preflight gets: no body, `Cache-Control` alone, no `Allow`.
fn assert_preflight(reply: &crate::common::Reply, context: &str) {
    assert_eq!(reply.status(), 204, "{context}");
    assert_eq!(reply.body(), "", "{context}");
    assert_eq!(
        reply.0.headers,
        [("Cache-Control".to_owned(), "private, no-store".to_owned())],
        "{context}"
    );
}

/// **D152: `OPTIONS` is the same `204` on every admin path and on an unknown one**, for every
/// caller, an admin among them, with no body, `Cache-Control` alone and no `Allow`.
#[test]
fn options_is_the_same_204_on_every_admin_path_and_an_unknown_one() {
    let mut harness = Harness::new();
    let mut callers = non_admins();
    callers.push(("an admin", Some(admin().bearer())));
    for (who, authorization) in callers {
        let unknown = harness.call_as("OPTIONS", NOWHERE, authorization.as_deref(), None);
        assert_preflight(&unknown, &format!("OPTIONS {NOWHERE} for {who}"));
        for path in [
            "/admin/searches",
            "/admin/lines",
            "/admin/settings",
            "/admin",
            "/admin/settings/",
        ] {
            let reply = harness.call_as("OPTIONS", path, authorization.as_deref(), Some("{}"));

            assert_preflight(&reply, &format!("OPTIONS {path} for {who}"));
            assert_eq!(reply.0, unknown.0, "OPTIONS {path} for {who}");
        }
    }
}

/// **D152: an `OPTIONS` reads nothing and queues nothing**, on an admin path as anywhere, and a
/// preflight is not logged as a refusal.
#[test]
fn options_on_an_admin_path_is_not_a_refusal_and_queues_nothing() {
    let mut harness = Harness::new();
    for path in ["/admin/searches", "/admin/lines", "/admin/settings"] {
        let handled = harness.respond(&request("OPTIONS", path, None, None));

        assert_eq!(handled.response.status, 204, "{path}");
        assert_eq!(handled.refusal, None, "{path}");
        assert_eq!(handled.queued, 0, "{path}");
    }
}

/// **D111 is unchanged outside `/admin`**: a method another path does not serve is still the
/// `405` with its `Allow`.
#[test]
fn a_method_another_path_does_not_serve_is_still_405_with_allow() {
    let mut harness = Harness::new();

    let reply = harness.call("PUT", "/watches", Some(&Token::alice()), None);

    reply.assert_error(405, "method_not_allowed");
    assert_eq!(reply.header("allow"), Some("GET, POST"));
}

/// **D150: a non-admin's request calls no store, no history and no queue**, whatever its method
/// and body, on every admin path: the admin check comes first, and the token alone decides.
#[test]
fn a_non_admin_reads_and_writes_nothing() {
    let api = Api::new(&settings()).expect("The settings are good");
    let mut accounts = Untouchable::default();
    let mut watches = Untouchable::default();
    let history = Untouchable::default();
    let mut queue = Untouchable::default();
    let mut settings_store = Untouchable::default();
    for (path, _) in ADMIN_ROUTES {
        for method in METHODS {
            for body in [Some(GOOD_BODY), Some("zz-marker not json"), None] {
                for (who, authorization) in non_admins() {
                    let mut request = request(method, path, None, body);
                    request.authorization.clone_from(&authorization);

                    let response = api.handle(
                        &mut accounts,
                        &mut watches,
                        &history,
                        &mut queue,
                        &mut settings_store,
                        &request,
                        NOW,
                    );

                    check_every_response(&request, &response);
                    assert_eq!(
                        response.status, 404,
                        "{method} {path} for {who} with {body:?}"
                    );
                }
            }
        }
    }
    assert_eq!(accounts.calls.get(), 0, "The users' store was called");
    assert_eq!(watches.calls.get(), 0, "The watches' store was called");
    assert_eq!(history.calls.get(), 0, "The history was called");
    assert_eq!(queue.calls.get(), 0, "The queue was called");
    assert_eq!(settings_store.calls.get(), 0, "The settings were called");
}

/// **The counters above can find a call**: an admin's routes touch the stores they read, and a
/// failing store is a `500`, so that the zeros above are not a counter that counts nothing.
#[test]
fn the_untouchable_stores_count_an_admins_reads() {
    let api = Api::new(&settings()).expect("The settings are good");
    for (path, method, body) in [
        ("/admin/settings", "GET", None),
        ("/admin/settings", "PATCH", Some(GOOD_BODY)),
        ("/admin/searches", "GET", None),
        ("/admin/lines", "GET", None),
        ("/admin/users", "GET", None),
    ] {
        let mut accounts = Untouchable::default();
        let mut watches = Untouchable::default();
        let history = Untouchable::default();
        let mut queue = Untouchable::default();
        let mut settings_store = Untouchable::default();
        let request = request(method, path, Some(&admin()), body);

        let response = api.handle(
            &mut accounts,
            &mut watches,
            &history,
            &mut queue,
            &mut settings_store,
            &request,
            NOW,
        );

        assert_eq!(response.status, 500, "{method} {path}");
        assert!(
            accounts.calls.get()
                + watches.calls.get()
                + history.calls.get()
                + settings_store.calls.get()
                > 0,
            "{method} {path} touched nothing"
        );
        // Only `GET /admin/users` reads the users (E0.12-T02-S05, D252).
        if path != "/admin/users" {
            assert_eq!(accounts.calls.get(), 0, "{method} {path} read the users");
        }
        assert_eq!(queue.calls.get(), 0, "{method} {path} queued");
    }
}

/// **D150: a non-admin's `PATCH` changes no settings**, even with a body that would be accepted,
/// and a bad body is still the 404, not a 400.
#[test]
fn a_non_admins_patch_changes_nothing_and_a_bad_body_is_still_404() {
    let mut harness = Harness::new();
    for (who, authorization) in non_admins() {
        for body in [
            GOOD_BODY,
            "{}",
            "zz-marker not json",
            r#"{"reminderDays": 0, "pausedLines": []}"#,
        ] {
            let reply = harness.call_as(
                "PATCH",
                "/admin/settings",
                authorization.as_deref(),
                Some(body),
            );

            reply.assert_error(404, "not_found");
            assert_eq!(harness.settings.item(), None, "{who} stored settings");
        }
    }
    assert_eq!(
        harness.admin_get("/admin/settings").json(),
        json!({"reminderDays": 7, "pausedLines": []})
    );
}
