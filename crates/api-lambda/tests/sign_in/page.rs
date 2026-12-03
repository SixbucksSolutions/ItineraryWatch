//! The demo page at `GET /` (D106): served with no token, HTML with a Content-Security-Policy,
//! the publishable key in it, `ClerkJS` loaded from the issuer by two script tags, and the CSP's
//! `sha256-` hash equal to the SHA-256 of the one inline script, recomputed here.

use crate::common::{Harness, ISSUER, PUBLISHABLE_KEY, csp_hash_source, inline_script, settings};

/// The CSP's directive named `name`, such as `script-src 'self' https://...`.
fn directive<'a>(policy: &'a str, name: &str) -> &'a str {
    policy
        .split(';')
        .map(str::trim)
        .find(|directive| {
            directive
                .split_whitespace()
                .next()
                .is_some_and(|first| first == name)
        })
        .unwrap_or_else(|| panic!("The policy has a {name} directive: {policy}"))
}

/// The `<script ...>` opening tags of the page, as text from `<script` to `>`.
fn script_tags(page: &str) -> Vec<&str> {
    let mut tags = Vec::new();
    let mut rest = page;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start..];
        let end = after.find('>').expect("A script tag closes");
        tags.push(&after[..=end]);
        rest = &after[end..];
    }
    tags
}

/// The `src` of a script tag, if it has one.
fn source_of(tag: &str) -> Option<&str> {
    let start = tag.find("src=\"")? + "src=\"".len();
    let length = tag[start..].find('"')?;
    Some(&tag[start..start + length])
}

#[test]
fn get_root_is_200_html_with_no_token() {
    let reply = Harness::new().get("/", None);
    assert_eq!(reply.status(), 200);
    assert_eq!(
        reply.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert!(reply.body().contains("<html"));
}

#[test]
fn get_root_sends_the_pages_csp_header_and_html() {
    let mut harness = Harness::new();
    let (page, policy) = {
        let (page, policy) = harness.api.page();
        (page.to_owned(), policy.to_owned())
    };
    let reply = harness.get("/", None);
    assert_eq!(reply.body(), page);
    assert_eq!(
        reply.header("content-security-policy"),
        Some(policy.as_str())
    );
}

#[test]
fn the_page_holds_the_publishable_key_as_configuration() {
    let reply = Harness::new().get("/", None);
    assert!(
        reply
            .body()
            .contains(&format!("data-clerk-publishable-key=\"{PUBLISHABLE_KEY}\""))
    );
}

#[test]
fn the_page_holds_the_key_it_was_configured_with_and_no_other() {
    let harness = Harness::new();
    let other = api_lambda::Api::new(&settings(), "pk_test_b3RoZXIuZXhhbXBsZS5jb20k")
        .expect("The settings are good");
    let (page, _) = other.page();
    assert!(page.contains("pk_test_b3RoZXIuZXhhbXBsZS5jb20k"));
    assert!(!page.contains(PUBLISHABLE_KEY));
    assert!(harness.api.page().0.contains(PUBLISHABLE_KEY));
}

#[test]
fn the_page_loads_clerkjs_from_the_issuer_with_two_script_tags() {
    let reply = Harness::new().get("/", None);
    let tags = script_tags(reply.body());
    let from_issuer: Vec<&str> = tags
        .iter()
        .filter_map(|tag| source_of(tag))
        .filter(|source| source.starts_with(&format!("{ISSUER}/")))
        .collect();
    assert_eq!(
        from_issuer.len(),
        2,
        "Two script tags load from the issuer: {tags:?}"
    );
}

#[test]
fn the_page_has_two_external_scripts_and_one_inline_script() {
    let reply = Harness::new().get("/", None);
    let tags = script_tags(reply.body());
    let external = tags.iter().filter(|tag| source_of(tag).is_some()).count();
    assert_eq!(external, 2, "{tags:?}");
    assert_eq!(tags.len(), 3, "{tags:?}");
    assert!(
        tags.contains(&"<script>"),
        "The inline script has no attributes: {tags:?}"
    );
}

#[test]
fn the_page_loads_nothing_from_a_host_but_the_issuer() {
    let reply = Harness::new().get("/", None);
    for tag in script_tags(reply.body()) {
        if let Some(source) = source_of(tag) {
            assert!(
                source.starts_with(&format!("{ISSUER}/")),
                "A script loads from {source}"
            );
        }
    }
}

#[test]
fn the_csp_script_src_holds_the_sha256_of_the_inline_script() {
    let reply = Harness::new().get("/", None);
    let policy = reply
        .header("content-security-policy")
        .expect("A policy is sent");
    let expected = csp_hash_source(inline_script(reply.body()));
    let script_src = directive(policy, "script-src");
    assert!(
        script_src
            .split_whitespace()
            .any(|source| source == expected),
        "{expected} is in {script_src}"
    );
}

#[test]
fn the_csp_hash_is_the_inline_scripts_and_would_not_match_another() {
    let reply = Harness::new().get("/", None);
    let script = inline_script(reply.body());
    assert!(!script.trim().is_empty(), "The inline script has bytes");
    let policy = reply
        .header("content-security-policy")
        .expect("A policy is sent");
    assert!(!directive(policy, "script-src").contains(&csp_hash_source(&format!("{script} "))));
}

#[test]
fn the_csp_lets_scripts_load_from_the_issuer_and_has_no_unsafe_inline_script() {
    let reply = Harness::new().get("/", None);
    let policy = reply
        .header("content-security-policy")
        .expect("A policy is sent");
    let script_src = directive(policy, "script-src");
    assert!(script_src.split_whitespace().any(|source| source == ISSUER));
    assert!(!script_src.contains("'unsafe-inline'"));
}

#[test]
fn the_page_holds_no_token_no_address_and_no_clerk_user_id() {
    let reply = Harness::new().get("/", None);
    let body = reply.body();
    assert!(!body.contains("@example.com"));
    assert!(!body.contains("user_test"));
}
