//! What the API's tests share: a test RSA key made at test time, a builder of tokens signed by
//! it (or by nothing, or by the wrong thing), a harness that sends requests through
//! `Api::handle` over the stores, the history and a fake queue, and the checks every response of
//! every test goes through.
//!
//! **No key here is Clerk's, and none is written to disk or committed**: each test binary makes its
//! two keys once, in memory, and throws them away.

use std::sync::OnceLock;

use account::{AccountStore, Identity, MemoryAccountStore, User, UserId};
use api_lambda::{Api, ApiRequest, ApiResponse, Caller, Handled, Refusal, TokenSettings, Verifier};
use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
use aws_lc_rs::hmac;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{self, KeyPair as _};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use dispatcher_lambda::{Delivery, Message, Queue};
use history::MemoryStore;
use serde_json::{Map, Value, json};
use store::MemorySettingsStore;
use watch::MemoryWatchStore;

/// The issuer every good token names.
pub(crate) const ISSUER: &str = "https://clerk.example.com";
/// The one authorized party: the origin of the web app that asks Clerk for a token.
pub(crate) const ORIGIN: &str = "https://api.example.com";
/// The fixed time every request is handled at, in Unix seconds: the tests have no clock.
pub(crate) const NOW: u64 = 1_800_000_000;

/// The first test user's Clerk id.
pub(crate) const ALICE_SUBJECT: &str = "user_test01";
/// The first test user's address.
pub(crate) const ALICE_EMAIL: &str = "alice@example.com";
/// The address the first test user changes to.
pub(crate) const ALICE_NEW_EMAIL: &str = "alice.moved@example.com";
/// The second test user's Clerk id.
pub(crate) const BOB_SUBJECT: &str = "user_test02";
/// The second test user's address.
pub(crate) const BOB_EMAIL: &str = "bob@example.com";

/// Every address any test uses, so that a response can be checked for holding one it must not.
const KNOWN_ADDRESSES: [&str; 3] = [ALICE_EMAIL, ALICE_NEW_EMAIL, BOB_EMAIL];

/// Text that every test subject's id holds, and that no response may.
const SUBJECT_MARK: &str = "user_test";

/// Text that the faulty store's error holds, and that no response may echo.
const FAULT_MARK: &str = "marker-7f3a";

/// An RSA key pair made at test time, and its public key in PEM, as the configuration holds it.
pub(crate) struct TestKey {
    pair: KeyPair,
    public_der: Vec<u8>,
    /// The public key as `-----BEGIN PUBLIC KEY-----` text (a `SubjectPublicKeyInfo`).
    pub(crate) public_pem: String,
}

impl TestKey {
    fn generate() -> Self {
        let pair = KeyPair::generate(KeySize::Rsa2048).expect("A 2048-bit RSA key is made");
        let der: PublicKeyX509Der<'static> = pair
            .public_key()
            .as_der()
            .expect("The public key is exported as DER");
        let public_der = der.as_ref().to_vec();
        let body = STANDARD.encode(&public_der);
        let mut public_pem = String::from("-----BEGIN PUBLIC KEY-----\n");
        for line in body.as_bytes().chunks(64) {
            public_pem.push_str(std::str::from_utf8(line).expect("Base64 is ASCII"));
            public_pem.push('\n');
        }
        public_pem.push_str("-----END PUBLIC KEY-----\n");
        Self {
            pair,
            public_der,
            public_pem,
        }
    }

    /// An RS256 signature of `message`.
    fn sign(&self, message: &[u8]) -> Vec<u8> {
        let mut signature = vec![0; self.pair.public_modulus_len()];
        self.pair
            .sign(
                &signature::RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message,
                &mut signature,
            )
            .expect("The message is signed");
        signature
    }
}

/// The key the configuration trusts, made once for the test binary.
pub(crate) fn key() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(TestKey::generate)
}

/// A second key, which the configuration does not trust, made once for the test binary.
pub(crate) fn other_key() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(TestKey::generate)
}

/// The configuration every test uses: the key above, the issuer and the one authorized party.
pub(crate) fn settings() -> TokenSettings {
    TokenSettings {
        issuer: ISSUER.to_owned(),
        public_key_pem: key().public_pem.clone(),
        authorized_parties: vec![ORIGIN.to_owned()],
    }
}

