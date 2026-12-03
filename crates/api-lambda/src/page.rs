//! v0.7's demo page (D106): one HTML document with one inline script, which signs in with
//! `ClerkJS` and calls the API's routes, the users' and the watches'. **It MUST be removed when
//! v0.8's web app ships.**
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The script is [`SCRIPT`], and the Content-Security-Policy's hash is computed from that
//!   same constant**, so the two cannot drift. It MUST NOT show or log the token or Clerk's user
//!   id, and MUST write what the API answers with `textContent` only.
//! - **The issuer and the publishable key are the only configured values in the page**, each
//!   checked for a shape that holds no character HTML gives a meaning to (`config_from`), and
//!   escaped all the same.
//! - **A route T03 adds gets a `<section>` of its own in `<main>`** and a handler beside these.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};

/// The page's one inline script. It holds no configured value, so its hash is fixed.
const SCRIPT: &str = r#"
"use strict";
let myId = null;
const $ = (id) => document.getElementById(id);

// Calls the API with a token fetched just before, and shows the status and the JSON answer.
async function call(method, path, out, body) {
  out.textContent = "Calling...";
  const headers = { Authorization: `Bearer ${await Clerk.session.getToken()}` };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  const response = await fetch(path, {
    method, headers, body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  let answer = null;
  try { answer = JSON.parse(text); } catch { answer = null; }
  out.textContent = `HTTP ${response.status}\n` +
    (answer === null ? text : JSON.stringify(answer, null, 2));
  return response.ok ? answer : null;
}

// Runs a form's handler on submit, writing what it answers into the form's section.
function on(id, handler) {
  const form = $(id);
  const out = form.parentElement.querySelector("output");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    try { await handler(form, out); } catch (error) { out.textContent = `Failed: ${error.message}`; }
  });
}

// The id `POST /login` gave, or null, with a prompt to log in first.
function mine(out) {
  if (myId === null) out.textContent = "Log in first.";
  return myId;
}

on("login", async (form, out) => {
  const user = await call("POST", "/login", out);
  if (user !== null) myId = user.id;
});
on("read-mine", async (form, out) => {
  if (mine(out) !== null) await call("GET", `/users/${myId}`, out);
});
on("time-zone", async (form, out) => {
  const zone = form.elements.zone.value.trim();
  if (mine(out) === null) return;
  await call("PATCH", `/users/${myId}`, out, { timeZone: zone === "" ? null : zone });
});
on("read-any", async (form, out) => {
  await call("GET", `/users/${encodeURIComponent(form.elements.user.value.trim())}`, out);
});

// A watch's path, from the form's id field.
function watchPath(form) {
  return `/watches/${encodeURIComponent(form.elements.watchId.value.trim())}`;
}

// A watch's body from a form: the title, and a search for each line whose URL is filled in.
// With `whole`, both are sent; otherwise each only when filled in, and the searches replace the
// watch's whole list.
function watchBody(form, whole) {
  const body = {};
  const title = form.elements.watchTitle.value;
  if (whole || title !== "") body.title = title;
  const searches = [];
  for (const line of ["celebrity", "norwegian"]) {
    const url = form.elements[`${line}Url`].value.trim();
    if (url !== "") searches.push({ cruiseLine: line, url });
  }
  if (whole || searches.length > 0) body.searches = searches;
  return body;
}

on("list-watches", async (form, out) => {
  await call("GET", "/watches", out);
});
on("make-watch", async (form, out) => {
  await call("POST", "/watches", out, watchBody(form, true));
});
on("read-watch", async (form, out) => {
  await call("GET", watchPath(form), out);
});
on("change-watch", async (form, out) => {
  await call("PATCH", watchPath(form), out, watchBody(form, false));
});
on("remove-watch", async (form, out) => {
  await call("DELETE", watchPath(form), out);
});

window.addEventListener("load", async () => {
  await Clerk.load({ ui: { ClerkUI: window.__internal_ClerkUICtor } });
  if (Clerk.isSignedIn) {
    $("api").hidden = false;
    $("sign-out").hidden = false;
    $("sign-out").addEventListener("click", async () => { await Clerk.signOut(); location.reload(); });
  } else {
    Clerk.mountSignIn($("sign-in"));
  }
});
"#;

