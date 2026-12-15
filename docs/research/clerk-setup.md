# What an owner's own Clerk credential can set up

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the architect's research for epic v0.10 (D161, D165), read on 2026-12-13 from about
3:40pm to 3:50pm EST by a subagent of the architect's, and its load-bearing claims checked again by
the architect against the same copies the same afternoon. **No Clerk account, key, sign-in or
token was used, no request was made to any Clerk API, and Clerk's CLI and MCP server were neither
installed nor run** (D116). Every fact comes from a public page or a public repository listed under
[Sources](#sources): Clerk's documentation, pricing page and changelog, the CLI's repository
(`clerk/cli` at `6bb1add`, 2026-12-12, CLI 4.7.1), Clerk's OpenAPI specifications
(`clerk/openapi-specs` at `b6cf4ee`, 2026-12-04) and one file of Clerk's JavaScript SDK
(`packages/shared/src/keys.ts` at `7a3fcf5`). It makes no design call; the epic does.

**Marking.** **Documented** means a source says it, named as (S*n*). **Inferred** means reasoned
from the sources, and MAY be wrong. **Not documented** means the sources read do not say, and it
is listed under [What the documentation does not settle](#what-the-documentation-does-not-settle).

[`docs/research/clerk.md`](clerk.md) is the earlier research, on the session token, verifying it,
and the admin claim; this note is only about setting an instance up.

## The short answer

- **Eight of the nine Clerk steps of [`docs/setup-by-hand.md`](../setup-by-hand.md) section 5, 8.6
  and 9.10 can be done without Clerk's dashboard**, through Clerk's Platform API, which its CLI and
  its remote MCP server both call (S1, S3, S6). **The one that cannot, as documented, is the Account
  Portal's three redirect fallbacks** (S8, S3).
- **The command would need one credential of the owner's**: the token `clerk auth login` keeps in
  the operating system's keyring after a sign-in in the browser, or a Platform API key, `ak_` and
  the rest (S3, S4). **Signing in is a hand step**, as `gh auth login` is.
- **Three of the instance's four Clerk values need no credential at all**: the Frontend API URL is
  the `clerk` CNAME's, the publishable key is derived from it by Clerk's own documented rule, and
  the public key is served at the Frontend API's JWKS address (S9, S10, S11).
- **The production instance's DNS records can be read by API, with a flag saying which are safe to
  create**, and its DNS, certificate and mail status can be polled (S1). So a command can write
  Clerk's records into Cloudflare itself, which removes failure 6 of v0.9's walk.
- **One invitation can make the first admin**: an invitation MAY carry public metadata, which Clerk
  copies onto the user at sign-up (S2), so `{"admin": true}` is set before the first sign-in, which
  removes failure 8.
- **The caveat: Clerk's Platform API specification says it is in private beta**, with a request
  form for access (S1, S5). The CLI and the MCP server are documented for everyone and call it with
  the sign-in's token; **whether that route needs beta access is not documented** (inferred: it
  does not).

## The steps, one by one

**PAPI** is the Platform API, `https://api.clerk.com/v1`, with a bearer token (S1). **BAPI** is the
Backend API, with an instance's secret key (S2).

| Step | By API? | How | Credential | Plan |
| --- | --- | --- | --- | --- |
| 1. Make the application | Yes (S1, S3, S6) | PAPI `POST /platform/applications`, with `name`, `domain` and `environment_types`; or `clerk apps create <name>`; or the MCP tool `create_application` | PAPI | Hobby has unlimited applications (S12) |
| 2. The production instance, its domain, DNS and certificates | Yes (S1, S3, S7) | PAPI `POST /platform/applications/{app}/instances` with `domain`, its clone source optional; the records from `GET .../domains` (`dns_targets`); a recheck with `POST .../domains/{d}/dns_check`; the status from `GET .../domains/{d}/status`. Or `clerk deploy --domain <domain>`, which clones the development instance, then `clerk deploy status --wait` | PAPI | A custom domain is in Hobby (S12) |
| 3. Email and password sign-in | Yes, its fields not documented (S13, S3) | PAPI `PATCH /platform/applications/{app}/instances/{instance}/config`, or `clerk config patch --instance prod`; the keys `auth_email` and `auth_password`, whose fields only `clerk config schema` gives | PAPI | Basic features |
| 4. Invite-only | Yes (S14, S1) | The same config PATCH, the sign-up mode `restricted`. **Its key's name differs**: the documentation names `sign_up_mode`, and the CLI's tests send `sign_up: {mode: "restricted"}` (S4) | PAPI | See [Invite-only on Hobby](#invite-only-on-hobby) |
| 5. The session token's claims | Yes, documented exactly (S15) | `clerk config patch --json '{"session":{"claims":{...}}}'`, or the same PAPI PATCH | PAPI | Custom session tokens are in Hobby (S12) |
| 6. The Account Portal's redirect fallbacks | **Not documented** (S8, S3) | The dashboard's Account Portal, Redirects tab, only. Neither API specification has the fields to set them, and the CLI's FAQ names Account Portal customization as dashboard-only | None | |
| 7. The four values | Yes, or derived (S1, S9, S10, S11) | PAPI `GET /platform/applications/{app}` gives each instance's `publishable_key`, and the domain its `frontend_api_url`; or derived with no credential, below | PAPI, or none | |
| 8. Invite the first admin | Yes, in one call (S2) | BAPI `POST /v1/invitations` with `email_address`, `public_metadata` `{"admin": true}`, **and no `redirect_url`**: with one, "you must handle the sign-up flow in your code for that page"; without it, the link opens the Account Portal's sign-up page (S21, D204); through the CLI, `clerk api /invitations --app <app> --instance prod`, which fetches the instance's secret key itself | The production secret key, which the CLI holds and the command never sees | 100 invitations an hour (S16) |
| 9. Delete the application | Yes (S1, S4) | PAPI `DELETE /platform/applications/{app}`, or `clerk api --platform /v1/platform/applications/{app} -X DELETE`; there is no `clerk apps delete` and no MCP tool for it | PAPI | |

## Clerk's CLI

- **It is the npm package `clerk`**, 4.7.1, published 2026-12-11, open source, and not marked beta
  (S17, S4). It installs with `npm i -g clerk`, Homebrew, Clerk's install script or `npx clerk`
  (S3).
- **`clerk auth login` signs in through the browser** (OAuth with PKCE), and can take a pasted
  redirect address where no browser opens (S4). **It keeps the token in the operating system's
  keyring**, service `clerk-cli`, and falls back to a `credentials` file with mode 600 when there is
  none. **`CLERK_PLATFORM_API_KEY` overrides the sign-in** (S4).
- **Its commands that bear on setup**: `apps list` and `apps create`; `deploy` and `deploy status`;
  `config pull`, `schema`, `patch` and `put`, with `--instance prod` and `--dry-run`; `env pull
  --instance prod --print`, which prints the keys, the secret one included; `users`; and `api`,
  which reaches any BAPI or PAPI path (S3, S4).
- **`clerk deploy` makes the production instance by cloning the development one**, prints the
  CNAMEs and can write them as a BIND zone file, and waits on DNS, the certificates and mail; with
  `--mode agent` it answers JSON with the records still pending and its next action (S4, S7).
  Cloning does not copy SSO connections, integrations, paths or users (S18).
- **It sends telemetry by default**: the workspace's, application's and instance's ids. Setting
  `CLERK_TELEMETRY_DISABLED=1` stops it (S4).

## Clerk's MCP servers

- **The current one is remote, `https://mcp.clerk.com/mcp`**, signed in with the owner's Clerk
  account by OAuth, limited to the workspaces chosen and the owner's role in them (S6).
  - **Its tools that change an instance**: `create_application`, `update_application`,
    `create_production_instance`, `patch_instance_config` and `put_instance_config`, `create_user`,
    `update_user`, `update_user_metadata`, `create_redirect_url` and `check_domain_dns`, among
    others; it reads with `list_domains`, `get_domain_status` and `get_instance_config` (S6).
  - **It has no tool that deletes an application or makes an invitation** (S6).
  - **It redacts secrets when it reads a configuration**, and gives a secret key only encrypted to a
    key the caller supplies (S6).
- **An older local server, `@clerk/clerk-mcp`, wraps the BAPI with an instance's secret key** and
  can make invitations (S19). It was last published in 2025-05.
- **Inferred: the MCP server is a way for an agent to do these steps with the owner's sign-in, not
  something a command needs.** Every tool it offers for setup has a CLI or PAPI equivalent above.

## Values derived with no credential

- **The Frontend API URL is `https://clerk.` and the domain** for a production instance on its own
  domain with no proxy, as Clerk's own example has it (S11); the PAPI domain's `frontend_api_url`
  is the authoritative value (S1).
- **The publishable key is `pk_live_` and the base64 of the Frontend API's host followed by `$`**,
  documented (S9), and exactly what Clerk's SDK computes in `buildPublishableKey`, with the base64's
  `=` padding removed (S10).
- **The public key is served at the Frontend API URL followed by `/.well-known/jwks.json`**, which
  Clerk recommends since it "always serves your instance's current public key" (S11). Turning its
  one JWK into the PEM that `clerkPublicKey` holds is a standard conversion. **Inferred**: that this
  key is the dashboard's "JWT public key"; the command SHOULD check the two agree on the first walk.
  **Its size varies**, some keys being 3072-bit (S11), so the API's check MUST NOT assume 2048.

## The DNS records and the status, by API

- **`dns_targets`** lists each record Clerk asks for: its host, value, type (`CNAME` or `TXT`),
  whether it is required, and an `automation_disposition` of `already_satisfied`,
  `safe_to_create` or `manual_resolution_required` (S1). `cname_targets` is the older field.
- **For `_dmarc`, the specification says to fetch again before writing**, "create only on
  safe_to_create and never replace an existing policy" (S1).
- **`POST /platform/domain_intents` gives the records before the instance exists** (S1).
- **`GET .../domains/{d}/status`** gives each record's DNS state, the certificates' state
  (`complete`, `in_process`, `not_started`, `failed` or `incomplete`), mail's and the proxy's (S1).
  `dns_check` answers 409 while a check runs or one ran recently.
- **Every record MUST be DNS only in Cloudflare**, never proxied (S18).

## Invite-only on Hobby

**Not stated anywhere read.** The pricing page has no row for it; it gives Waitlist as on Hobby, and
Blocklist as not (S12). On the restricting-access page, Allowlist and Blocklist each say they need
a paid plan for production, and Invite-only says nothing of a plan (S14); its changelog entry of
2024-09-30 neither (S20). **Inferred: Invite-only is on Hobby.** The config PATCH MAY answer 402
for a setting the plan lacks (S1), so a command would fail loudly rather than leave sign-up open.

## Other findings

- **A Platform API key's scopes exist**, such as `applications:manage`, `users:manage`,
  `users:delete` and `jwt_templates:manage`, reported by `GET /platform/me` (S1); **how to make
  one, or limit its scopes, is not documented**.
- **The secret key can be read by API**: PAPI's `include_secret_keys=true`, and `clerk env pull
  --print` (S1, S3). ItineraryWatch uses none at run time, and a command SHOULD NOT read it: `clerk
  api` uses it for the invitation without handing it on (S4).
- **BAPI's `PATCH /instance/restrictions` does not hold the sign-up mode**; the session's claims,
  the sign-up mode and the sign-in methods live in PAPI's config document (S2, S1).
- **Rate limits**: BAPI's production instances 2,000 requests a 10 seconds, invitations 100 an hour,
  a user's metadata 10 a 10 seconds; the Platform API's are not documented (S16).

## What stays by hand

- **Signing in to Clerk once**, `clerk auth login` in the browser, as for `gh` and `aws`.
- **The Account Portal's three redirect fallbacks**, unless `clerk config schema` shows a field for
  them. **The fallback after sign-up is needed for the first admin's invitation**: it carries no
  `redirect_url`, since the page one names must handle the sign-up itself and the web app has no
  sign-up, so its link opens the Account Portal's sign-up page (S21,
  <https://clerk.com/docs/guides/users/inviting>), and the fallback brings the user to the web app
  from there (D204). **This corrects this note's earlier inference**, that the invitation's
  `redirect_url` made the fallback unneeded, which v0.10's walk proved wrong on 2026-12-15. The web
  app sends its own redirect on every sign-in; the logo click uses its own fallback.
- **Possibly the dashboard's "Deploy certificates"**, if Clerk's certificates do not start on their
  own once DNS verifies: no API for it is documented, and the CLI only waits on the status.

## What the documentation does not settle

**Each is for Terry to prove on his own computer, with his own sign-in, before a story depends on
it.** `clerk config schema --instance prod` needs no change and prints no secret, so its output
MAY be pasted to the architect.

1. **Whether the Platform API, through `clerk auth login`'s token, works without the private beta's
   access.** **Settled in part** by Terry's schema ([What Terry's schema settled](#what-terrys-schema-settled),
   D180): the CLI's config commands read the production instance with the sign-in's token alone.
   Whether `config patch` and `clerk api --platform` do too stays for the walk.
2. **The fields under `auth_email` and `auth_password`, and the sign-up mode's key** (`sign_up_mode`
   or `sign_up.mode`). **Settled** by Terry's schema (D180): `auth_access_control.sign_up_mode`,
   and the fields [What Terry's schema settled](#what-terrys-schema-settled) lists.
3. **Whether the redirect fallbacks are in the config document.** **Settled** by Terry's schema
   (D180): they are not, so they stay the owner's step in the dashboard.
4. **Whether Invite-only is on Hobby.** Open, for the walk.
5. **How a Platform API key is made and scoped**, if the sign-in's token is not used. Open, for
   the walk.
6. **The Platform API's rate limits**, and an API for "Deploy certificates". Open, for the walk.

## What Terry's schema settled

**On 2026-12-13 Terry ran `clerk config schema --app <his application> --instance prod` with the
CLI 4.7.1** (through `npx --yes clerk@4.7.1`, signed in with `clerk auth login`), and gave the
architect its output (D180): Clerk's JSON schema `https://clerk.com/schemas/platform-config/2025-01-01`,
166,310 bytes, 53 top-level keys, holding no id, key or address of his. It settles points 2 and 3
above, and part of 1.

- **The sign-up mode is `auth_access_control.sign_up_mode`**, a string of `public` (the default),
  `restricted` or `waitlist`. **Invite-only is `restricted`** (S20).
- **`auth_email`** holds the booleans `used_for_sign_up`, `used_for_sign_in`, `required_for_sign_up`,
  `verify_at_sign_up` and `immutable`, and the arrays `sign_in_strategies` and
  `verification_strategies`, each of `email_code` or `email_link`.
- **`auth_password`** holds `enabled` and `required`, `min_length` (default 15) and `max_length`
  (default 72), the four `require_*` character rules, the HIBP and zxcvbn settings, and
  `device_trust.enabled`.
- **The Account Portal's redirect fallbacks are not in the config document.** `paths` holds only
  `home`, `sign_in`, `sign_up`, `after_sign_out_all`, `unauthorized_sign_in`, `oauth_consent` and
  `waitlist`, and nothing else in the schema names a redirect or a fallback. **They stay the
  owner's step in the dashboard** ("What stays by hand"), unless the walk shows that `paths.home`
  serves in their place.
- **The CLI read the production instance's schema with the sign-in's token alone** ("Pulling
  config schema from ItineraryWatch (production)"): the CLI's config commands reach the
  production instance without a Platform API key. Whether `config patch` does too is proved only
  by the walk.
- **The CLI needs the application named**: with no linked project it refuses with
  `{"error":{"code":"not_linked",...}}` and asks for `--app <app_id>` or `clerk link`. **The
  command MUST pass `--app`** from the application it made or found, and never link a folder.
  `npx` echoes the whole command line, `--app` included, in its `npm notice` lines.
- **Points 4, 5 and 6 stay open**, for the walk.

## Sources

| | Source | Where |
| --- | --- | --- |
| S1 | Clerk, Platform API OpenAPI specification, `platform/beta.yml` at `b6cf4ee` | <https://github.com/clerk/openapi-specs/blob/main/platform/beta.yml> |
| S2 | Clerk, Backend API OpenAPI specification, `bapi/2026-08-20.yml` at `b6cf4ee` | <https://github.com/clerk/openapi-specs/blob/main/bapi/2026-08-20.yml> |
| S3 | Clerk, "Clerk CLI" | <https://clerk.com/docs/cli> |
| S4 | Clerk, the CLI's repository at `6bb1add`: its README, `commands/*/README.md`, `lib/credential-store.ts`, `lib/plapi.ts` and tests | <https://github.com/clerk/cli> |
| S5 | Clerk, "Platform API" reference | <https://clerk.com/docs/reference/platform-api> |
| S6 | Clerk, "Clerk MCP server" | <https://clerk.com/docs/guides/ai/mcp/clerk-mcp-server> |
| S7 | Clerk changelog, "clerk deploy" (2026-06-10) | <https://clerk.com/changelog/2026-06-10-clerk-deploy> |
| S8 | Clerk, "Linking to Account Portal pages" | <https://clerk.com/docs/guides/account-portal/direct-links> |
| S9 | Clerk, "How Clerk works: overview" | <https://clerk.com/docs/guides/how-clerk-works/overview> |
| S10 | Clerk, JavaScript SDK, `packages/shared/src/keys.ts` at `7a3fcf5` | <https://github.com/clerk/javascript/blob/main/packages/shared/src/keys.ts> |
| S11 | Clerk, "Manual JWT verification" and "Managing environments" | <https://clerk.com/docs/guides/sessions/manual-jwt-verification>, <https://clerk.com/docs/guides/development/managing-environments> |
| S12 | Clerk, pricing | <https://clerk.com/pricing> |
| S13 | Clerk, "Sign-up and sign-in options" | <https://clerk.com/docs/guides/configure/auth-strategies/sign-up-sign-in-options> |
| S14 | Clerk, "Restricting access" | <https://clerk.com/docs/guides/secure/restricting-access> |
| S15 | Clerk, "Customize your session token" | <https://clerk.com/docs/guides/sessions/customize-session-tokens> |
| S16 | Clerk, "System limits" | <https://clerk.com/docs/guides/how-clerk-works/system-limits> |
| S17 | The npm registry, the package `clerk` | <https://www.npmjs.com/package/clerk> |
| S18 | Clerk, "Deploy to production" | <https://clerk.com/docs/guides/development/deployment/production> |
| S19 | The npm registry, the package `@clerk/clerk-mcp`, 0.0.13 | <https://www.npmjs.com/package/@clerk/clerk-mcp> |
| S20 | Clerk changelog, "Restricted sign-up mode" (2024-09-30) | <https://clerk.com/changelog/2024-09-30-restricted-sign-up-mode> |
| S21 | Clerk, "Invite users to your application", read 2026-12-15 | <https://clerk.com/docs/guides/users/inviting> |
