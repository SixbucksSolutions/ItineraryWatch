// The fake of Clerk's Frontend API, for the signed-in pages of the local build (E0.12-T02-S01,
// D246). RFC 2119 keywords; the capitals are load-bearing. **Every answer cites where its shape
// comes from**: Clerk's Frontend API reference (<https://clerk.com/docs/reference/frontend-api>,
// read on 2026-12-17), or the code of `@clerk/clerk-js` 6.50.1 that reads it. **Every value is made
// up**: `example.com` addresses, ids that name no one, and a token that is not signed.
import { type FakeAnswer, type FakeRequest, json } from "./measure-fakes.ts";
import { USER_EMAIL } from "./measure-world.ts";

const SESSION_ID = "sess_madeup00000000000000000001";
const USER_CLERK_ID = "user_madeup00000000000000000001";

function base64url(text: string): string {
  return Buffer.from(text).toString("base64url");
}

/**
 * A made-up session token for `now`, in seconds: three segments, the first two JSON, and a third
 * that is not a signature. **It is signed by no one and the API would refuse it.** The claims are
 * those `crates/README.md`'s `Verifier` reads (`iss`, `sub`, `exp`, `nbf`, `iat`, `azp`, `sts`,
 * and `admin`, `email`); `exp` is a day away, so that the page's own refreshes never run in a
 * measured load. `@clerk/clerk-js` 6.50.1 reads only that the string has three non-empty
 * segments, JSON in the first two (its token decoder), and `exp`.
 */
export function fakeToken(now: number, clerkOrigin: string, appOrigin: string): string {
  const header = { alg: "RS256", typ: "JWT", kid: "made-up-key" };
  const claims = {
    iss: clerkOrigin,
    sub: USER_CLERK_ID,
    sid: SESSION_ID,
    azp: appOrigin,
    sts: "active",
    iat: now,
    nbf: now - 10,
    exp: now + 86_400,
    admin: true,
    email: USER_EMAIL,
  };
  return [
    base64url(JSON.stringify(header)),
    base64url(JSON.stringify(claims)),
    base64url("not-a-signature"),
  ].join(".");
}

/**
 * The Frontend API reference's `Client.User`, every field it requires: the identification arrays
 * are empty, since `@clerk/clerk-js` 6.50.1's `User.fromJSON` reads each with an empty default and
 * this app reads only whether a session exists and its token.
 */
function fakeUser(stamp: number): Record<string, unknown> {
  return {
    object: "user",
    id: USER_CLERK_ID,
    username: null,
    first_name: "Example",
    last_name: "Admin",
    has_image: false,
    image_url: "",
    primary_email_address_id: null,
    primary_phone_number_id: null,
    primary_web3_wallet_id: null,
    password_enabled: false,
    two_factor_enabled: false,
    totp_enabled: false,
    backup_code_enabled: false,
    email_addresses: [],
    phone_numbers: [],
    web3_wallets: [],
    passkeys: [],
    external_accounts: [],
    saml_accounts: [],
    public_metadata: { admin: true },
    unsafe_metadata: {},
    external_id: null,
    last_sign_in_at: stamp,
    banned: false,
    locked: false,
    lockout_expires_in_seconds: null,
    verification_attempts_remaining: 100,
    created_at: stamp,
    updated_at: stamp,
    delete_self_enabled: false,
    create_organization_enabled: false,
    last_active_at: stamp,
    mfa_enabled_at: null,
    mfa_disabled_at: null,
    legal_accepted_at: null,
  };
}

/**
 * The reference's `Client.Session`, every field it requires, active, with `last_active_token` the
 * made-up token: `@clerk/clerk-js` 6.50.1's `Session` constructor puts that token in its cache, so
 * `getToken()` answers from it and makes no request while it has not expired.
 */
function fakeSession(now: number, clerkOrigin: string, appOrigin: string): Record<string, unknown> {
  const stamp = now * 1000;
  return {
    object: "session",
    id: SESSION_ID,
    status: "active",
    expire_at: stamp + 7 * 86_400_000,
    abandon_at: stamp + 30 * 86_400_000,
    last_active_at: stamp,
    last_active_token: { object: "token", jwt: fakeToken(now, clerkOrigin, appOrigin) },
    last_active_organization_id: null,
    user: fakeUser(stamp),
    public_user_data: {
      first_name: "Example",
      last_name: "Admin",
      image_url: "",
      has_image: false,
      identifier: USER_EMAIL,
      user_id: USER_CLERK_ID,
    },
    factor_verification_age: null,
    actor: null,
    created_at: stamp,
    updated_at: stamp,
  };
}

/**
 * `GET /v1/client`'s answer: the wrapper `{"response", "client"}` of the reference's
 * `Client.ClientWrappedClient`, around `Client.Client`, every field it requires, holding the one
 * active session.
 */