/// The time `offset` seconds from [`NOW`], which is negative for the past.
pub(crate) fn at(offset: i64) -> u64 {
    NOW.checked_add_signed(offset)
        .expect("The offset stays inside the Unix times")
}

/// How a token is signed.
enum Signer {
    /// RS256, with this key.
    Rsa(&'static TestKey),
    /// HMAC-SHA256, with these bytes as the secret.
    Hmac(Vec<u8>),
    /// Not signed at all: an empty signature part.
    Nothing,
}

/// A token under construction: a header, claims and a way to sign them, each open to being made
/// wrong in exactly one way.
pub(crate) struct Token {
    header: Map<String, Value>,
    claims: Map<String, Value>,
    signer: Signer,
}

impl Token {
    /// A token that every check accepts, for the user `subject` holding `email`, which is
    /// signed by [`key`] and valid at [`NOW`].
    pub(crate) fn for_user(subject: &str, email: Option<&str>) -> Self {
        let Value::Object(mut claims) = json!({
            "azp": ORIGIN,
            "exp": at(60),
            "fva": [0, -1],
            "iat": NOW,
            "iss": ISSUER,
            "jti": "jti_test01",
            "nbf": at(-5),
            "sid": "sess_test01",
            "sts": "active",
            "sub": subject,
            "v": 2,
        }) else {
            unreachable!("A JSON object literal is an object")
        };
        if let Some(email) = email {
            claims.insert("email".to_owned(), json!(email));
        }
        let Value::Object(header) = json!({"alg": "RS256", "typ": "JWT", "kid": "ins_test01"})
        else {
            unreachable!("A JSON object literal is an object")
        };
        Self {
            header,
            claims,
            signer: Signer::Rsa(key()),
        }
    }

    /// A good token for the first test user.
    pub(crate) fn alice() -> Self {
        Self::for_user(ALICE_SUBJECT, Some(ALICE_EMAIL))
    }

    /// A good token for the second test user.
    pub(crate) fn bob() -> Self {
        Self::for_user(BOB_SUBJECT, Some(BOB_EMAIL))
    }

    /// The token with the claim `name` set to `value`.
    pub(crate) fn with(mut self, name: &str, value: Value) -> Self {
        self.claims.insert(name.to_owned(), value);
        self
    }

    /// The token without the claim `name`.
    pub(crate) fn without(mut self, name: &str) -> Self {
        self.claims.remove(name);
        self
    }

    /// The token with the header parameter `name` set to `value`.
    pub(crate) fn with_header(mut self, name: &str, value: Value) -> Self {
        self.header.insert(name.to_owned(), value);
        self
    }

    /// The token signed by `key` in place of the trusted one.
    pub(crate) fn signed_by(mut self, key: &'static TestKey) -> Self {
        self.signer = Signer::Rsa(key);
        self
    }

    /// The token with `alg` `none` and an empty signature.
    pub(crate) fn alg_none(mut self) -> Self {
        self.header.insert("alg".to_owned(), json!("none"));
        self.signer = Signer::Nothing;
        self
    }

    /// The token with `alg` `HS256`, signed with `secret` as the key: the algorithm-confusion
    /// attack passes the public key's bytes here.
    pub(crate) fn hs256_with(mut self, secret: &[u8]) -> Self {
        self.header.insert("alg".to_owned(), json!("HS256"));
        self.signer = Signer::Hmac(secret.to_vec());
        self
    }

    /// The compact token, three base64url parts.
    pub(crate) fn encode(&self) -> String {
        let header = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&self.header).expect("JSON"));
        let claims = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&self.claims).expect("JSON"));
        let signing_input = format!("{header}.{claims}");
        let signature = match &self.signer {
            Signer::Rsa(key) => key.sign(signing_input.as_bytes()),
            Signer::Hmac(secret) => {
                let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
                hmac::sign(&key, signing_input.as_bytes()).as_ref().to_vec()
            }
            Signer::Nothing => Vec::new(),
        };
        format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(signature))
    }

    /// The token's `sub` claim, if it holds a text one.
    pub(crate) fn subject(&self) -> Option<&str> {
        self.claims.get("sub").and_then(Value::as_str)
    }

    /// The `Authorization` header's value for the token.
    pub(crate) fn bearer(&self) -> String {
        format!("Bearer {}", self.encode())
    }
}

