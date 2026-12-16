"""Cloudflare's tokens: the deploy's two, the command's own two, and the guard on them (D168, D181).

RFC 2119 keywords; the capitals are load-bearing. D168, D179 (2, 3), D181, D220, D221 and D223 (1)
are the design:

- **Every token here is the account's, not a user's** (D220): the owner's, and the four the command
  makes with it, through `/accounts/{account_id}/tokens`.
- **The owner's token holds only Account API Tokens, Edit, and only makes tokens**: it is used for
  `GET /accounts`, which says whose account it is, and for that account's `/tokens*`, and for
  nothing else (D181, D221).
- **`CloudflareSession.account_id` is the one place that learns the account and checks the owner's
  token**, once a session: `GET /accounts` MUST give exactly one account, the token MUST verify as
  active at that account's own address, and the account MUST be the one the saved file records, if
  it records one (D221; D223, 1). A user's token given by mistake is refused there.
- **Every token the command mints is named for its domain** (D179, 2): `itinerarywatch-dns
  <domain>` and `itinerarywatch-workers <domain>`, the deploy's, and `itinerarywatch-setup
  <domain>` and `itinerarywatch-lookup <domain>`, the command's own. **The command MUST NOT change
  or delete a token whose name is not exactly one of these four for its own domain**: every roll
  and every delete checks the name first, so that the bare `itinerarywatch-dns` of an instance set
  up by hand, or another domain's, is never touched.
- **The command's own tokens are held in memory only, in one `CloudflareSession`**, which mints
  nothing until it is first asked (D181): the lookup token, which only reads, in the one account
  and its zones, and expires 15 minutes ahead, at the first call that needs a zone, an account or a
  Worker, in any stage, `check` included; and the setup token, DNS Write on the instance's zone only
  and expiring two hours ahead, at the DNS writer's first call. Each is minted after this domain's
  earlier ones of its name, the expired ones too (D205), are deleted, and minted again when less
  than a minute of its life is left. **Cloudflare refusing to delete a token that has already
  expired MUST NOT stop the command**: it says so in a line naming the token, and carries on
  (D205). **`--dry-run` MUST NOT mint one** (D176).
- **No token's value MAY reach an output, a message, a log, a repr or the saved file** (D168).
  Only a token's id is recorded; a value goes from Cloudflare's answer straight into a client's
  `Authorization` header or onto `gh secret set`'s standard input.
- **A permission group is found by its exact name and its scope** in Cloudflare's list, never by an
  id written here. **The list MUST be read in one request, never page after page**: it answers
  every group at once and ignores `page`, so `list_pages` would read it 1000 times and refuse
  (docs/research/cloudflare-tokens.md; D221). It is read once a session.

Cloudflare's pages, read 2026-12-16:

- Accounts: https://developers.cloudflare.com/api/resources/accounts/methods/list/ (it names no
  permission the call takes)
- Account API tokens:
  https://developers.cloudflare.com/fundamentals/api/get-started/account-owned-tokens/
- Verify:
  https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/verify/
- List: https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/list/
- Create:
  https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/create/
  and https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/ (the policies'
  resource keys)
- Roll: https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/value/methods/update/
- Delete:
  https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/delete/
- Permission groups:
  https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/subresources/permission_groups/methods/list/
- The Workers roles: https://developers.cloudflare.com/workers/authorization/workers/
- Zones: https://developers.cloudflare.com/api/resources/zones/methods/list/
"""

from collections.abc import Mapping
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from http import HTTPStatus
from typing import TYPE_CHECKING, NamedTuple

