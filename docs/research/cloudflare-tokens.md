# Cloudflare: account-owned tokens and the new Workers permissions

RFC 2119 keywords; the capitals are load-bearing.

**What v0.11's probe showed on 2026-12-16** (D218 to D221), for E0.11-T01-S01. Terry ran every
command on their own computer that afternoon; no agent saw a token or an account id. Both of the
probe's tokens were deleted, and the owner's was then refused with HTTP 401.

## What was shown

| Question | Answer |
| --- | --- |
| A token holding only Account API Tokens, Edit, on the entire account | Can be made in the dashboard, with an expiry to the minute |
| `GET /accounts` with it | HTTP 200, exactly one account. **Cloudflare's reference names no permission this call takes**, so it is seen, not documented |
| `GET /accounts/{account_id}/tokens/verify` | HTTP 200, `active` |
| **Making a token with permissions it does not hold** | **Works**: HTTP 200 for Workers Admin and Account Settings Read on the account, and Zone Read, DNS Write and Workers Routes Write on every zone of it, by the nested resource form |
| Reading with the token so made | `GET /zones` and `GET /accounts/{account_id}/workers/scripts`: HTTP 200 each |
| Rolling it, `PUT /accounts/{account_id}/tokens/{token_id}/value` | HTTP 200; the old value refused 5 seconds later, HTTP 401, `1000 Invalid API Token`; the new one `active` |
| `GET /accounts/{account_id}/tokens` with `include_expired` | HTTP 200 with `true` and with `false`; the account held no expired token, so no difference was seen |
| `DELETE /accounts/{account_id}/tokens/{token_id}` | HTTP 200 |

**The permission list is not paged.** `GET /accounts/{account_id}/tokens/permission_groups`
answered all 441 groups at once, and asking for page 2 answered HTTP 200 with none that page 1
lacked. **A reader that asks for page after page until a short one MUST NOT be used on it**: it
would never end.

## The permission groups' names

| Kind | Names in the API | Scope |
| --- | --- | --- |
| The new Workers roles, at the product's scope | `Workers Metadata Read-Only`, `Workers Content Read-Only`, `Workers Editor`, `Workers Admin` | `com.cloudflare.api.account` |
| The same roles on one Worker | `Individual Workers` and the role's name | `com.cloudflare.edge.worker.script` |
| Legacy Workers | `Workers Scripts Read`, `Workers Scripts Write`, `Workers Tail Read`, and the `Workers CI` and `Workers Observability` groups | `com.cloudflare.api.account` |
| Other account groups | `Account API Tokens Read`, `Account API Tokens Write`, `Account Settings Read` | `com.cloudflare.api.account` |
| Zone groups | `Zone Read`, `DNS Write`, `Workers Routes Write` | `com.cloudflare.api.account.zone` |

Each showed `is_selectable` true but `Account API Tokens Write`, which showed false.

## The dashboard

- **The path Terry saw**: Account settings, then Access management, then Account API tokens.
  Cloudflare's page gives another: Manage account, then Account API tokens.
- **The form's Edit is the summary's Write**: Account API Tokens, Edit, reads `Account API Tokens
  Write` on the page titled Review token.
- **The expiry** offers 7, 30 and 90 days, 1 year, none, or a custom hour and minute.

## What is not settled

- **Deploying an existing Worker with Workers Editor was seen twice**, in E0.11-T02-S02: two green
  deploys of Terry's live site on 2026-12-17. Cloudflare's API reference does not list Editor for
  the call that starts the assets' upload, and Cloudflare accepted it there all the same. The
  commit had been deployed before, so most likely no file was sent
  ([docs/runs/v0.11-loose-ends.md](../runs/v0.11-loose-ends.md)). **What stays open** is whether a
  deploy with a changed web file passes with Editor, and whether Editor can attach a custom domain
  that is not attached yet. **Creating, deploying and deleting a Worker with Workers Admin is
  settled** by E0.11-T02-S01's walk, in the same record.
- **What `include_expired` changes** for an account's tokens.
- **An account member with fewer rights than Terry's**: Cloudflare says a member can only grant
  what they hold. The command is best effort, for Terry's accounts (D171).

## Pages, read 2026-12-16

- <https://developers.cloudflare.com/fundamentals/api/get-started/account-owned-tokens/>
- <https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/>
- <https://developers.cloudflare.com/workers/authorization/workers/>
- <https://developers.cloudflare.com/api/resources/accounts/methods/list/>
- <https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/create/>, and
  the verify, list, delete, roll and permission groups pages beside it