/// The public key's PEM text and DER bytes, which the algorithm-confusion tests use as an HMAC
/// secret.
pub(crate) fn public_key_secrets() -> [Vec<u8>; 2] {
    [
        key().public_pem.clone().into_bytes(),
        key().public_der.clone(),
    ]
}

/// The verifier over [`settings`].
pub(crate) fn verifier() -> Verifier {
    Verifier::new(&settings()).expect("The settings are good")
}

/// What the verifier says of an `Authorization` header's value at [`NOW`].
pub(crate) fn verify(authorization: Option<&str>) -> Result<Caller, Refusal> {
    verifier().verify(authorization, NOW)
}

/// Why the verifier refuses `token` as a bearer token at [`NOW`]; panics when it accepts it.
pub(crate) fn refusal_of(token: &Token) -> Refusal {
    match verify(Some(&token.bearer())) {
        Ok(_) => panic!("The token was accepted"),
        Err(refusal) => refusal,
    }
}

/// The caller `token` is accepted as at [`NOW`]; panics when it is refused.
pub(crate) fn caller_of(token: &Token) -> Caller {
    match verify(Some(&token.bearer())) {
        Ok(caller) => caller,
        Err(refusal) => panic!("The token was refused: {}", refusal.name()),
    }
}

/// A request for `method` and `path`, with the token as its `Authorization` header and a body.
/// **A `?` in `path` starts its query string**, which API Gateway gives apart from the path, as
/// `rawQueryString`: `/sailings?watch=<id>` is the path `/sailings` and the query `watch=<id>`.
pub(crate) fn request(
    method: &str,
    path: &str,
    token: Option<&Token>,
    body: Option<&str>,
) -> ApiRequest {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    ApiRequest {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        authorization: token.map(Token::bearer),
        act_as: None,
        body: body.map(|text| text.as_bytes().to_vec()),
    }
}

/// An error a [`FaultyStore`] gives, whose text holds a mark that no response may echo.
#[derive(Debug)]
pub(crate) struct StoreFault;

impl std::fmt::Display for StoreFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The store failed: {FAULT_MARK}")
    }
}

impl std::error::Error for StoreFault {}

/// A memory store whose identity reads fail, as a read of an identity that points at a user that
/// is not stored does, with an error whose text a response must not hold.
pub(crate) struct FaultyStore {
    inner: MemoryAccountStore,
}

impl FaultyStore {
    /// A store holding what `inner` holds, whose identity reads fail.
    pub(crate) const fn new(inner: MemoryAccountStore) -> Self {
        Self { inner }
    }
}

impl AccountStore for FaultyStore {
    type Error = StoreFault;

    fn user_for_identity(&self, _identity: &Identity) -> Result<Option<User>, Self::Error> {
        Err(StoreFault)
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, Self::Error> {
        self.inner.user(id).map_err(|_| StoreFault)
    }

    fn make_user(
        &mut self,
        identity: &Identity,
        email: &watch::EmailAddress,
    ) -> Result<account::MadeUser, Self::Error> {
        self.inner
            .make_user(identity, email)
            .map_err(|_| StoreFault)
    }

    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &watch::EmailAddress,
    ) -> Result<Option<User>, Self::Error> {
        self.inner.refresh_email(id, email).map_err(|_| StoreFault)
    }

    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&account::TimeZone>,
    ) -> Result<Option<User>, Self::Error> {
        self.inner
            .set_time_zone(id, time_zone)
            .map_err(|_| StoreFault)
    }

    fn set_admin(&mut self, id: &UserId, admin: bool) -> Result<Option<User>, Self::Error> {
        self.inner.set_admin(id, admin).map_err(|_| StoreFault)
    }

    fn admins(&self) -> Result<Vec<UserId>, Self::Error> {
        self.inner.admins().map_err(|_| StoreFault)
    }

    fn list_user(&mut self, id: &UserId) -> Result<(), Self::Error> {
        self.inner.list_user(id).map_err(|_| StoreFault)
    }

    fn users(&self) -> Result<Vec<UserId>, Self::Error> {
        self.inner.users().map_err(|_| StoreFault)
    }
}

/// An answer, already put through the checks that hold for every response.
pub(crate) struct Reply(pub(crate) ApiResponse);