from itinerarywatch_setup.errors import CheckRefused, CommandError, ProviderRefused
from itinerarywatch_setup.providers import (
    CLOUDFLARE,
    CLOUDFLARE_OWNER_TOKEN,
    CLOUDFLARE_TOKENS_PAGE,
    path_shown,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Sequence

    from itinerarywatch_setup.providers import Cloudflare
    from itinerarywatch_setup.stages import Context

# The names' prefixes; a token's name is its prefix, a space and the domain (D179, 2; D181).
DNS_TOKEN_PREFIX = "itinerarywatch-dns"  # noqa: S105 - A name, no token.
WORKERS_TOKEN_PREFIX = "itinerarywatch-workers"  # noqa: S105 - A name, no token.
SETUP_TOKEN_PREFIX = "itinerarywatch-setup"  # noqa: S105 - A name, no token.
LOOKUP_TOKEN_PREFIX = "itinerarywatch-lookup"  # noqa: S105 - A name, no token.
TOKEN_PREFIXES = (DNS_TOKEN_PREFIX, WORKERS_TOKEN_PREFIX, SETUP_TOKEN_PREFIX, LOOKUP_TOKEN_PREFIX)
# A token's name is at most 120 characters (the create page).
TOKEN_NAME_MAX = 120
# The permission groups, by their names in Cloudflare's list, as the probe read them
# (docs/research/cloudflare-tokens.md). The two Workers groups are the roles at the Workers
# product's scope: Admin, since a new instance's first deploy creates its Worker and the teardown
# deletes it, and Content Read-Only, which reads the Workers and their custom domains
# (https://developers.cloudflare.com/workers/authorization/workers/; D221).
DNS_WRITE = "DNS Write"
ZONE_READ = "Zone Read"
ACCOUNT_SETTINGS_READ = "Account Settings Read"
WORKERS_CONTENT_READ = "Workers Content Read-Only"
WORKERS_ADMIN = "Workers Admin"
WORKERS_ROUTES_WRITE = "Workers Routes Write"
# The scopes a permission group's `scopes` lists (the permission groups page): a zone's and an
# account's. A group is taken only when its scopes hold the one the command's policy needs.
ZONE_SCOPE = "com.cloudflare.api.account.zone"
ACCOUNT_SCOPE = "com.cloudflare.api.account"
GROUP_SCOPES = {
    DNS_WRITE: ZONE_SCOPE,
    ZONE_READ: ZONE_SCOPE,
    WORKERS_ROUTES_WRITE: ZONE_SCOPE,
    ACCOUNT_SETTINGS_READ: ACCOUNT_SCOPE,
    WORKERS_CONTENT_READ: ACCOUNT_SCOPE,
    WORKERS_ADMIN: ACCOUNT_SCOPE,
}
# How long the command's own tokens live (D181; D179, 3).
LOOKUP_TOKEN_LIFETIME = timedelta(minutes=15)
SETUP_TOKEN_LIFETIME = timedelta(hours=2)
# The status of a token that works, in the verify answer and the token list.
ACTIVE = "active"
# The statuses with which Cloudflare refuses to verify a token that is not the account's, such as a
# user's (E0.11-T01-S01). Any other, such as 429 or a 5xx, says nothing of the token.
NOT_THE_ACCOUNTS_TOKEN = frozenset({400, 401, 403, 404})
# The steps, as a refusal names them.
VERIFY_STEP = "cloudflare-token"
LOOKUP_STEP = "cloudflare-lookup-token"
SETUP_STEP = "cloudflare-setup-token"
ZONE_STEP = "cloudflare-zone"
# The token list's page size, which takes 5 to 50.
TOKENS_PER_PAGE = 50
# A token of the command's own is minted again when less than this is left of its life.
EXPIRY_MARGIN = timedelta(seconds=60)
# Pages read at most from one list, so that an answer that never ends cannot hold a run.
_PAGES_MAX = 1000
# Where the `cloudflare` stage's `run` records the zone's and the account's ids (never a secret).
STAGE_RECORD = "cloudflare"
ZONE_ID_KEY = "zone_id"
ACCOUNT_ID_KEY = "account_id"
# Why a user's token is refused, and what an owner whose token was refused does next, the same
# words in every refusal.
_NOT_A_USERS = (
    "A token made under My Profile, API Tokens is the user's and not the account's, and the command"
    " cannot use it."
)
_MAKE_THE_TOKEN = (
    f"In Cloudflare's dashboard, in the instance's own account ({CLOUDFLARE_TOKENS_PAGE}), make"
    f" {CLOUDFLARE_OWNER_TOKEN}, on the entire account (docs/setup.md 1.7), then run the command"
    " again with it."
)


def token_name(prefix: str, domain: str) -> str:
    """Return the token `prefix`'s name for `domain`, such as `itinerarywatch-dns example.com`."""
    return f"{prefix} {domain}"


def dns_token_name(domain: str) -> str:
    """Return the deploy's DNS token's name, `CLOUDFLARE_API_TOKEN`'s.

    It is docs/setup-by-hand.md 4.3's token.
    """
    return token_name(DNS_TOKEN_PREFIX, domain)


def workers_token_name(domain: str) -> str:
    """Return the deploy's Workers token's name, `CLOUDFLARE_WORKERS_TOKEN`'s.

    It is docs/setup-by-hand.md 4.4's token.
    """
    return token_name(WORKERS_TOKEN_PREFIX, domain)


def setup_token_name(domain: str) -> str:
    """Return the name of the command's own DNS-writing token (D179, 3)."""
    return token_name(SETUP_TOKEN_PREFIX, domain)


def lookup_token_name(domain: str) -> str:
    """Return the name of the command's own read-only lookup token (D181)."""
    return token_name(LOOKUP_TOKEN_PREFIX, domain)


def own_token_names(domain: str) -> tuple[str, ...]:
    """Return the four names the command MAY roll or delete for `domain`, and no other."""
    return tuple(token_name(prefix, domain) for prefix in TOKEN_PREFIXES)


def is_own_token_name(name: str, domain: str) -> bool:
    """Say whether `name` is exactly one of `domain`'s own four token names."""
    return name in own_token_names(domain)


def zone_resource(zone_id: str) -> str:
    """Return the resource key of one zone (the create-via-API page)."""
    return f"com.cloudflare.api.account.zone.{zone_id}"


def account_resource(account_id: str) -> str:
    """Return the resource key of one account (the create-via-API page)."""
    return f"com.cloudflare.api.account.{account_id}"


def every_zone_of(account_id: str) -> dict[str, object]:
    """Return the resources that are every zone of one account, for `policy`.

    It is the nested form of "All Zones in an account" on
    https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/, read 2026-12-16,
    which the probe made a token with (docs/research/cloudflare-tokens.md).
    """
    return {account_resource(account_id): {"com.cloudflare.api.account.zone.*": "*"}}


def policy(
    permission_ids: Sequence[str], resources: Sequence[str] | Mapping[str, object]
) -> dict[str, object]:
    """Return one `allow` policy of the permission groups' ids on the resources.

    Args:
        permission_ids: The permission groups' ids.
        resources: The resources' keys, each taken whole; or the resources as Cloudflare takes
            them, such as `every_zone_of`'s.
    """
    return {
        "effect": "allow",
        "resources": (
            dict(resources) if isinstance(resources, Mapping) else dict.fromkeys(resources, "*")
        ),
        "permission_groups": [{"id": permission_id} for permission_id in permission_ids],
    }


def expires_on(now: datetime, lifetime: timedelta) -> str:
    """Return the time `lifetime` after `now`, in UTC, as Cloudflare takes it: `...T...Z`."""
    moment = now if now.tzinfo is not None else now.replace(tzinfo=UTC)
    return (moment + lifetime).astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def utc_now() -> datetime:
    """Return the wall clock's time, in UTC."""
    return datetime.now(UTC)


def list_of_objects(value: object, what: str, *, step: str) -> list[dict[str, object]]:
    """Return a list answer's entries, each an object.

    Raises:
        ProviderRefused: The answer is not a list of objects, Cloudflare's documented shape.
    """
    if not isinstance(value, list) or not all(isinstance(entry, dict) for entry in value):
        message = f"Its answer listing {what} is not a list of objects."
        raise ProviderRefused(CLOUDFLARE, step, message)
    return list(value)


def _text(entry: Mapping[str, object], key: str, what: str, *, step: str) -> str:
    value = entry.get(key)
    if not isinstance(value, str) or not value:
        message = f"Its answer about {what} lacks its {key}."
        raise ProviderRefused(CLOUDFLARE, step, message)
    return value


def list_pages(
    cloudflare: Cloudflare,
    path: str,
    *,
    step: str,
    per_page: int,
    params: Mapping[str, str | int] | None = None,
) -> list[dict[str, object]]:
    """Return every entry of a paged list, reading `page` after `page`.

    A page is the last when it is empty, or shorter than the page size and `result_info` names
    no later page.

    Raises:
        ProviderRefused: Cloudflare refused, an answer is not a list of objects, or the list did
            not end within 1000 pages.
    """
    entries: list[dict[str, object]] = []
    for page in range(1, _PAGES_MAX + 1):
        query: dict[str, str | int] = {**(params or {}), "page": page, "per_page": per_page}
        envelope = cloudflare.envelope("GET", path, step=step, params=query)
        found = list_of_objects(envelope.get("result"), path_shown(path), step=step)
        entries.extend(found)
        info = envelope.get("result_info")
        info = info if isinstance(info, dict) else {}
        total_pages = info.get("total_pages")
        answered_size = info.get("per_page")
        size = answered_size if isinstance(answered_size, int) and answered_size > 0 else per_page
        more = isinstance(total_pages, int) and page < total_pages
        if not found or (len(found) < size and not more):
            return entries
    message = f"Its list {path_shown(path)} did not end within {_PAGES_MAX} pages."
    raise ProviderRefused(CLOUDFLARE, step, message)


def _tokens_path(account_id: str) -> str:
    return f"/accounts/{account_id}/tokens"


def list_tokens(
    cloudflare: Cloudflare, account_id: str, *, step: str, include_expired: bool
) -> list[dict[str, object]]:
    """Return every token the account holds, every page of `GET /accounts/{account_id}/tokens`.

    `include_expired` has no default, so that every caller chooses. Cloudflare's list leaves out
    a recently expired token unless the query says `include_expired=true` ("When true, includes
    recently-expired tokens in the response. default: false",
    https://developers.cloudflare.com/api/resources/accounts/subresources/tokens/methods/list/).
    **It is sent as the literal `true`, on every page, and not sent at all when it is false.**
    """
    params = {"include_expired": "true"} if include_expired else None
    return list_pages(
        cloudflare, _tokens_path(account_id), step=step, per_page=TOKENS_PER_PAGE, params=params
    )


def tokens_named(
    cloudflare: Cloudflare, account_id: str, name: str, *, step: str, include_expired: bool
) -> list[dict[str, object]]:
    """Return every token whose `name` is exactly `name`, the expired ones too if asked.

    `include_expired` is `list_tokens`'s: the command's own tokens expire in 15 minutes and two
    hours, and only a list that asks for expired tokens still shows them.
    """
    listed = list_tokens(cloudflare, account_id, step=step, include_expired=include_expired)
    return [token for token in listed if token.get("name") == name]


def find_token(
    cloudflare: Cloudflare, account_id: str, name: str, *, step: str
) -> dict[str, object] | None:
    """Return the one live token whose `name` is exactly `name`, or `None`.

    It lists without `include_expired`, so a token that has expired is not found: the deploy's two
    tokens do not expire, and the read that finds them is unchanged (D205).

    Raises:
        CheckRefused: More than one token has that name.
    """
    found = tokens_named(cloudflare, account_id, name, step=step, include_expired=False)
    if len(found) > 1:
        message = (
            f"Cloudflare holds {len(found)} tokens named {name!r}. Delete the extras in the"
            f" dashboard ({CLOUDFLARE_TOKENS_PAGE}), keeping one at most, then run the command"
            " again."
        )
        raise CheckRefused(message)
    return found[0] if found else None


def _scopes(group: Mapping[str, object]) -> list[str]:
    scopes = group.get("scopes")
    return [scope for scope in scopes if isinstance(scope, str)] if isinstance(scopes, list) else []


def list_permission_groups(
    cloudflare: Cloudflare, account_id: str, *, step: str
) -> list[dict[str, object]]:
    """Return every permission group an account's token MAY hold, read in one request.

    **It MUST NOT be read with `list_pages`**: the list answers every group at once and ignores
    `page` (docs/research/cloudflare-tokens.md), so no page of it is ever the last.

    Raises:
        ProviderRefused: Cloudflare refused, or its answer is not a list of objects.
    """
    answer = cloudflare.get(f"{_tokens_path(account_id)}/permission_groups", step=step)
    return list_of_objects(answer, "the permission groups", step=step)


def permission_group_ids(
    groups: Sequence[Mapping[str, object]],
    names: Sequence[str],
    *,
    step: str,
    scopes: Mapping[str, str] | None = None,
) -> dict[str, str]:
    """Return each permission group's id by its exact name and scope, from the groups listed.

    A group counts only when its `scopes` hold the scope its policy needs, also when it is the only
    one of its name: one of another scope would make a token that cannot do what it is for.

    Args:
        groups: The groups, as `list_permission_groups` gives them.
        names: The groups' names.
        step: The step, for a refusal's message.
        scopes: The scope each name's policy needs; `GROUP_SCOPES` when none are given.

    Raises:
        ProviderRefused: Not exactly one group has one of the names and the scope it needs.
    """
    needed = GROUP_SCOPES if scopes is None else scopes
    ids: dict[str, str] = {}
    for name in names:
        scope = needed.get(name)
        named = [group for group in groups if group.get("name") == name]
        matches = [group for group in named if scope is not None and scope in _scopes(group)]
        if len(matches) != 1:
            many = "more than one" if matches else "no"
            of_scope = f" of the scope {scope or 'the command needs'}" if named else ""
            message = f"It lists {many} permission group named {name}{of_scope}."
            raise ProviderRefused(CLOUDFLARE, step, message)
        ids[name] = _text(matches[0], "id", f"the permission group {name}", step=step)
    return ids


def mint_token(  # noqa: PLR0913 - A token's account, id, name and guard.
    cloudflare: Cloudflare,
    account_id: str,
    name: str,
    policies: Sequence[Mapping[str, object]],
    *,
    expires_on: str | None,
    step: str,
) -> tuple[str, str]:
    """Make a token with `POST /accounts/{account_id}/tokens`; return its id and its value.

    **The value MUST NOT be printed, logged, saved or put in a message**; only the id MAY be
    recorded. Cloudflare shows it once.

    Args:
        cloudflare: The owner's client, whose token makes tokens.
        account_id: The account's id, which owns the token.
        name: The token's name, at most 120 characters.
        policies: Its policies, each `policy`'s.
        expires_on: When it expires, as `expires_on` gives it, or `None` for never.
        step: The step, for a refusal's message.

    Raises:
        CheckRefused: The name is longer than Cloudflare takes.
        ProviderRefused: Cloudflare refused, or its answer lacks the id or the value.
    """
    if len(name) > TOKEN_NAME_MAX:
        message = (
            f"The token's name {name!r} is longer than Cloudflare's {TOKEN_NAME_MAX} characters,"
            " since the domain is long. Use a shorter domain."
        )
        raise CheckRefused(message)
    body: dict[str, object] = {"name": name, "policies": [dict(item) for item in policies]}
    if expires_on is not None:
        body["expires_on"] = expires_on
    answer = cloudflare.post(_tokens_path(account_id), step=step, body=body)
    token_id = answer.get("id") if isinstance(answer, dict) else None
    value = answer.get("value") if isinstance(answer, dict) else None
    if not isinstance(token_id, str) or not token_id or not isinstance(value, str) or not value:
        # The answer MUST NOT be quoted: it MAY hold the value.
        message = f"Its answer to making the token {name!r} lacks the token's id or value."
        raise ProviderRefused(CLOUDFLARE, step, message)
    return token_id, value


def _guard(name: str, domain: str, action: str) -> None:
    # The one check before any change to a token (D179, 2).
    if not is_own_token_name(name, domain):
        message = (
            f"The command refused to {action} the token {name!r}: it changes only the tokens it"
            f" names for {domain}, {', '.join(repr(own) for own in own_token_names(domain))}."
        )
        raise CommandError(message)


def roll_token(  # noqa: PLR0913 - A token's account, id, name and guard.
    cloudflare: Cloudflare, account_id: str, token_id: str, name: str, *, domain: str, step: str
) -> str:
    """Give the token a new value with `PUT .../tokens/{id}/value`, and return the value.

    Args:
        cloudflare: The owner's client.
        account_id: The account's id, which owns the token.
        token_id: The token's id.
        name: The token's name, as Cloudflare lists it.
        domain: The instance's domain.
        step: The step, for a refusal's message.

    Raises:
        CommandError: `name` is not one of the domain's own; nothing was sent.
        ProviderRefused: Cloudflare refused, or its answer is not the value.
    """
    _guard(name, domain, "roll")
    value = cloudflare.put(f"{_tokens_path(account_id)}/{token_id}/value", step=step)
    if not isinstance(value, str) or not value:
        message = f"Its answer to rolling the token {name!r} is not the token's new value."
        raise ProviderRefused(CLOUDFLARE, step, message)
    return value


def delete_token(  # noqa: PLR0913 - A token's account, id, name and guard.
    cloudflare: Cloudflare, account_id: str, token_id: str, name: str, *, domain: str, step: str
) -> None:
    """Delete the token with `DELETE .../tokens/{id}`, once its name is one of the domain's own.

    Raises:
        CommandError: `name` is not one of the domain's own; nothing was sent.
        ProviderRefused: Cloudflare refused.
    """
    _guard(name, domain, "delete")
    cloudflare.delete(f"{_tokens_path(account_id)}/{token_id}", step=step)


class TokensDeleted(NamedTuple):
    """What `delete_tokens_named` did.

    Attributes:
        deleted: How many tokens it deleted.
        kept: How many tokens that had expired Cloudflare refused to delete; it said so in a line.
    """

    deleted: int
    kept: int


def _expired_kept_line(name: str, refusal: ProviderRefused) -> str:
    """Say that an expired token was not deleted, and why: the HTTP status and Cloudflare's words.

    **The token's id and the request's path MUST NOT reach it**: an answer that is not
    Cloudflare's JSON envelope holds the path in its `words`, so only its status is told.
    """
    because = ""
    if refusal.status is not None:
        because = f" Cloudflare answered HTTP {refusal.status}"
        because += f": {refusal.said.rstrip('.')}." if refusal.said else "."
    return (
        f"An expired token named {name} was not deleted.{because} Run the command again, or"
        f" delete it by hand in the dashboard ({CLOUDFLARE_TOKENS_PAGE})."
    )


def delete_tokens_named(  # noqa: PLR0913 - A token's account, id, name and guard.
    cloudflare: Cloudflare,
    account_id: str,
    name: str,
    *,
    domain: str,
    step: str,
    say: Callable[[str], None],
    deleted_line: str,
) -> TokensDeleted:
    """Delete every token named exactly `name`, one of the domain's own; return how many.

    **`deleted_line` is said once for each token deleted, as soon as it is** (E0.11-T01-S03), so
    that one deleted before a later delete is refused is still said, and one refused never is.

    **It lists with `include_expired` true** (D205), so that a token of that name which has
    expired is deleted too, as D181 asks: the command's lookup and setup tokens expire in 15
    minutes and two hours, and Cloudflare's list leaves an expired token out unless it is asked
    for. **If Cloudflare refuses to delete a token that has already expired**, which its list
    shows by the token's own `status` being `expired`, it `say`s one line naming the token and why
    (the HTTP status and Cloudflare's words), and carries on, since such a token can do nothing;
    the token is counted as kept, never as deleted. A refusal for any other token, a failed list
    and no answer at all stop it.

    Raises:
        CommandError: `name` is not one of the domain's own, or Cloudflare could not be reached;
            nothing was sent in the first case.
        ProviderRefused: Cloudflare refused the list, or the delete of a token that had not
            expired, or a token lacks its id.
    """
    _guard(name, domain, "delete")
    found = tokens_named(cloudflare, account_id, name, step=step, include_expired=True)
    deleted = 0
    kept = 0
    for token in found:
        token_id = _text(token, "id", f"the token {name!r}", step=step)
        token_name = _text(token, "name", "a token", step=step)
        try:
            delete_token(cloudflare, account_id, token_id, token_name, domain=domain, step=step)
        except ProviderRefused as refusal:
            if token.get("status") != "expired":
                raise
            kept += 1
            say(_expired_kept_line(name, refusal))
        else:
            deleted += 1
            say(deleted_line)
    return TokensDeleted(deleted, kept)


@dataclass(frozen=True)
class Zone:
    """The instance's zone and the account that holds it; ids, never a secret.

    Attributes:
        zone_id: The zone's id (`cloudflareZoneId`).
        account_id: Its account's id (`CLOUDFLARE_ACCOUNT_ID`).
    """

    zone_id: str
    account_id: str


class CloudflareSession:
    """The command's own Cloudflare tokens for one run, held in memory only (D181).

    It knows the zone, the account and the clients of the command's two tokens, and mints
    nothing until it is first asked. The DNS writer holds it, and the frame keeps the writer on
    the context (`Context.dns`), so that every stage in a process shares it (`session_for`).
    """

    def __init__(self, context: Context, *, now: Callable[[], datetime] | None = None) -> None:
        """Hold the run's context and the wall clock; nothing is called yet.

        Args:
            context: The run's context.
            now: The wall clock the tokens' expiry is measured from; the tests fix it.
        """
        self._context = context
        self._now = now or utc_now
        self._lookup: Cloudflare | None = None
        self._lookup_expires: datetime | None = None
        self._dns: Cloudflare | None = None
        self._dns_expires: datetime | None = None
        self._zone: Zone | None = None
        self._account_id: str | None = None
        self._groups: list[dict[str, object]] | None = None

    def __repr__(self) -> str:
        """Name the class, and nothing it holds: no token, and no context it MAY lack."""
        return "CloudflareSession()"

    @property
    def domain(self) -> str:
        """The instance's domain."""
        return self._context.values.domain

    def owner(self) -> Cloudflare:
        """Return the owner's client, whose token only makes tokens (D181)."""
        return self._context.providers.cloudflare()

    def account_id(self) -> str:
        """Return the id of the one account the owner's token belongs to, the token checked first.

        It is the one place that learns the account and checks the token (D221), by three reads
        that change nothing, made once a session: `GET /accounts`, the token's verification at that
        account's own address, and the saved file's record (D223, 1). A refusal is not kept, so a
        call after one reads again.

        Raises:
            CheckRefused: Cloudflare does not accept the token (D224), or it sees no account or more
                than one, is not that account's or not active, or is another account's than the
                instance's.
            ProviderRefused: Cloudflare refused, or its answer lacks the account's id.
            CommandError: Cloudflare could not be reached.
        """
        if self._account_id is None:
            owner = self.owner()
            account_id = self._one_account(owner)
            self._verify(owner, account_id)
            self._refuse_another_account(account_id)
            self._account_id = account_id
        return self._account_id

    @staticmethod
    def _one_account(owner: Cloudflare) -> str:
        # A 401 is Cloudflare not accepting the token at all, as the probe saw for a rolled value
        # and a deleted token (docs/research/cloudflare-tokens.md): the token is refused (D224).
        # Cloudflare's reference names no permission for this call, so any other refusal of it MUST
        # NOT blame the token (D221).
        try:
            answer = owner.get("/accounts", step=VERIFY_STEP)
        except ProviderRefused as refusal:
            if refusal.status == HTTPStatus.UNAUTHORIZED:
                said = f": {refusal.said.rstrip('.')}." if refusal.said else "."
                message = (
                    "Cloudflare does not accept the token you gave: it answered HTTP"
                    f" {refusal.status}{said} It may be mistyped, rolled, deleted or expired."
                    f" {_MAKE_THE_TOKEN}"
                )
                raise CheckRefused(message) from None
            words = (
                f"{refusal.words.rstrip('.')}. This was the call that lists the token's accounts,"
                " and Cloudflare does not document which permission it takes, so the refusal does"
                " not by itself show the token to be wrong. The command expects"
                f" {CLOUDFLARE_OWNER_TOKEN}, on the entire account, made in the instance's own"
                f" account ({CLOUDFLARE_TOKENS_PAGE}; docs/setup.md 1.7)."
            )
            raise ProviderRefused(
                CLOUDFLARE, VERIFY_STEP, words, status=refusal.status, said=refusal.said
            ) from None
        accounts = list_of_objects(answer, "the token's accounts", step=VERIFY_STEP)
        if len(accounts) != 1:
            message = (
                f"The Cloudflare token you gave sees {len(accounts)} accounts, and the command"
                f" needs one that sees exactly 1. {_NOT_A_USERS} {_MAKE_THE_TOKEN}"
            )
            raise CheckRefused(message)
        return _text(accounts[0], "id", "the token's account", step=VERIFY_STEP)

    @staticmethod
    def _verify(owner: Cloudflare, account_id: str) -> None:
        # The account's own address: the user's one verifies a user's tokens only (the Account API
        # tokens page), and here a user's token is the one refused.
        try:
            answer = owner.get(f"{_tokens_path(account_id)}/verify", step=VERIFY_STEP)
        except ProviderRefused as refusal:
            if refusal.status not in NOT_THE_ACCOUNTS_TOKEN:
                raise
            # Its `words` MAY hold the path, which helps no owner: only `said` is told.
            said = f": {refusal.said.rstrip('.')}." if refusal.said else "."
            message = (
                "Cloudflare did not verify the token you gave as its account's own: it answered"
                f" HTTP {refusal.status}{said} {_NOT_A_USERS} {_MAKE_THE_TOKEN}"
            )
            raise CheckRefused(message) from None
        status = answer.get("status") if isinstance(answer, dict) else None
        if status != ACTIVE:
            says = f" (Cloudflare says {status})" if isinstance(status, str) and status else ""
            message = f"The Cloudflare token you gave is not active{says}. {_MAKE_THE_TOKEN}"
            raise CheckRefused(message)

    def _refuse_another_account(self, account_id: str) -> None:
        # D223 (1): the token sees one account only, so with another account's a teardown would
        # find nothing, forget its records and leave everything behind. With no account recorded
        # there is nothing to compare. Neither id is printed.
        recorded = self._context.saved.stages.get(STAGE_RECORD, {}).get(ACCOUNT_ID_KEY)
        if isinstance(recorded, str) and recorded and recorded != account_id:
            message = (
                "The Cloudflare token you gave belongs to another Cloudflare account than the one"
                f" {self.domain}'s instance is set up in. {_MAKE_THE_TOKEN}"
            )
            raise CheckRefused(message)

    def permission_ids(self, names: Sequence[str], *, step: str) -> dict[str, str]:
        """Return the permission groups' ids by name, from a list read once in this session."""
        if self._groups is None:
            self._groups = list_permission_groups(self.owner(), self.account_id(), step=step)
        return permission_group_ids(self._groups, names, step=step)

    def _refuse_dry_run(self, name: str) -> None:
        if self._context.dry_run:
            message = f"A dry run MUST NOT mint a token, and was about to mint {name!r}."
            raise CommandError(message)

    def _moment(self) -> datetime:
        now = self._now()
        return now if now.tzinfo is not None else now.replace(tzinfo=UTC)

    def _usable(self, client: Cloudflare | None, expires: datetime | None) -> bool:
        # A client is used again only while more than a minute of its token's life is left.
        return (
            client is not None and expires is not None and self._moment() < expires - EXPIRY_MARGIN
        )

    def _mint_own(
        self, name: str, policies: Sequence[Mapping[str, object]], lifetime: timedelta, *, step: str
    ) -> tuple[Cloudflare, datetime]:
        """Mint one of the command's own tokens, and return its client and when it expires.

        Every token of its name is deleted first, this session's own earlier one and an expired
        one included (D205), so that one of each is live at a time. **Each one deleted is said in a
        line of its own, naming it, as it goes** (E0.11-T01-S03), before the caller says the new one
        is made. One that expired and could not be deleted has D205's line instead.
        **A second process for the same domain, such as `status` during a `setup`, deletes the
        first process's live lookup or setup token when it mints its own**; the first's next call
        with it is then refused by Cloudflare, and it stops with exit 6. Run the command again: it
        mints its own anew. The tokens are not minted again on such a refusal, which would have two
        processes take turns deleting each other's.

        Raises:
            CommandError: This is a dry run, which MUST NOT mint (D181).
            CheckRefused: The owner's token is not the one to use (`account_id`).
            ProviderRefused: Cloudflare refused.
        """
        self._refuse_dry_run(name)
        owner = self.owner()
        account_id = self.account_id()
        delete_tokens_named(
            owner,
            account_id,
            name,
            domain=self.domain,
            step=step,
            say=self._context.out.line,
            deleted_line=f"Deleted an earlier token named {name}.",
        )
        moment = self._moment()
        _, value = mint_token(
            owner, account_id, name, policies, expires_on=expires_on(moment, lifetime), step=step
        )
        return owner.with_token(value), moment + lifetime

    def lookup(self) -> Cloudflare:
        """Return the lookup token's client, minting the token at first use (D181).

        It reads only, and in the one account only (D220): Zone Read on its zones, and Account
        Settings Read and Workers Content Read-Only on the account; it expires 15 minutes ahead,
        and is minted again when less than a minute of it is left.

        Raises:
            CommandError: This is a dry run.
            CheckRefused: The owner's token is not the one to use (`account_id`).
            ProviderRefused: Cloudflare refused.
        """
        if not self._usable(self._lookup, self._lookup_expires) or self._lookup is None:
            name = lookup_token_name(self.domain)
            self._refuse_dry_run(name)
            account_id = self.account_id()
            ids = self.permission_ids(
                [ZONE_READ, ACCOUNT_SETTINGS_READ, WORKERS_CONTENT_READ], step=LOOKUP_STEP
            )
            policies = [
                policy([ids[ZONE_READ]], every_zone_of(account_id)),
                policy(
                    [ids[ACCOUNT_SETTINGS_READ], ids[WORKERS_CONTENT_READ]],
                    [account_resource(account_id)],
                ),
            ]
            self._lookup, self._lookup_expires = self._mint_own(
                name, policies, LOOKUP_TOKEN_LIFETIME, step=LOOKUP_STEP
            )
            self._context.out.line(
                f"Made the read-only token {name}, which expires in 15 minutes, to find the zone"
                " and the Workers."
            )
        return self._lookup

    def zone(self, *, fresh: bool = False) -> Zone:
        """Return the zone named the domain, seen exactly once, and the token's account; read once.

        It records nothing, so that `check` writes no record; the stage's `run` records the ids.

        Args:
            fresh: Whether to read it again, as `state` does, rather than give the one read.

        Raises:
            CheckRefused: The token's account shows no zone of that name, or more than one; or the
                owner's token is not the one to use (`account_id`).
            ProviderRefused: Cloudflare refused, or its answer lacks an id.
        """
        if self._zone is None or fresh:
            self._zone = None
            domain = self.domain
            answer = self.lookup().get("/zones", step=ZONE_STEP, params={"name": domain})
            zones = [
                zone
                for zone in list_of_objects(answer, "the zones", step=ZONE_STEP)
                if isinstance(zone.get("name"), str) and str(zone["name"]).lower() == domain
            ]
            if not zones:
                message = (
                    f"Cloudflare shows no zone named {domain} in the account the token you gave"
                    " belongs to, and the token reads only its own account. If the zone is in"
                    " another account, give the command a token made in that one (docs/setup.md"
                    " 1.7); else add the domain to this account as a zone (docs/setup.md 1.3)."
                    " Then run the command again."
                )
                raise CheckRefused(message)
            if len(zones) > 1:
                message = (
                    f"Cloudflare shows the zone {domain} {len(zones)} times in the account the"
                    " token you gave belongs to. Delete every one but the instance's own, then run"
                    " the command again."
                )
                raise CheckRefused(message)
            zone_id = _text(zones[0], "id", f"the zone {domain}", step=ZONE_STEP)
            # The lookup token reads this account's zones only, so the zone is in it.
            self._zone = Zone(zone_id=zone_id, account_id=self.account_id())
        return self._zone

    def dns(self) -> Cloudflare:
        """Return the setup token's client, minting the token at first use (D179, 3; D181).

        It holds DNS Write on the instance's zone only, and expires two hours ahead; it is
        minted again when less than a minute of it is left.

        Raises:
            CommandError: This is a dry run.
            CheckRefused: The zone is not seen exactly once.
            ProviderRefused: Cloudflare refused.
        """
        if not self._usable(self._dns, self._dns_expires) or self._dns is None:
            name = setup_token_name(self.domain)
            self._refuse_dry_run(name)
            zone = self.zone()
            ids = self.permission_ids([DNS_WRITE], step=SETUP_STEP)
            policies = [policy([ids[DNS_WRITE]], [zone_resource(zone.zone_id)])]
            self._dns, self._dns_expires = self._mint_own(
                name, policies, SETUP_TOKEN_LIFETIME, step=SETUP_STEP
            )
            self._context.out.line(
                f"Made the token {name}, which writes the zone's DNS only and expires in two hours."
            )
        return self._dns


def session_for(
    context: Context, *, now: Callable[[], datetime] | None = None
) -> CloudflareSession:
    """Return the run's `CloudflareSession`: the DNS writer's, else a new one.

    The frame keeps the writer on the context, so every stage of a process shares its session.
    A writer that holds none, such as a test's fake, gets a new session each call.

    Args:
        context: The run's context.
        now: The wall clock for a new session; the tests fix it.
    """
    session = getattr(context.dns(), "session", None)
    if isinstance(session, CloudflareSession):
        return session
    return CloudflareSession(context, now=now)
