# Clerk's session tokens and the demo's client

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.7-T01-S01 researcher's reading on 2026-12-02, ending at 12:15pm EST, of
Clerk's public documentation, changelog and blog, and AWS's public documentation for API Gateway.
The story is E0.7-T01-S01 in [the v0.7 epic](../epics/v0.7.md), bound by the clean room in
[AGENTS.md](../../AGENTS.md). **No Clerk account, key, sign-in or token was used, and no request
was made to Clerk's Frontend API, its Backend API or any instance's endpoint**: every fact below
comes from a documentation page, listed under [Sources](#sources) with the date it was read. It
makes no design call: where the epic needs one, it says "the architect's call" or "Terry's call"
and stops. **The architect takes it to Terry before T02 starts** (D105). The story's reviewer
read the load-bearing pages again the same day, under the same limits, corrected what they did
not say, and added S39 to S41.

**Marking.** **Documented** means a page under [Sources](#sources) says it, and the source is
named as (S*n*). **Inferred** means reasoned from what the pages say, and may be wrong. **Not
settled** means the pages read do not say, and it is listed under
[What the documentation did not settle](#what-the-documentation-did-not-settle). The production
instance is assumed to be on `itinerarywatch.com`, as D104 settles; every value below that names
it, such as `https://clerk.itinerarywatch.com`, is inferred from Clerk's own examples, and Terry
reads the real one from Clerk's Dashboard.

**Added for v0.9:** [section 7](#7-the-admin-claim-from-public-metadata), the admin claim's
shortcode, read by E0.9-T01-S03's implementer on 2026-12-06 at about 9:30pm EST under the same
limits: Clerk's documentation pages only, with no account, sign-in, token or request to Clerk.

## The short answer

- **A Clerk session token is an RS256 JWT that lives 60 seconds**, and Clerk's frontend SDK
  refreshes it in the background every 50 seconds (documented, S2, S3, S4). Its version 2 claims
  are `azp`, `exp`, `fva`, `iat`, `iss`, `jti`, `nbf`, `sid`, `sts`, `sub` and `v`, with `pla`,
  `fea`, `o` and `act` only where plans, organizations or impersonation apply (S1).
- **A backend verifies it with no network call** by holding the instance's PEM public key as
  configuration, from the Dashboard's **API keys** page, **Show JWT public key**, **PEM Public
  Key** (documented, S2, S5). It checks the algorithm, the signature, `exp` and `nbf`, and that
  `azp` is one of its known origins (S2); Clerk's own verifier also checks `iss` when it is given
  one, and allows 5 seconds of clock skew (S5, S6). **`sub` is the Clerk user id.**
- **The email claim is added on the Dashboard's Sessions page**, under **Customize session
  token**, as a claim such as `"email": "{{user.primary_email_address}}"` (documented, S7, S8).
  Custom claims SHOULD stay under 1.2KB (S1, S7). A token issued before the change carries the
  claim from its next refresh, within a minute (S7).
- **API Gateway's HTTP API JWT authorizer can verify a Clerk session token**, but only once a
  static `aud` claim is added to it, since the authorizer requires an audience and Clerk's token
  carries none by default (documented, S9, S10, S16). **It cannot check `azp`**, it fetches the
  keys over the network, and the function would still read `azp` and the email from the claims.
  It is an option, not a replacement for the function's own check; the epic's design stands.
- **The demo's client: a production Clerk instance accepts sign-in only from pages on
  `itinerarywatch.com` and its subdomains** (documented, S11, S12), so a local file or
  `localhost` page is ruled out, and every option that signs in through a browser needs a page
  served from that domain. **The recommendation is one static HTML page, served by the API
  function itself at `https://api.itinerarywatch.com`, that loads ClerkJS from the instance's
  Frontend API and calls the API from the same origin.** It needs Terry's word on an exception to
  D77 for the page's JavaScript, and the architect's on a route that is not JSON.

## 1. The session token's claims and lifetime

**The version.** Version 1 of the session token was deprecated on 2025-04-14, and an instance is
moved to version 2 on the Dashboard's Updates page (documented, S1). A production instance made
in v0.7 is expected to issue version 2 (inferred), whose `v` claim is `2`. The table is version 2.

| Claim | What it means (S1) | Notes |
| --- | --- | --- |
| `azp` | The authorized party: the `Origin` header of the browser's request to the Frontend API, that is, the origin of the page that runs Clerk's SDK, such as `https://example.com` | MAY be absent when the request carried no `Origin` (S1, S2) |
| `exp` | When the token expires, a Unix time | Set by the token lifetime, 60 seconds for a session token (S3) |
| `fva` | Factor verification age: minutes since the first and the second factor were verified; `-1` for a factor never verified or not set | Not needed by the API |
| `iat` | When the token was issued, a Unix time | |
| `iss` | The issuer: the instance's Frontend API URL, such as `https://clerk.your-site.com` in production and `https://your-site.clerk.accounts.dev` in development | For `itinerarywatch.com`, `https://clerk.itinerarywatch.com` (inferred) |
| `jti` | The token's unique id | |
| `nbf` | Not before, a Unix time | Set from the allowed clock skew, 5 seconds by default (S8) |
| `sid` | The session's id | |
| `sts` | The session's status | `pending` while a user must still choose an organization, where one is required (S2) |
| `sub` | The subject: the id of the session's user | The Clerk user id |
| `v` | The token's version | `2` |
| `pla`, `fea` | The active plan and the features enabled, for Clerk's billing | Not used by ItineraryWatch |
| `o` | The active organization: `id`, `slg`, `rol`, `per`, `fpm` | Present only with an active organization |
| `act` | The actor, during impersonation: `iss`, `sid`, `sub` | Present only while impersonating |

**The header** carries `alg`, `typ` and `kid`, and `oiat`, which is for Clerk's internal use; a
parser MUST ignore header parameters it does not know, since Clerk may add more (documented, S1).
**Default claims cannot be overridden** by templates (documented, S1); that a session token's
customization cannot override them either is inferred.

**The lifetime is 60 seconds** (documented, S3): Clerk sets "an extremely short session token
lifetime of 60 seconds". **The frontend refreshes it** on a 50-second interval, through the
Frontend API's `/client/sessions/<id>/tokens`, allowing 10 seconds for network latency, so that a
page always holds an unexpired token (S3). The token sits in the `__session` cookie on the app's
own domain, which is not HttpOnly, beside the long-lived `__client` cookie on the Frontend API's
domain, which is HttpOnly and is what lets the SDK mint new session tokens (S3).
**`Clerk.session.getToken()`** returns the current token, from a cache that is renewed when the
token in memory has expired (documented, S13). Its result is typed `Promise<null | string>`, and
"tokens can only be generated if the user is signed in" (S13); that it returns `null` when no
user is signed in is inferred.

**The signing algorithm is RS256.** Clerk's manual verification guide pins
`algorithms: ['RS256']` as "The algorithm used to sign the token" (documented, S2), and its
networkless key is an RSA public key in PEM form (S5). No page read offers another algorithm for
a session token. The ID tokens Clerk issues as an OAuth provider are RS256 too (S14).

## 2. Verifying it without a network call

**Clerk's manual JWT verification guide** (S2) gives these steps, in its order:

1. **Take the token** from the `__session` cookie on a same-origin request, or from the
   `Authorization: Bearer` header on a cross-origin one.
2. **Get the public key**, one of three ways: the Backend API's JWKS endpoint (which needs the
   secret key, inferred from S5 and S6), the instance's JWKS URL, which is the Frontend API URL
   followed by `/.well-known/jwks.json`, or the **JWKS Public Key** from the Dashboard's API keys
   page, held as configuration.
3. **Verify the token**: that its algorithm is the expected one; its signature, with the public
   key; that it is not expired (`exp`) and is already valid (`nbf`); and that `azp`, when present,
   equals one of the application's known origins.
4. **Optionally reject a `pending` session**: with organizations required, a token whose `sts`
   is `pending` belongs to a user who has not yet chosen one.
5. **Then the user is signed in**, and the session's and the user's ids are read from `sid` and
   `sub`.

**The key as configuration.** Clerk's own SDK calls this "networkless" verification: its
`jwtKey` option takes "the PEM public key from the API keys page, then Show JWT public key, PEM
Public Key" in the Dashboard, and is conventionally set as `CLERK_JWT_KEY` (documented, S5, S6).
**Without it, Clerk's SDK fetches the JWKS from the Backend API**, which needs the secret key
(S5, S6). The API holds no secret key (D104), so the PEM key is the only route that fits, and
it is public, not a secret (D3, and the epic's rules). **Where Terry finds each value**:

| Value | Where, in Clerk's Dashboard | Source |
| --- | --- | --- |
| The PEM public key | **API keys**, then **Show JWT public key**, the **PEM Public Key** block | S5 |
| The issuer, the Frontend API URL | **API keys**, then **Show API URLs**, the **Frontend API URL** field | S16 |
| The DNS records that make the Frontend API `clerk.itinerarywatch.com` | **Domains** | S12 |

**The issuer.** `iss` is "the Frontend API URL of your instance", `https://clerk.your-site.com`
for a production instance (documented, S1); in production the Frontend API is a subdomain of the
application, reached by a CNAME record (S3). **For `itinerarywatch.com` it is expected to be
`https://clerk.itinerarywatch.com`** (inferred). The manual guide does not check `iss` (S2), but
Clerk's `verifyToken()` does when it is given an `issuer`: "the token's `iss` claim must match one
exactly" (documented, S6). **The function SHOULD compare `iss` exactly with the configured
value**, which costs nothing and refuses a token from any other Clerk instance signed with a key
that is not ours; a mismatch, such as a trailing slash, fails every token, so the configured
value SHOULD be copied from the Dashboard as it stands.

**The authorized party.** `azp` is the origin of the page that asked the Frontend API for the
token (documented, S1), and checking it "protects your application from the subdomain cookie
leaking attack" (S5, S6). Clerk "highly recommends" an explicit list (S5, S11). **Its values are
the origins of the pages that call the API, with scheme and no path or trailing slash**: for
the recommended demo page, `https://api.itinerarywatch.com`; for v0.8's web app,
`https://itinerarywatch.com` (inferred). The manual guide skips the check when `azp` is absent
(S2); **whether the function requires it to be present is the architect's call**. Every token
ItineraryWatch expects comes from a browser page, which always sends `Origin` on these requests
(inferred), so requiring it costs nothing that is known.

**The times.** The guide checks `exp` and `nbf` against the current time with no leeway (S2).
Clerk's `verifyToken()` allows **5 seconds of clock skew by default** (`clockSkewInMs`, 5000,
S6), and Clerk's own `nbf` is already set back by the template's allowed clock skew, 5 seconds
by default (S1, S8). **The function SHOULD allow 5 seconds**, as Clerk's verifier does. Neither
Clerk page checks `iat`; a token whose `iat` is in the future beyond the skew MAY be refused as
well, as API Gateway does (S9).

**Anything else.** `sts` is `pending` while a user must still choose an organization, where one
is required (S2); ItineraryWatch uses no organizations. **Refusing a token whose `sts` is
present and is not `active` is the architect's call** (not settled: the pages read do not list
`sts`'s values). Clerk's verifier also takes an `audience`, checked against `aud` when given (S6);
a Clerk session token has no `aud` unless one is added (section 4).

**The user's identity is `sub`**, "the ID of the current user of the session" (documented, S1).
**Whether it is stable**: no page read says in so many words that a Clerk user id never changes,
and none describes a way to change it. A user moved to another Clerk instance gets a new id,
since Clerk's migration guide keeps the old one in `external_id` (S15). **With one production
instance and no move between instances (D104), `sub` is the user's stable id** (inferred), which
is what the `IDENTITY#clerk|<id>` item needs.

## 3. Adding the email claim

**Where:** the Dashboard's **Sessions** page, under **Customize session token**, in the
**Claims** editor, then **Save** (documented, S7). **What:** a JSON object whose values MAY be
shortcodes; Clerk's own example adds `"primaryEmail": "{{user.primary_email_address}}"` (S7).
The shortcodes are those of JWT templates (S8):

| Shortcode | What it gives (S8) |
| --- | --- |
| `{{user.primary_email_address}}` | The user's primary email address, a string, or `null` |
| `{{user.email_verified}}` | Whether the user has a verified email address, a boolean |

**The claim's name is ours to choose**; it MUST NOT be the name of a default claim, which a
customization cannot override (S1). **The researcher's suggestion**, for the architect:

```json
{
  "email": "{{user.primary_email_address}}",
  "email_verified": "{{user.email_verified}}"
}
```

**The size limit:** custom claims SHOULD stay under 1.2KB in all, since the token is held in a
cookie and most browsers cap a cookie at about 4KB; a token too large for its cookie is not set,
"which will break your app" (documented, S1, S7). Two short claims are far inside it.

**Whether the address can be unverified.** A user who accepts an invitation through its link
has the address verified automatically; one whose invitation has expired signs up through the
normal flow, and the address "will not be auto-verified" (documented, S17). A Google sign-in
links to an existing account only when both sides hold the address verified; an unverified
address is verified first (S18). **Whether a primary address can ever be unverified is not
settled** by the pages read, and `{{user.email_verified}}` says whether the user has "a verified
email address", which may not be the primary one (S8). **The function SHOULD refuse
`POST /login` when the email claim is missing, `null` or not a string**, since a user item with
no address could not be emailed; whether it also requires `email_verified` to be `true` is the
architect's call.

**Tokens issued before the change.** "Clerk refreshes the session token every 60 seconds, so a
claim can be up to a minute out of date after the underlying data changes" (documented, S7). A
token issued before the claim was added carries no claim and expires within 60 seconds; the next
one carries it (inferred). **Terry MUST add the claim before the API is first called**, which the
epic's "What Terry provides" already orders, and the function returns an error for a token
without it rather than make a user with no address.

## 4. Whether API Gateway's JWT authorizer can verify it

**What the HTTP API's JWT authorizer does** (documented, S9, S10):

1. It reads the token from the configured identity source, such as
   `$request.header.Authorization`, alone or after `Bearer`.
2. It checks the algorithm and the signature with the public key "fetched from the issuer's
   `jwks_uri`". **Only RSA-based algorithms are supported**, so RS256 is accepted.
3. It caches the public key **for up to two hours, best effort**; on a miss it fetches the key
   over the network, adding latency to that request, and "APIs with a low or intermittent request
   rate are more likely to experience these fetches".
4. It checks `kid` against the key set, `iss` against the configured `issuer`, **`aud` (or
   `client_id` when there is no `aud`) against the configured audiences**, `exp`, `nbf` and `iat`
   against the current time, and a route's scopes against `scope` or `scp` when a route requires
   any.
5. **Both `issuer` and `audience` are required** for a JWT authorizer (S10).
6. It passes the token's claims to the function, at `requestContext.authorizer.jwt.claims`.

**The issuer's keys are found by OpenID Connect discovery.** AWS's page for the REST API's JWT
authorizer, a newer feature on the same model, says that each issuer "must publish an OIDC
discovery document at `/.well-known/openid-configuration`", read when the authorizer is made, and
that it allows 60 seconds of clock skew on `exp`, `nbf` and `iat` (documented, S19, S20). The HTTP
API page names only the `jwks_uri` (S9), and that it is found the same way is inferred.

**Clerk's side.** A Clerk session token **has no `aud` by default**, and Clerk's own blog post on
API Gateway adds one by customizing the session token, `{"aud": "ClerkJwtAuthorizer"}`, any string
both sides agree on, then sets the authorizer's issuer to the Frontend API URL and its audience
to that string (documented, S16). An earlier change to Clerk's SDK says likewise that "the `aud`
claim may be specified in the session customization settings" (S21). Clerk's documentation names
`/.well-known/jwks.json` and `/.well-known/oauth-authorization-server` on the Frontend API (S14,
S22); **that the Frontend API also serves `/.well-known/openid-configuration` is inferred** from
Clerk's blog post, whose authorizer works with the Frontend API URL as its issuer (S16), and is
not confirmed by a documentation page read.

**So the authorizer can verify a Clerk session token**, once a static `aud` is added to the
session token as a custom claim, beside the email claim. **What it would not check:**

- **`azp`.** The HTTP API's JWT authorizer has no rule for any other claim (S9). The function
  would still have to compare `azp` itself, from the claims it is passed.
- **`sts`** and the email claim's presence, which the function checks either way.
- **Its clock skew** is not configurable; the HTTP API page states none (S9).

**The REST API's JWT authorizer**, which v0.7 does not use, could check `azp`: it takes up to 10
claim rules an issuer, each naming a claim that MAY be required and that matches at most one
expected string, exactly (documented, S39). One rule, `azp` equal to the demo page's origin, would
hold v0.7's one authorized party, but not a second origin such as v0.8's. The epic's API is an
HTTP API (D105), so this is noted, not proposed.

**The trade-offs:**

| | The function verifies (the epic's design) | The authorizer verifies |
| --- | --- | --- |
| Network | None: the key is configuration | API Gateway fetches the key set from Clerk's Frontend API, cached up to two hours; with two users a month, most requests are likely to be a miss (inferred from S9) |
| Key rotation | The PEM key in configuration MUST be replaced and the stack deployed | Followed by itself, through the key set |
| `azp` | Checked | Not checked; the function MUST still check it from the claims |
| Clerk change needed | The email claim only | The email claim and a static `aud` |
| Tests | The function's tests sign tokens with a test key and exercise every check (as E0.7-T02-S01 plans) | The signature and the times are AWS's and cannot be tested locally; only what the function reads after it |
| CORS | No effect | A route with the authorizer refuses a browser's preflight `OPTIONS`, which carries no `Authorization`, unless the API's CORS configuration answers it first (S16, S23) |
| Configuration | Issuer, PEM key, the authorized parties | Issuer, audience, the authorized parties |
| Failure | Answers 401 with no detail, as the epic says | API Gateway's own 401 |

**The researcher's reading**, for the architect: the authorizer can stand in for the signature,
the issuer and the times, but not for `azp`, so the function keeps a check either way; and it
trades the function's networkless verification for a fetch from Clerk's Frontend API that is
likely to fall on most requests at ItineraryWatch's traffic. **Nothing found argues against
the epic's design**, the function verifying the token itself by the PEM key. Rotating Clerk's key
is rare and signs every user out (S3), and replacing one value in configuration then is cheap.

## 5. How a user signed in through Clerk drives the API in v0.7's demo

**The demo** (epic v0.7): Terry, and a second user at an address of his own, each sign in, one
with a password and one with Google; each calls `POST /login`, makes, changes and removes a
watch through the API, and sees the other's watch answer 404.

### What every option meets

- **A production instance accepts only its own domain.** "Production keys (`pk_live_` and
  `sk_live_`) only work with your configured production domain. This means `localhost` won't
  work with production keys", because "Clerk enforces origin validation in production"; mapping a
  subdomain to `127.0.0.1` in a hosts file is "strongly discouraged and not officially supported",
  and social providers such as Google have "their own redirect URL restrictions", which such a
  local subdomain would not pass unless it were added to each provider's configuration
  (documented, S11). With a root domain set, "Clerk's authentication will work across all
  subdomains", and the Frontend API by default accepts cross-origin requests from any subdomain
  of the root domain (S12). **So a browser page that
  signs in MUST be served over HTTPS from `itinerarywatch.com` or one of its subdomains.** A file
  opened from disk or a page on `localhost` is ruled out.
- **Sign-up is on Clerk's Account Portal.** An invitation's link opens the Account Portal's
  sign-up page, at `https://accounts.itinerarywatch.com` in production (inferred from
  `https://accounts.<your-domain>.com/sign-in`), and returns the user to the application with an
  active session (documented, S17, S24). No option builds a sign-up page. **An Account Portal page
  opened with no `redirect_url`**, as an invitation's link sent from the Dashboard is (S17), sends
  the user back only to the fallback set on the Dashboard's **Account Portal** page, **Redirects**
  tab (documented, S41), so that fallback MUST name the page the demo signs in on.
- **A token lives 60 seconds** (S3). An option that holds a page open gets a fresh one from
  `Clerk.session.getToken()` for every call (S13); an option that copies a token out has a minute
  to use it.
- **No option MAY need a Clerk secret key.** The API holds none, and no agent holds a Clerk
  credential (the epic's rules). This rules out Clerk's sign-in tokens, which only the Backend API
  makes (documented, S25), and the Backend API's JWKS endpoint; that every Backend API call needs
  the secret key is inferred from S5 and S6.
- **No session token MAY be shown**, printed or logged (the epic's rules). An option that has
  Terry copy a token by hand runs against that rule.

### Option A: a static page that signs in with ClerkJS and calls the API

**What it is.** One HTML file, with a short inline script, that loads Clerk's UI bundle and
ClerkJS from the instance's Frontend API with two `<script>` tags, as Clerk's JavaScript
quickstart shows (documented, S26): first
`src="https://<Frontend API>/npm/@clerk/ui@1/dist/ui.browser.js"`, then
`src="https://<Frontend API>/npm/@clerk/clerk-js@6/dist/clerk.browser.js"` with
`data-clerk-publishable-key` set to the instance's publishable key. That key is the one Clerk
gives "for use in the frontend", where the secret key MUST NOT be exposed (S27); that it is not a
secret is inferred. The script calls
`Clerk.load({ ui: { ClerkUI: window.__internal_ClerkUICtor } })`, mounts Clerk's sign-in form
with `Clerk.mountSignIn()` when no one is signed in (S26), and sends each API call with
`Authorization: Bearer ${await Clerk.session.getToken()}`, as Clerk's guide to authenticated
requests shows (S28). **There is no npm package, no bundler and no
build**: the quickstart's `<script>` route edits only `index.html`, while its npm route needs a
bundler such as Vite (documented, S26); that the `<script>` route needs no build is inferred,
since the page does not say so in as many words. It has a form for each route: log in, set the
time zone, list, make, read, change and remove a watch, and read a watch by an id pasted in, for
the 404. **The page MUST NOT show the session token or Clerk's user id**, such as
`Clerk.user.id`; it shows only what the API returns.

**Where it is served: two ways.**

- **A1: by the API function, at `https://api.itinerarywatch.com`**, such as `GET /` or
  `GET /demo`, the HTML compiled into the Rust binary. The page and the API share one origin, so
  the calls need **no CORS**, and `azp` is `https://api.itinerarywatch.com`. **Nothing new is
  deployed**: one more route on the function E0.7-T04-S02 deploys anyway.
- **A2: by Cloudflare, at `https://itinerarywatch.com`**, through Workers static assets, as D40
  chose for v0.8's app. It brings v0.8's hosting forward: a Worker, a deploy workflow and a
  Cloudflare API token as a GitHub secret, which D36 took down with v0.1's Worker. The API then
  needs CORS for `https://itinerarywatch.com`, allowing the `Authorization` header (S23).

**What Terry does, at the keyboard,** for each user:

1. Accepts the invitation from its email, on the Account Portal, with a password or Google, and
   is sent on to the demo page by the Account Portal's fallback.
2. Opens the demo page and signs in with Clerk's form, if not signed in already; with Google,
   Google's own page in between.
3. Presses **Log in**, and sees his user and its UUID.
4. Makes a watch with a title and a search URL, changes it, lists it and removes it, each with
   one form; for the 404, pastes the other user's watch id into **Read a watch**.
5. Signs out, and repeats as the other user.

**Its cost:**

| | A1, served by the API | A2, served by Cloudflare |
| --- | --- | --- |
| Code | About 100 to 150 lines of HTML and JavaScript in one file, an estimate (inferred): two `<script>` tags, a fetch helper and eight small forms; one Rust route that returns it | The same file; a Worker's configuration; a deploy workflow |
| Language, D38 and D77 | JavaScript in the browser, which no earlier language in D38's order can do there: ClerkJS is JavaScript. **Needs an exception to D77**; TypeScript instead needs a compiler and npm for a file v0.8 throws away | The same, and Cloudflare's tooling, `wrangler`, is an npm package |
| Clerk secret key | None: the publishable key only | None |
| Short lifetime | Handled: `getToken()` before every call | Handled |
| Terry's set-up | The epic's list, plus the publishable key given to the architect and the Account Portal's sign-in and sign-up fallbacks set to the demo page (S41) | The same, with the page's address on `itinerarywatch.com`; a Cloudflare API token, as a GitHub secret; the Worker's route |
| Tested by agents | Not against Clerk: no agent MAY sign in (the epic's rules). Terry's first sign-in in T05 is its first run | The same |
| v0.8 keeps | The API's verification and `azp` list; the knowledge of Clerk's calls. **The page and its route are removed** | The hosting, the workflow and the token; the page is replaced by the Svelte app |

### Option B: Clerk's Account Portal, and a token copied into `curl`

**What it is.** Terry signs in on the Account Portal, takes the token out of the browser, from
the `__session` cookie in the developer tools or by `Clerk.session.getToken()` in the console,
and pastes it into `curl` for each call.

**What the documentation says.** The Account Portal is Clerk's hosted page, which returns the
user to the application once signed in (S24). **No page read says that the Account Portal's own
pages expose `window.Clerk`, or set a `__session` cookie on `accounts.itinerarywatch.com`**: the
`__session` cookie is set "on your app's domain" by the app's own SDK (S3), and ItineraryWatch has
no app page in v0.7. **So option B, as stated, has no documented place to copy a token from**;
any page that does is option A without its forms.

**Its cost.** No code at all, and no D77 exception. **But each token lives 60 seconds** (S3):
every call needs a fresh copy, from the developer tools, within a minute, which is eight or more
copies a user in the demo. **Each copy shows a session token on screen and puts it in the
shell's history**, against the epic's rule that no session token MAY be shown. v0.8 keeps
nothing of it. **The researcher drops it** for both reasons; a JWT template with a longer
lifetime (S8) would ease the first but not the second, and would be a second kind of token for
the API to accept.

### Option C: a Rust command-line client

**What Clerk offers a command line.** Clerk is an OAuth 2.0 and OpenID Connect provider for
applications registered on the Dashboard's **OAuth applications** page (documented, S14, S29):

- **Grants:** the authorization code grant with PKCE (`S256` only), for a public client with no
  client secret and a loopback redirect such as `http://127.0.0.1/callback` (S14, S30); the
  device authorization grant (RFC 8628), where the user approves a code on a page the Account
  Portal hosts, enabled per application (S29); and refresh tokens.
- **What the client gets:** an access token, a JWT by default for an application made since
  2026-01-08 and signed by the instance's key, so verifiable without a network call (S31, S32);
  a refresh token; and, with the `openid` scope, an ID token whose `aud` is the client's id and
  which can carry `email` and `email_verified` (S14, S33). **Access and ID tokens last one day;
  refresh tokens ten years** (S14).
- **No Clerk secret key is needed** by a public client at run time (S30).

**Why it does not fit v0.7's design.** **What it gets is not a session token**: an OAuth access
token is a different JWT, with scopes and no `sid` or `azp` (inferred from S14, S31), and its full
list of claims is not settled by the pages read. **The API would have to accept a second kind of
token**, tell the two apart, and find the address in it; the email custom claim is a session
token's (S7), and an access token's `email` is not confirmed (not settled). Clerk's overview of
OAuth also says that using OAuth as "a full user registration and sign-in/out mechanism" is "not
currently supported by Clerk" (S34), and the access token's one-day life is far longer than a
session token's minute. **The other routes a command line could take are ruled out**: sign-in
tokens are made by the Backend API (S25), with its secret key (inferred); Clerk's own CLI sets up
and manages a developer's Clerk application, and its one route to a user's session,
`clerk impersonate`, mints a sign-in link as that user from the developer's own Clerk account
(S35), which no agent holds and which is impersonation, not the user's own sign-in; and driving
the Frontend API as a native client,
the route Clerk's mobile SDKs take (S36), would sign in by password only, since Google's sign-in
needs a browser and a redirect, and would follow an interface Clerk documents for its own SDKs.

**Its cost.** A Rust binary, which fits D38 best: an OAuth client, a loopback listener or a
device-code poll, a token store and a client for each route, more than one story's three hours
with the API's second token kind. Terry registers an OAuth application, approves a consent
screen and, in a terminal, runs each command. v0.8's web app uses session tokens, so it keeps
nothing but the command line itself, if a later epic wants one. **The same client in Python**,
D38's next language after Go, meets every point above unchanged, since the obstacle is the kind
of token Clerk gives a command line, not the language. **The researcher drops it for v0.7.**

### Option D: a thin part of v0.8's Svelte app, brought forward

**What it is.** A Svelte app in TypeScript (D13), built with Vite, with Clerk's JavaScript SDK
from npm (S26), served by Cloudflare's Workers static assets at `itinerarywatch.com` (D40), with
one page that signs in and drives the routes.

**What the documentation says.** **Clerk has no official Svelte SDK**: its documentation lists
Svelte under "community-maintained SDKs", pointing to a SvelteKit adapter on GitHub (S37). A
Svelte app would use Clerk's own JavaScript SDK, whose npm route needs a bundler such as Vite
(S26), or that community adapter, which is its own decision.

**Its cost.** It is A2 with v0.8's stack: TypeScript, which D38 and D13 allow for the frontend;
an npm project of its own (D77's third point); Svelte's and Vite's set-up; the Cloudflare
hosting, workflow and token; and CORS on the API. **It pulls v0.8's design calls into v0.7**:
the app's structure, its routing, its look, and the choice between ClerkJS and a community
adapter. It is more than one story's three hours (inferred). What Terry does at the keyboard is
A's. **v0.8 keeps all of it**, which is its one advantage over A.

### The options side by side

| | A1: page served by the API | A2: page on Cloudflare | B: copied token | C: Rust CLI | D: Svelte, early |
| --- | --- | --- | --- | --- | --- |
| Works with password and Google | Yes | Yes | Not documented | Password and Google through a browser; not a session token | Yes |
| Language | JavaScript, one file | JavaScript, one file | None | Rust | TypeScript, Svelte |
| Needs a decision on D77 or D38 | Yes, D77 | Yes, D77 | No | No | No: D13 and D38 allow it |
| Clerk secret key | None | None | None | None | None |
| 60-second token | Handled by ClerkJS | Handled by ClerkJS | A copy a call | One-day access token | Handled by ClerkJS |
| Token shown to Terry | Never | Never | Every call | No, if the CLI stores it | Never |
| New infrastructure | One route | Worker, workflow, token, CORS | None | OAuth application | Worker, workflow, token, CORS |
| API changes | One HTML route | CORS | None | A second token kind | CORS |
| v0.8 keeps | The verifier; not the page | The hosting; not the page | Nothing | A CLI, if wanted | Everything |

## 6. Recommendation

**The researcher recommends option A1**: one static HTML page with a short inline script, served
by the API function at `https://api.itinerarywatch.com`, that loads ClerkJS from the Frontend API,
signs in with Clerk's form, and calls the API on the same origin with `getToken()` before each
call. **Why:**

- **It is the smallest thing that works with a production instance** (S11, S12): a page on a
  subdomain of `itinerarywatch.com`, with nothing deployed that E0.7-T04-S02 does not deploy
  already, no CORS and no Cloudflare token.
- **It meets the epic's rules without strain**: no Clerk secret key, and no token ever shown,
  copied or typed, since ClerkJS refreshes it and the page sends it.
- **It exercises the API exactly as v0.8's web app will**: a session token from ClerkJS in a
  browser, in the `Authorization` header, with `azp` set to the page's origin, so T02's verifier
  is the one v0.8 uses, with one more origin in its list.
- **Its throwaway part is about 100 to 150 lines** (an estimate), removed when v0.8's app ships.

**Option A2 is the runner-up**, if Terry would rather start v0.8's Cloudflare hosting now: it
costs a Worker, a workflow, a Cloudflare token and CORS, and v0.8 keeps them.

**What the recommendation needs from Terry:**

1. **An exception to D77**: JavaScript, with no npm package and no build, in one demo page,
   for v0.7 only, removed when v0.8's app replaces it. TypeScript is the alternative D38 points
   to, at the cost of a compiler and an npm project for a file that is thrown away; **which of
   the two is Terry's call.**
2. **The publishable key in the page**, the key Clerk gives for the frontend (S27), as
   configuration like the issuer and the PEM key.
3. **The Account Portal's sign-in and sign-up fallbacks set to the demo page**, on the Dashboard's
   **Account Portal** page, **Redirects** tab (S41), so that an invited user who accepts lands on
   it; a step for "What Terry provides" before E0.7-T04-S02.

**What it needs from the architect**, within D42:

- **A route that returns HTML, not JSON**, on the API, unauthenticated, sent with
  `Cache-Control: private, no-store` and a Content-Security-Policy. Whether it is `/` or `/demo`,
  and whether it goes in E0.7-T02-S01 or a story of its own, is the architect's call. **Clerk's
  own list of what its components need** (documented, S40): `script-src` the Frontend API,
  `https://challenges.cloudflare.com` and `https://*.protect.clerk.com`; `connect-src` the
  Frontend API and `https://*.protect.clerk.com:*`; `img-src` `https://img.clerk.com`;
  `style-src` `'unsafe-inline'`, since Clerk injects its styles at run time; `frame-src`
  `https://challenges.cloudflare.com` and `https://*.protect.clerk.com`; and `worker-src`
  `'self'` and `blob:`. The page's own inline script needs its hash in `script-src`, or the
  script served by a route of its own and `'self'` (inferred); `connect-src` also needs `'self'`
  for the API's own routes.
- **The authorized parties for v0.7**: `https://api.itinerarywatch.com`.
- **The API MUST read the token from the `Authorization` header only, never from the
  `__session` cookie**, which ClerkJS sets on the page's origin and the browser sends with every
  same-origin request (S3); reading the header only keeps the API free of cross-site request
  forgery (inferred).

## Bearing on the epic's design

- **The function verifying the token itself, by a public key held as configuration**: Clerk's own
  SDK does exactly this as "networkless" verification (S5, S6). It needs the PEM key, the issuer
  and the authorized parties as configuration, and **a rotation of Clerk's key means replacing
  the PEM key and deploying**; a rotation also signs every user out (S3), so it is rare.
- **No Clerk secret key in the API**: confirmed possible. Only the Backend API's JWKS endpoint
  and Backend API calls need the secret key (S2, S5), and the design uses neither.
- **The address from a claim**: confirmed possible (S7). The function SHOULD refuse a login whose
  token has no address, and the claim MUST be set before the API is first used.
- **Clerk's user id only in `IDENTITY#clerk|<id>`**: `sub` carries it on every token (S1), so it
  is in every request the function receives. **Logs and errors MUST NOT print `sub`**, or the
  token, or the email claim; the rule is the epic's, and this is where it will be tested.
  `sid` is the session's id, not the user's, and is not needed.
- **Production on `itinerarywatch.com`, with no development instance**: a production instance
  rejects `localhost` (S11), so **nothing that signs in can be tried before the deploy**, and no
  agent may sign in. **The first sign-in is Terry's, after E0.7-T04-S02's deploy.** T02's tests
  MUST cover the verifier with tokens signed by a test key, as the epic plans, and the
  walk-through SHOULD have Terry sign in once, alone, before the demo proper.
- **Invitation-only sign-up with password and Google**: Clerk's **Invite-only** access mode
  (`restricted`) makes sign-up possible only through an invitation's link (S38); an invitation
  expires after a month and verifies the address when it is accepted (S17). **Whether the second
  user can sign up with Google straight from the invitation's link is not settled** (below). A
  user who signs up with a password and later signs in with Google at the same verified address
  is linked to the same account (S18), which is a fallback that keeps one Clerk user, and one
  `sub`, for that person.
- **Google in production** needs Terry's own OAuth client, since Clerk's shared credentials are
  for development only (S12), as D104 already says.

**The later stories the recommendation, if Terry approves it, would change** (inferred; each is
the architect's to rewrite):

- **E0.7-T02-S01, the API's sign-in**: the token read from the `Authorization` header only; the
  authorized parties as configuration; the HTML route with its Content-Security-Policy, unless it
  is a story of its own; and the function's tests over a token with no `azp`, a wrong `azp` and a
  wrong `iss`.
- **E0.7-T04-S02, the API on AWS**: the publishable key and the authorized parties as context,
  beside the issuer and the PEM key; and "What Terry provides" before it gains the publishable key
  and the Account Portal's fallbacks.
- **E0.7-T05-S01, the demo**: Terry's steps run through the demo page, and the record says which
  page and route were used, with no token, Clerk id or address in it.

## 7. The admin claim from public metadata

**E0.9-T01-S03, 2026-12-06** (D147, 1, and [the v0.9 epic](../epics/v0.9.md)'s design calls):
a user is an admin when their Clerk user's public metadata is `{"admin": true}`, and the session
token carries it as the claim `admin`, beside D106's `email`. This section confirms the shortcode
from Clerk's documentation, as the epic requires before the claim is built.

**The shortcode is `{{user.public_metadata.admin}}`** (documented, S8, re-read on 2026-12-06).
The page's table of user shortcodes lists `{{user.public_metadata}}`, of type `object`, as "The
user's public metadata. Supports dot notation.", and its section "Metadata in shortcodes" says:
"To keep your tokens lean, you can use the dot notation to access nested fields of the metadata
object." Clerk's own example, for public metadata holding `interests` and `addresses`, is this
template:

```json
{
  "likes_to_do": "{{user.public_metadata.interests}}",
  "shipping_address": "{{user.public_metadata.addresses.Home}}"
}
```

The page shows it generating `"likes_to_do": ["hiking", "knitting"]`, an array, and
`"shipping_address"` as the address's string. **A shortcode keeps its value's JSON type**: "Even
though shortcodes are string values, their type in the generated token depends on the original
type", and "`{{user.public_metadata}}` will be substituted for a JSON object, not a string" (S8).
So the claims Terry sets on the Dashboard's **Sessions** page, under **Customize session token**,
the admin claim beside the email claim (section 3), are these:

```json
{
  "email": "{{user.primary_email_address}}",
  "admin": "{{user.public_metadata.admin}}"
}
```

**A user whose public metadata is `{"admin": true}` gets the JSON boolean `true`** (inferred
from the two documented rules: dot notation, and the original type kept). The value MUST NOT be
interpolated inside a longer string, since "Interpolated shortcodes will always result to string
values" (S8).

**When the field is absent: not settled.** The page shows a shortcode whose value the user lacks
becoming `null`, as `"phone": null` for `{{user.primary_phone_number}}` and `"surname": null` for
`{{user.last_name}}` (its user evidently has none), and an unknown shortcode,
`{{user.i_dont_exist}}`, left in the token as its own text (S8). **It does not say what a
dot-notation path into the metadata gives when the metadata lacks that field**: `null`, the claim
left out, or the shortcode's text are each consistent with what it does say. Clerk's role-based
access guide puts the whole object in the token, `"metadata": "{{user.public_metadata}}"`, and does
not say either (S42). **The API does not depend on it**: only the JSON value `true` makes an admin,
and a missing claim, `null`, `false`, a string (the shortcode's own text included) or any other
value makes a caller not an admin and refuses no token (the epic's design call). Conditional
expressions are documented as an alternative: the page's own example is
`"{{user.public_metadata.age || user.unsafe_metadata.age || 30 }}"`, and its result is "that of
the first operand that does not evaluate to `null` or `false`", or the last operand when every one
does (S8). Applied here, which the page does not show, `"{{user.public_metadata.admin || false}}"`
would give `false` when the field is absent; it is not needed, and is Terry's to choose when he
adds the claim (E0.9-T04-S01).

**A claim follows a change of the metadata within about a minute**: "a claim can be up to a
minute out of date after the underlying data changes" (documented, S7, quoted in section 3). So
an admin marked or unmarked in the Dashboard reaches the API on a later token, and reaches the user
item and the `ADMINS` item on the next `POST /login` (inferred; `docs/history-table.md`).

## What the documentation did not settle

- **Whether Clerk's Frontend API serves `/.well-known/openid-configuration`**, which API Gateway's
  authorizer needs. Clerk's blog shows the authorizer working with the Frontend API URL as its
  issuer (S16); the documentation pages read name only `oauth-authorization-server` and
  `jwks.json`. It matters only if the authorizer is chosen.
- **The values `sts` takes** besides `pending`, and so whether to refuse any other.
- **Whether a primary email address can be unverified**, and whether `{{user.email_verified}}`
  refers to the primary address.
- **That a Clerk user id never changes**: implied by everything read, stated by nothing read.
- **Whether an invited user can sign up with Google from the invitation's link** in Invite-only
  mode. Clerk's pages say the link opens the Account Portal's sign-up page (S17); none says
  which sign-up methods that page offers an invited user. The fallback above avoids it.
- **The full claims of an OAuth access token**, which matters only for option C.
- **Whether Clerk's OAuth applications are on the free plan**, which matters only for option C.
- **What `{{user.public_metadata.admin}}` gives when the metadata has no `admin` field**
  (section 7): `null`, the claim left out, or the shortcode's text. The API treats each as not an
  admin.

## Sources

Every page was read on 2026-12-02, except that S8 was read again and S42 read on 2026-12-06 for
section 7. Clerk's documentation moves pages; the URL given is the one read.

| | Page | URL |
| --- | --- | --- |
| S1 | Clerk, "Session tokens" | <https://clerk.com/docs/guides/sessions/session-tokens> |
| S2 | Clerk, "Manual JWT verification" | <https://clerk.com/docs/guides/sessions/manual-jwt-verification> |
| S3 | Clerk, "How Clerk works" | <https://clerk.com/docs/guides/how-clerk-works/overview> |
| S4 | Clerk, "Authentication for Serverless and Edge Deployments" (article) | <https://clerk.com/articles/authentication-for-serverless-and-edge-deployments> |
| S5 | Clerk, "authenticateRequest()" | <https://clerk.com/docs/reference/backend/authenticate-request> |
| S6 | Clerk, "verifyToken()" | <https://clerk.com/docs/reference/backend/verify-token> |
| S7 | Clerk, "Customize your session token" | <https://clerk.com/docs/guides/sessions/customize-session-tokens> |
| S8 | Clerk, "JWT templates" | <https://clerk.com/docs/guides/sessions/jwt-templates> |
| S9 | AWS, "Control access to HTTP APIs with JWT authorizers in API Gateway" | <https://docs.aws.amazon.com/apigateway/latest/developerguide/http-api-jwt-authorizer.html> |
| S10 | AWS, API Gateway V2 API Reference, "Authorizer" (`JWTConfiguration`) | <https://docs.aws.amazon.com/apigatewayv2/latest/api-reference/apis-apiid-authorizers-authorizerid.html> |
| S11 | Clerk, "Using production keys in local development" | <https://clerk.com/docs/guides/development/troubleshooting/using-production-keys-in-development> |
| S12 | Clerk, "Deploy your Clerk app to production" | <https://clerk.com/docs/guides/development/deployment/production> |
| S13 | Clerk, JavaScript SDK, "Session object" (`getToken()`) | <https://clerk.com/docs/js-frontend/reference/objects/session.md> |
| S14 | Clerk, "How Clerk implements OAuth" | <https://clerk.com/docs/guides/configure/auth-strategies/oauth/how-clerk-implements-oauth> |
| S15 | Clerk, "Plan your migration" (seen in search results, on `external_id`) | <https://clerk.com/docs/guides/development/migrating/plan-your-migration> |
| S16 | Clerk blog, "How to secure API Gateway using JWT and Lambda Authorizers with Clerk" | <https://clerk.com/blog/how-to-secure-api-gateway-using-jwt-and-lambda-authorizers-with-clerk> |
| S17 | Clerk, "Invite users to your application" | <https://clerk.com/docs/guides/users/inviting> |
| S18 | Clerk, "Account linking for OAuth" | <https://clerk.com/docs/authentication/social-connections/account-linking> |
| S19 | AWS, "Control access to REST APIs using JWT authorizers" | <https://docs.aws.amazon.com/apigateway/latest/developerguide/rest-api-jwt-authorizer.html> |
| S20 | AWS, "Signing keys and troubleshooting JWT authorizers" | <https://docs.aws.amazon.com/apigateway/latest/developerguide/rest-api-jwt-authorizer-keys.html> |
| S21 | Clerk's SDK, pull request 978, "Propagate audience option to verifyToken" (2023) | <https://github.com/clerk/javascript/pull/978> |
| S22 | Clerk, "Use OAuth for Single Sign-On (SSO)" | <https://clerk.com/docs/guides/configure/auth-strategies/oauth/single-sign-on> |
| S23 | AWS, "Configure CORS for HTTP APIs in API Gateway" | <https://docs.aws.amazon.com/apigateway/latest/developerguide/http-api-cors.html> |
| S24 | Clerk, "Account Portal: getting started" | <https://clerk.com/docs/guides/account-portal/getting-started> |
| S25 | Clerk, "createSignInToken()" (seen in search results) | <https://clerk.com/docs/reference/backend/sign-in-tokens/create-sign-in-token> |
| S26 | Clerk, "JavaScript Quickstart" | <https://clerk.com/docs/js-frontend/getting-started/quickstart> |
| S27 | Clerk, "Clerk environment variables" | <https://clerk.com/docs/guides/development/clerk-environment-variables> |
| S28 | Clerk, "Making authenticated requests" | <https://clerk.com/docs/guides/development/making-requests> |
| S29 | Clerk, "Use OAuth Device Authorization Grant" | <https://clerk.com/docs/guides/configure/auth-strategies/oauth/device-authorization-grant> |
| S30 | Clerk blog, "Adding Clerk auth to your CLI" | <https://clerk.com/blog/adding-clerk-auth-to-your-cli> |
| S31 | Clerk changelog, "JWT format support for OAuth access tokens" (2026-01-08) | <https://clerk.com/changelog/2026-01-08-jwt-oauth-access-tokens> |
| S32 | Clerk, "Token formats" | <https://clerk.com/docs/guides/development/machine-auth/token-formats> |
| S33 | Clerk, "Use OAuth for Single Sign-On (SSO)", older path | <https://clerk.com/docs/advanced-usage/clerk-idp> |
| S34 | Clerk, "OAuth and OIDC overview" | <https://clerk.com/docs/guides/configure/auth-strategies/oauth/overview> |
| S35 | Clerk, "Clerk CLI" | <https://clerk.com/docs/cli> |
| S36 | Clerk, "Making authenticated requests" and "Frontend API errors" (seen in search results, on native clients) | <https://clerk.com/docs/guides/development/errors/frontend-api> |
| S37 | Clerk, "Welcome to Clerk Docs" (community-maintained SDKs) | <https://clerk.com/docs> |
| S38 | Clerk, "Restricting access" | <https://clerk.com/docs/guides/secure/restricting-access> |
| S39 | AWS, "Create a JWT authorizer for a REST API" (additional claims; read by the reviewer) | <https://docs.aws.amazon.com/apigateway/latest/developerguide/rest-api-jwt-authorizer-create.html> |
| S40 | Clerk, "Configure Clerk Content-Security-Policy headers" (read by the reviewer) | <https://clerk.com/docs/guides/secure/best-practices/csp-headers> |
| S41 | Clerk, "Linking to Account Portal pages" (read by the reviewer) | <https://clerk.com/docs/guides/account-portal/direct-links> |
| S42 | Clerk, "Implement basic Role Based Access Control (RBAC) with metadata" (read 2026-12-06) | <https://clerk.com/docs/guides/secure/basic-rbac> |