impl Reply {
    /// The status code.
    pub(crate) const fn status(&self) -> u16 {
        self.0.status
    }

    /// The body's text.
    pub(crate) fn body(&self) -> &str {
        &self.0.body
    }

    /// A header's value, by a name in any case.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.0.header(name)
    }

    /// The body as JSON.
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.0.body).expect("The body is JSON")
    }

    /// The error code of an error body.
    pub(crate) fn error_code(&self) -> String {
        self.json()["error"]
            .as_str()
            .expect("An error body has an error code")
            .to_owned()
    }

    /// Asserts the status and the error code.
    pub(crate) fn assert_error(&self, status: u16, code: &str) {
        assert_eq!(self.status(), status, "The status of {}", self.body());
        assert_eq!(self.error_code(), code);
    }

    /// The user's id in a user body, parsed.
    pub(crate) fn user_id(&self) -> UserId {
        UserId::parse(self.json()["id"].as_str().expect("A user body has an id"))
            .expect("The id is a lowercase UUIDv4")
    }

    /// The time zone in a user body: a name, or `None` for `null`.
    pub(crate) fn time_zone(&self) -> Option<String> {
        let json = self.json();
        assert!(
            json.get("timeZone").is_some(),
            "A user body always holds `timeZone`"
        );
        json["timeZone"].as_str().map(str::to_owned)
    }
}

/// A queue that keeps every message it is sent, and refuses whole batches while `failing` holds
/// an error code.
#[derive(Debug, Default)]
pub(crate) struct FakeQueue {
    /// Every message sent, in order.
    pub(crate) sent: Vec<Message>,
    /// The code every batch fails with, while set.
    pub(crate) failing: Option<String>,
}

impl Queue for FakeQueue {
    fn send_batch(&mut self, batch: &[Message]) -> Result<Vec<Delivery>, String> {
        if let Some(code) = &self.failing {
            return Err(code.clone());
        }
        self.sent.extend_from_slice(batch);
        Ok(batch
            .iter()
            .map(|message| Delivery {
                id: message.id.clone(),
                result: Ok(()),
            })
            .collect())
    }
}

/// The API over [`settings`], and the stores, the history and the queue it handles requests over.
pub(crate) struct Harness<A: AccountStore = MemoryAccountStore> {
    /// The handler under test.
    pub(crate) api: Api,
    /// The users' store behind it, open to a test's reading.
    pub(crate) store: A,
    /// The watches' store behind it.
    pub(crate) watches: MemoryWatchStore,
    /// The history behind it, which the API only reads: a test seeds it through the `history`
    /// crate's own `record_check`.
    pub(crate) history: MemoryStore,
    /// The checks queue behind it.
    pub(crate) queue: FakeQueue,
    /// The instance's settings behind it (E0.9-T02-S03): the item `SETTINGS`, `META`, or none,
    /// which a test seeds, or makes unreadable with `MemorySettingsStore::with_item`.
    pub(crate) settings: MemorySettingsStore,
}

impl Harness<MemoryAccountStore> {
    /// An API over an empty memory store.
    pub(crate) fn new() -> Self {
        Self::with_store(MemoryAccountStore::new())
    }
}

impl<A: AccountStore + Sync> Harness<A> {
    /// An API over `store`.
    pub(crate) fn with_store(store: A) -> Self {
        let api = Api::new(&settings()).expect("The settings are good");
        Self {
            api,
            store,
            watches: MemoryWatchStore::new(),
            history: MemoryStore::new(),
            queue: FakeQueue::default(),
            settings: MemorySettingsStore::new(),
        }
    }

    /// Handles `request` at [`NOW`] and checks the answer as every answer is checked.
    pub(crate) fn send(&mut self, request: &ApiRequest) -> Reply {
        let response = self.api.handle(
            &mut self.store,
            &mut self.watches,
            &self.history,
            &mut self.queue,
            &mut self.settings,
            request,
            NOW,
        );
        check_every_response(request, &response);
        Reply(response)
    }

    /// Handles `request` at [`NOW`] through `Api::respond`, with what the log line is made of, and
    /// checks the answer as every answer is checked.
    pub(crate) fn respond(&mut self, request: &ApiRequest) -> Handled {
        let handled = self.api.respond(
            &mut self.store,
            &mut self.watches,
            &self.history,
            &mut self.queue,
            &mut self.settings,
            request,
            NOW,
        );
        check_every_response(request, &handled.response);
        handled
    }