/// The page, around the script: `{issuer}` and `{key}` are the configured values, escaped.
const PAGE: [&str; 4] = [
    r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ItineraryWatch API demo</title>
<style>
body { font-family: system-ui, sans-serif; max-width: 48rem; margin: 1rem auto; padding: 0 1rem; }
section { border-top: 1px solid #ccc; padding: 0.5rem 0; }
output { display: block; white-space: pre-wrap; font-family: monospace; }
</style>
</head>
<body>
<h1>ItineraryWatch API demo</h1>
<p>v0.7's demo page. It shows only what the API answers.</p>
<div id="sign-in"></div>
<button id="sign-out" type="button" hidden>Sign out</button>
<main id="api" hidden>
<section><h2>Log in</h2>
<form id="login"><button>Log in</button></form><output></output></section>
<section><h2>Read my user</h2>
<form id="read-mine"><button>Read my user</button></form><output></output></section>
<section><h2>Set my time zone</h2>
<form id="time-zone"><input name="zone" placeholder="Europe/Paris, or empty for none">
<button>Set my time zone</button></form><output></output></section>
<section><h2>Read a user by id</h2>
<form id="read-any"><input name="user" placeholder="A user's id" required>
<button>Read the user</button></form><output></output></section>
<section><h2>List my watches</h2>
<form id="list-watches"><button>List my watches</button></form><output></output></section>
<section><h2>Make a watch</h2>
<form id="make-watch"><input name="watchTitle" placeholder="Title" required>
<input name="celebrityUrl" placeholder="Celebrity search URL, or empty">
<input name="norwegianUrl" placeholder="Norwegian search URL, or empty">
<button>Make the watch</button></form><output></output></section>
<section><h2>Read a watch by id</h2>
<form id="read-watch"><input name="watchId" placeholder="A watch's id" required>
<button>Read the watch</button></form><output></output></section>
<section><h2>Change a watch</h2>
<p>An empty title keeps the watch's. Any URL given replaces the watch's whole list of searches.</p>
<form id="change-watch"><input name="watchId" placeholder="A watch's id" required>
<input name="watchTitle" placeholder="New title, or empty">
<input name="celebrityUrl" placeholder="Celebrity search URL, or empty">
<input name="norwegianUrl" placeholder="Norwegian search URL, or empty">
<button>Change the watch</button></form><output></output></section>
<section><h2>Remove a watch by id</h2>
<form id="remove-watch"><input name="watchId" placeholder="A watch's id" required>
<button>Remove the watch</button></form><output></output></section>
</main>
<script crossorigin="anonymous" src=""#,
    r#"/npm/@clerk/ui@1/dist/ui.browser.js"></script>
<script crossorigin="anonymous" src=""#,
    r#"/npm/@clerk/clerk-js@6/dist/clerk.browser.js" data-clerk-publishable-key=""#,
    r#""></script>
<script>"#,
];

/// The page's end, after the script.
const PAGE_END: &str = "</script>\n</body>\n</html>\n";

/// The demo page's HTML and its Content-Security-Policy, for `issuer` and `publishable_key`,
/// which the caller has checked (`config_from`).
pub(crate) fn page(issuer: &str, publishable_key: &str) -> (String, String) {
    let issuer_html = escape(issuer);
    let html = [
        PAGE[0],
        &issuer_html,
        PAGE[1],
        &issuer_html,
        PAGE[2],
        &escape(publishable_key),
        PAGE[3],
        SCRIPT,
        PAGE_END,
    ]
    .concat();
    let policy = format!(
        "default-src 'self'; script-src 'sha256-{hash}' {issuer} https://challenges.cloudflare.com \
         https://*.protect.clerk.com; connect-src 'self' {issuer} https://*.protect.clerk.com:*; \
         img-src https://img.clerk.com; style-src 'unsafe-inline'; frame-src \
         https://challenges.cloudflare.com https://*.protect.clerk.com; worker-src 'self' blob:; \
         base-uri 'none'; frame-ancestors 'none'",
        hash = script_hash(),
    );
    (html, policy)
}

/// The standard base64 of the inline script's SHA-256, as a CSP `'sha256-...'` source holds it.
fn script_hash() -> String {
    STANDARD.encode(Sha256::digest(SCRIPT.as_bytes()))
}

/// `text` with `&`, `<`, `>`, `"` and `'` escaped, for an attribute's value.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISSUER: &str = "https://clerk.example.com";
    const KEY: &str = "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k";

    /// The bytes between the inline `<script>` and its `</script>`, as a browser hashes them.
    fn inline_script(html: &str) -> &str {
        let start = html.find("<script>").expect("An inline script") + "<script>".len();
        let end = start + html[start..].find("</script>").expect("Its end");
        &html[start..end]
    }

    #[test]
    fn the_policy_holds_the_hash_of_the_script_the_page_embeds() {
        let (html, policy) = page(ISSUER, KEY);
        let script = inline_script(&html);
        assert_eq!(script, SCRIPT);
        let hash = STANDARD.encode(Sha256::digest(script.as_bytes()));
        assert!(
            policy.contains(&format!("script-src 'sha256-{hash}' {ISSUER} ")),
            "{policy}"
        );
        assert_eq!(html.matches("<script>").count(), 1);
        assert_eq!(html.matches("<script").count(), 3);
        assert_eq!(html.matches("</script>").count(), 3);
    }

    #[test]
    fn the_policy_is_clerks_list_and_the_apis_own_origin() {
        let (_, policy) = page(ISSUER, KEY);
        let directives: Vec<&str> = policy.split("; ").collect();
        assert_eq!(directives[0], "default-src 'self'");
        assert_eq!(
            directives[2],
            format!("connect-src 'self' {ISSUER} https://*.protect.clerk.com:*")
        );
        assert_eq!(
            &directives[3..],
            [
                "img-src https://img.clerk.com",
                "style-src 'unsafe-inline'",
                "frame-src https://challenges.cloudflare.com https://*.protect.clerk.com",
                "worker-src 'self' blob:",
                "base-uri 'none'",
                "frame-ancestors 'none'",
            ]
        );
        assert!(!policy.contains("  "), "{policy}");
    }

    #[test]
    fn the_page_loads_clerk_from_the_issuer_with_the_publishable_key() {
        let (html, _) = page(ISSUER, KEY);
        let ui = html
            .find(&format!(
                "src=\"{ISSUER}/npm/@clerk/ui@1/dist/ui.browser.js\""
            ))
            .expect("Clerk's UI bundle");
        let clerk = html
            .find(&format!(
                "src=\"{ISSUER}/npm/@clerk/clerk-js@6/dist/clerk.browser.js\" \
                 data-clerk-publishable-key=\"{KEY}\""
            ))
            .expect("ClerkJS");
        assert!(ui < clerk);
        assert!(clerk < html.find("<script>").expect("The inline script"));
    }

    #[test]
    fn the_script_never_touches_the_token_or_clerks_user_id_but_to_send_it() {
        assert_eq!(SCRIPT.matches("getToken()").count(), 1);
        assert!(SCRIPT.contains("Authorization: `Bearer ${await Clerk.session.getToken()}`"));
        for forbidden in [
            "innerHTML",
            "console.",
            "Clerk.user",
            "localStorage",
            "eval(",
        ] {
            assert!(!SCRIPT.contains(forbidden), "{forbidden}");
        }
        assert!(!SCRIPT.contains("</script"));
        assert!(!SCRIPT.contains("<script"));
    }

    #[test]
    fn each_route_has_a_form_and_a_handler() {
        let (html, _) = page(ISSUER, KEY);
        for form in [
            "login",
            "read-mine",
            "time-zone",
            "read-any",
            "list-watches",
            "make-watch",
            "read-watch",
            "change-watch",
            "remove-watch",
        ] {
            assert_eq!(
                html.matches(&format!("<form id=\"{form}\"")).count(),
                1,
                "{form}"
            );
            assert_eq!(
                SCRIPT.matches(&format!("on(\"{form}\"")).count(),
                1,
                "{form}"
            );
        }
        for call in [
            "call(\"GET\", \"/watches\"",
            "call(\"POST\", \"/watches\"",
            "call(\"GET\", watchPath(form)",
            "call(\"PATCH\", watchPath(form)",
            "call(\"DELETE\", watchPath(form)",
        ] {
            assert!(SCRIPT.contains(call), "{call}");
        }
    }

    #[test]
    fn a_configured_value_is_escaped() {
        assert_eq!(escape(r#"a&b<c>"d'"#), "a&amp;b&lt;c&gt;&quot;d&#39;");
        let (html, _) = page(ISSUER, "pk_test_\"><script>");
        assert!(html.contains("pk_test_&quot;&gt;&lt;script&gt;"));
        assert_eq!(html.matches("<script>").count(), 1);
    }
}