export function fakeClient(now: number, clerkOrigin: string, appOrigin: string): unknown {
  const stamp = now * 1000;
  const client = {
    object: "client",
    id: "client_madeup0000000000000000001",
    sessions: [fakeSession(now, clerkOrigin, appOrigin)],
    sign_in: null,
    sign_up: null,
    last_active_session_id: SESSION_ID,
    last_authentication_strategy: null,
    // A year away: `@clerk/clerk-js`' `Client.isEligibleForTouch` is true only within 8 days.
    cookie_expires_at: stamp + 365 * 86_400_000,
    captcha_bypass: false,
    created_at: stamp,
    updated_at: stamp,
  };
  return { response: client, client };
}

/**
 * `GET /v1/environment`'s answer, the reference's `Client.Environment`: `@clerk/clerk-js` 6.50.1's
 * `Environment.fromJSON` reads `auth_config`, `display_config`, `user_settings`,
 * `organization_settings`, `commerce_settings`, `api_keys_settings`, `protect_config`,
 * `maintenance_mode`, `client_debug_mode` and `partitioned_cookies`, each object's fields with a
 * default, so only the fields the library's load or this app reads are given:
 * `display_config.instance_environment_type` `production`, which is what a `pk_live_` key names,
 * and the sign-in and sign-up URLs the app's "Sign in" would use.
 */
export function fakeEnvironment(appOrigin: string): unknown {
  return {
    object: "environment",
    auth_config: {
      object: "auth_config",
      id: "aac_madeup0000000000000000001",
      single_session_mode: true,
      url_based_session_syncing: false,
      claimed_at: null,
      reverification: false,
    },
    display_config: {
      object: "display_config",
      id: "display_madeup000000000000000001",
      instance_environment_type: "production",
      application_name: "Example",
      branded: false,
      home_url: appOrigin,
      sign_in_url: "https://accounts.example.com/sign-in",
      sign_up_url: "https://accounts.example.com/sign-up",
      after_sign_out_all_url: appOrigin,
      after_sign_out_one_url: appOrigin,
      after_sign_out_url: appOrigin,
      backend_host: "clerk.example.com",
    },
    user_settings: {
      attributes: {},
      social: {},
      sign_in: { second_factor: { required: false } },
      sign_up: { progressive: true },
      password_settings: {},
      username_settings: {},
      actions: {},
    },
    organization_settings: { enabled: false },
    maintenance_mode: false,
    client_debug_mode: false,
    partitioned_cookies: false,
  };
}

/**
 * The CORS headers of an answer to the browser at the request's origin. A Frontend API call is
 * made with `credentials: "include"` (`@clerk/clerk-js` 6.50.1's `fapiClient`), so the Fetch
 * standard (<https://fetch.spec.whatwg.org/#http-cors-protocol>) needs the one origin and
 * `Access-Control-Allow-Credentials: true`, not a wildcard.
 */
function clerkCors(request: Readonly<FakeRequest>): Record<string, string> {
  const origin = request.headers["origin"];
  return origin === undefined
    ? {}
    : { "access-control-allow-origin": origin, "access-control-allow-credentials": "true" };
}

/**
 * Clerk's Frontend API, as the page's load uses it: `GET /v1/environment`, `GET /v1/client`, and
 * `POST /v1/client/sessions/{id}/tokens` should the library refresh the token. **`undefined` is
 * a request no fake answers**, which fails the run.
 */
export function clerkAnswer(
  request: Readonly<FakeRequest>,
  nowSeconds: number,
  appOrigin: string,
): FakeAnswer | undefined {
  const { method, pathname, origin } = request;
  const cors = clerkCors(request);
  if (method === "OPTIONS") {
    // The preflight of a call with a header a simple request does not allow: answer what it asks.
    return {
      status: 204,
      headers: {
        ...cors,
        "access-control-allow-methods": request.headers["access-control-request-method"] ?? "GET",
        "access-control-allow-headers": request.headers["access-control-request-headers"] ?? "",
        "access-control-max-age": "600",
      },
      body: "",
    };
  }
  if (method === "GET" && pathname === "/v1/environment") {
    return json(200, fakeEnvironment(appOrigin), cors);
  }
  if (method === "GET" && pathname === "/v1/client") {
    return json(200, fakeClient(nowSeconds, origin, appOrigin), cors);
  }
  if (method === "POST" && pathname === `/v1/client/sessions/${SESSION_ID}/tokens`) {
    // The reference's "Create Session Token": `{"jwt"}`; the library reads it as a `Token`.
    const jwt = fakeToken(nowSeconds, origin, appOrigin);
    return json(200, { object: "token", jwt }, cors);
  }
  return undefined;
}