    /// Sends `method` and `path` with `token` and `body`.
    pub(crate) fn call(
        &mut self,
        method: &str,
        path: &str,
        token: Option<&Token>,
        body: Option<&str>,
    ) -> Reply {
        self.send(&request(method, path, token, body))
    }

    /// `GET path`.
    pub(crate) fn get(&mut self, path: &str, token: Option<&Token>) -> Reply {
        self.call("GET", path, token, None)
    }

    /// `POST /login`.
    pub(crate) fn login(&mut self, token: &Token) -> Reply {
        self.call("POST", "/login", Some(token), None)
    }

    /// `PATCH /users/{id}` with a body.
    pub(crate) fn patch(&mut self, id: &str, token: Option<&Token>, body: &str) -> Reply {
        self.call("PATCH", &format!("/users/{id}"), token, Some(body))
    }

    /// Logs `token`'s user in, asserts it was a 200, and gives the user's id.
    pub(crate) fn login_as(&mut self, token: &Token) -> UserId {
        let reply = self.login(token);
        assert_eq!(reply.status(), 200, "Login gave {}", reply.body());
        reply.user_id()
    }
}

/// What a request's token holds: the token, its parts, its `sub` and its `email`.
struct TokenFacts {
    secrets: Vec<String>,
    email: Option<String>,
}

fn facts_of(request: &ApiRequest) -> TokenFacts {
    let mut secrets = Vec::new();
    let mut email = None;
    if let Some(authorization) = &request.authorization {
        let token = authorization
            .split_once(' ')
            .map_or(authorization.as_str(), |(_, token)| token);
        if token.len() >= 16 {
            secrets.push(token.to_owned());
        }
        for part in token.split('.').filter(|part| part.len() >= 16) {
            secrets.push(part.to_owned());
        }
        let claims = token
            .split('.')
            .nth(1)
            .and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        if let Some(claims) = claims {
            if let Some(subject) = claims["sub"].as_str() {
                secrets.push(subject.to_owned());
            }
            // The address every user body MUST hold: the claim's, lower-cased by `POST /login`
            // (D200).
            email = claims["email"].as_str().map(str::to_lowercase);
        }
    }
    TokenFacts { secrets, email }
}

/// The checks that hold for every response of every test: the cache header, the content type, a
/// JSON body, an error's shape, and that no body but the caller's own user holds an address, and
/// none holds the token, its parts, the subject or a store's error text.
///
/// **The cache header is `private, no-store`, but for a sailing's history**: a 200 of
/// `GET /sailings/{id}` carries `private, max-age=<n>`, `n` the seconds until the
/// next 12:00:00 UTC (D83, D120, 8), which is from 1 to 86,400.
pub(crate) fn check_every_response(request: &ApiRequest, response: &ApiResponse) {
    let context = format!(
        "{} {} gave {}",
        request.method, request.path, response.status
    );
    let cache_control = response.header("cache-control");
    if response.status == 200 && request.method == "GET" && request.path.starts_with("/sailings/") {
        let seconds = cache_control
            .and_then(|value| value.strip_prefix("private, max-age="))
            .and_then(|seconds| seconds.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("Cache-Control is private with a max-age, {context}"));
        assert!((1..=86_400).contains(&seconds), "The max-age, {context}");
    } else {
        assert_eq!(
            cache_control,
            Some("private, no-store"),
            "Cache-Control, {context}"
        );
    }
    let body = &response.body;
    if response.status == 204 {
        assert!(body.is_empty(), "A 204 has no body, {context}");
        assert_eq!(
            response.header("content-type"),
            None,
            "A 204 has no Content-Type, {context}"
        );
        return;
    }
    let content_type = response
        .header("content-type")
        .unwrap_or_else(|| panic!("A Content-Type is sent, {context}"));
    assert!(
        content_type.starts_with("application/json"),
        "The Content-Type is JSON, not {content_type}, {context}"
    );
    let json: Value = serde_json::from_str(body)
        .unwrap_or_else(|error| panic!("The body is JSON ({error}), {context}"));
    if response.status >= 400 {
        assert_error_shape(&json, &context);
    }

    let facts = facts_of(request);
    for secret in &facts.secrets {
        assert!(
            !body.contains(secret.as_str()),
            "The body echoes the token or the subject, {context}"
        );
    }
    assert!(
        !body.contains(SUBJECT_MARK),
        "The body holds a subject, {context}"
    );
    assert!(
        !body.contains(FAULT_MARK) && !body.contains("cut off") && !body.contains("stored nothing"),
        "The body holds a store's error text, {context}"
    );
    // `GET /admin/users` answers the addresses of the users who are not admins, to an admin
    // (E0.12-T02-S05, D252): its own tests hold which, and that it holds no other.
    if request.method == "GET" && request.path == "/admin/users" && response.status == 200 {
        return;
    }
    // While an admin acts as another user (D252), a user body is the acted user's, with that
    // user's own address, which is not the token's.
    let own = if request.act_as.is_some() {
        Own::Acted(facts.email.as_deref())
    } else {
        Own::Token(facts.email.as_deref())
    };
    check_addresses(response, own, &context);
}

/// Whose address a user body MAY hold.
#[derive(Clone, Copy)]
enum Own<'a> {
    /// The caller's own, from their token's claim.
    Token(Option<&'a str>),
    /// The acted user's: one known address, not the token's, which is given, and no other
    /// (E0.12-T02-S05).
    Acted(Option<&'a str>),
}

fn assert_error_shape(json: &Value, context: &str) {
    let object = json
        .as_object()
        .unwrap_or_else(|| panic!("An error body is an object, {context}"));
    let code = object
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("An error body has an `error` text, {context}"));
    assert!(
        !code.is_empty()
            && code
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
        "The error code `{code}` is snake_case, {context}"
    );
    let message = object
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("An error body has a `message` text, {context}"));
    assert!(!message.is_empty(), "The message is not empty, {context}");
    assert_eq!(
        object.len(),
        2,
        "An error body holds `error` and `message` only, {context}"
    );
}

/// Checks that an address is in a body only as the `email` of a user body, and is then the
/// caller's own, from the caller's token, or the acted user's while acting.
fn check_addresses(response: &ApiResponse, own: Own<'_>, context: &str) {
    let body = &response.body;
    let user_body = response.status == 200
        && serde_json::from_str::<Value>(body).is_ok_and(|json| json.get("email").is_some());
    if !user_body {
        assert!(
            !body.to_ascii_lowercase().contains("@example.com"),
            "No body but a user's holds an address, {context}"
        );
        return;
    }
    let json: Value = serde_json::from_str(body).expect("Checked above");
    let object = json.as_object().expect("A user body is an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["admin", "email", "id", "timeZone"],
        "A user body's keys, {context}"
    );
    UserId::parse(object["id"].as_str().expect("The id is text"))
        .unwrap_or_else(|_| panic!("The id is a lowercase UUIDv4, {context}"));
    assert!(
        object["admin"].is_boolean(),
        "The admin flag is a boolean, always present (E0.9-T01-S03), {context}"
    );
    assert!(
        object["timeZone"].is_null() || object["timeZone"].is_string(),
        "The time zone is a name or null, {context}"
    );
    let email = object["email"].as_str().expect("The address is text");
    match own {
        Own::Token(own) => assert_eq!(
            Some(email),
            own,
            "A user body holds the caller's own address and no other, {context}"
        ),
        Own::Acted(token) => {
            assert!(
                KNOWN_ADDRESSES.contains(&email),
                "A user body holds the acted user's address, {context}"
            );
            assert_ne!(
                Some(email),
                token,
                "A user body while acting holds the acted user's address, not the caller's, \
                 {context}"
            );
        }
    }
    for address in KNOWN_ADDRESSES {
        if address != email {
            assert!(
                !body.contains(address),
                "The body holds another address, {context}"
            );
        }
    }
}

/// Asserts that a memory store holds no user item and no identity item.
pub(crate) fn assert_nothing_stored(store: &MemoryAccountStore) {
    assert_eq!(store.user_ids().len(), 0, "A user item was stored");
    assert_eq!(store.identity_count(), 0, "An identity item was stored");
}

/// A random version 4 UUID's text that no test user has.
pub(crate) fn random_id() -> String {
    UserId::random().to_string()
}
