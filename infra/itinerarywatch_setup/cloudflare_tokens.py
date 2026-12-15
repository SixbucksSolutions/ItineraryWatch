"""Cloudflare's tokens: the deploy's two, the command's own two, and the guard on them (D168, D181).

RFC 2119 keywords; the capitals are load-bearing. D168, D179 (2, 3) and D181 are the design:

- **The owner's token, from the "Create additional tokens" template, only makes tokens**: it is
  used for `/user/tokens*` and nothing else (D181).
- **Every token the command mints is named for its domain** (D179, 2): `itinerarywatch-dns
  <domain>` and `itinerarywatch-workers <domain>`, the deploy's, and `itinerarywatch-setup
  <domain>` and `itinerarywatch-lookup <domain>`, the command's own. **The command MUST NOT change
  or delete a token whose name is not exactly one of these four for its own domain**: every roll
  and every delete checks the name first, so that the bare `itinerarywatch-dns` of an instance set
  up by hand, or another domain's, is never touched.
- **The command's own tokens are held in memory only, in one `CloudflareSession`**, which mints
  nothing until it is first asked (D181): the lookup token, which only reads and expires 15
  minutes ahead, at the first call that needs a zone, an account or a Worker, in any stage,
  `check` included; and the setup token, DNS Write on the instance's zone only and expiring two
  hours ahead, at the DNS writer's first call. Each is minted after this domain's earlier ones of
  its name, the expired ones too (D205), are deleted, and minted again when less than a minute of
  its life is left. **Cloudflare refusing to delete a token that has already expired MUST NOT stop
  the command**: it says so in a line naming the token, and carries on (D205).
  **`--dry-run` MUST NOT mint one** (D176).
- **No token's value MAY reach an output, a message, a log, a repr or the saved file** (D168).
  Only a token's id is recorded; a value goes from Cloudflare's answer straight into a client's
  `Authorization` header or onto `gh secret set`'s standard input.
- **A permission group is found by its exact name** in Cloudflare's list, never by an id written
  here.

Cloudflare's pages, read 2026-12-13:

- Verify: https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/verify/
- List: https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/list/
- Create: https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/create/
  and https://developers.cloudflare.com/fundamentals/api/how-to/create-via-api/ (the policies'
  resource keys)
- Roll: https://developers.cloudflare.com/api/resources/user/subresources/tokens/subresources/value/methods/update/
- Delete: https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/delete/
- Permission groups:
  https://developers.cloudflare.com/api/resources/user/subresources/tokens/subresources/permission_groups/methods/list/
- Zones: https://developers.cloudflare.com/api/resources/zones/methods/list/
"""

from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import TYPE_CHECKING, NamedTuple

from itinerarywatch_setup.errors import CheckRefused, CommandError, ProviderRefused
from itinerarywatch_setup.providers import CLOUDFLARE

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence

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
# The permission groups, by their names in Cloudflare's list. "Workers Scripts Write" is the
# Legacy group the dashboard shows as "Workers Scripts", which D168 keeps until card #100.
DNS_WRITE = "DNS Write"
ZONE_READ = "Zone Read"
ACCOUNT_SETTINGS_READ = "Account Settings Read"
WORKERS_SCRIPTS_READ = "Workers Scripts Read"
WORKERS_SCRIPTS_WRITE = "Workers Scripts Write"
WORKERS_ROUTES_WRITE = "Workers Routes Write"
# The scopes a permission group's `scopes` lists (the permission groups page): a zone's and an
# account's. When Cloudflare lists two groups of one name, the one of the scope the command's
# policy needs is taken.
ZONE_SCOPE = "com.cloudflare.api.account.zone"
ACCOUNT_SCOPE = "com.cloudflare.api.account"
GROUP_SCOPES = {
    DNS_WRITE: ZONE_SCOPE,
    ZONE_READ: ZONE_SCOPE,
    WORKERS_ROUTES_WRITE: ZONE_SCOPE,
    ACCOUNT_SETTINGS_READ: ACCOUNT_SCOPE,
    WORKERS_SCRIPTS_READ: ACCOUNT_SCOPE,
    WORKERS_SCRIPTS_WRITE: ACCOUNT_SCOPE,
}
# The resource keys (the create-via-API page): every zone and every account of the owner's.
EVERY_ZONE = "com.cloudflare.api.account.zone.*"
EVERY_ACCOUNT = "com.cloudflare.api.account.*"
# How long the command's own tokens live (D181; D179, 3).
LOOKUP_TOKEN_LIFETIME = timedelta(minutes=15)
SETUP_TOKEN_LIFETIME = timedelta(hours=2)
# The steps, as a refusal names them.
LOOKUP_STEP = "cloudflare-lookup-token"
SETUP_STEP = "cloudflare-setup-token"
ZONE_STEP = "cloudflare-zone"
# A list's page size: the token list takes 5 to 50; DNS records take more. The permission groups'
# page documents no page size, and its answer's `result_info` pages.
TOKENS_PER_PAGE = 50
GROUPS_PER_PAGE = 50
# A token of the command's own is minted again when less than this is left of its life.
EXPIRY_MARGIN = timedelta(seconds=60)
# Pages read at most from one list, so that an answer that never ends cannot hold a run.
_PAGES_MAX = 1000
# Where the `cloudflare` stage's `run` records the zone's and the account's ids (never a secret).
STAGE_RECORD = "cloudflare"
ZONE_ID_KEY = "zone_id"
ACCOUNT_ID_KEY = "account_id"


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


def policy(permission_ids: Sequence[str], resources: Sequence[str]) -> dict[str, object]:
    """Return one `allow` policy of the permission groups' ids on the resources."""
    return {
        "effect": "allow",
        "resources": dict.fromkeys(resources, "*"),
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
        found = list_of_objects(envelope.get("result"), path, step=step)
        entries.extend(found)
        info = envelope.get("result_info")
        info = info if isinstance(info, dict) else {}
        total_pages = info.get("total_pages")
        answered_size = info.get("per_page")
        size = answered_size if isinstance(answered_size, int) and answered_size > 0 else per_page
        more = isinstance(total_pages, int) and page < total_pages
        if not found or (len(found) < size and not more):
            return entries
    message = f"Its list {path} did not end within {_PAGES_MAX} pages."
    raise ProviderRefused(CLOUDFLARE, step, message)


def list_tokens(
    cloudflare: Cloudflare, *, step: str, include_expired: bool
) -> list[dict[str, object]]:
    """Return every token the owner's user holds, every page of `GET /user/tokens`.

    `include_expired` has no default, so that every caller chooses. Cloudflare's list leaves out
    a recently expired token unless the query says `include_expired=true` ("When true, includes
    recently-expired tokens in the response. default: false",
    https://developers.cloudflare.com/api/resources/user/subresources/tokens/methods/list/).
    **It is sent as the literal `true`, on every page, and not sent at all when it is false.**
    """
    params = {"include_expired": "true"} if include_expired else None
    return list_pages(
        cloudflare, "/user/tokens", step=step, per_page=TOKENS_PER_PAGE, params=params
    )


def tokens_named(
    cloudflare: Cloudflare, name: str, *, step: str, include_expired: bool
) -> list[dict[str, object]]:
    """Return every token whose `name` is exactly `name`, the expired ones too if asked.

    `include_expired` is `list_tokens`'s: the command's own tokens expire in 15 minutes and two
    hours, and only a list that asks for expired tokens still shows them.
    """
    listed = list_tokens(cloudflare, step=step, include_expired=include_expired)
    return [token for token in listed if token.get("name") == name]


def find_token(cloudflare: Cloudflare, name: str, *, step: str) -> dict[str, object] | None:
    """Return the one live token whose `name` is exactly `name`, or `None`.

    It lists without `include_expired`, so a token that has expired is not found: the deploy's two
    tokens do not expire, and the read that finds them is unchanged (D205).

    Raises:
        CheckRefused: More than one token has that name.
    """
    found = tokens_named(cloudflare, name, step=step, include_expired=False)
    if len(found) > 1:
        message = (
            f"Cloudflare holds {len(found)} tokens named {name!r}. Delete the extras in the"
            " dashboard (My Profile, then API Tokens), keeping one at most, then run the command"
            " again."
        )
        raise CheckRefused(message)
    return found[0] if found else None


def _scopes(group: Mapping[str, object]) -> list[str]:
    scopes = group.get("scopes")
    return [scope for scope in scopes if isinstance(scope, str)] if isinstance(scopes, list) else []


def permission_group_ids(
    cloudflare: Cloudflare,
    names: Sequence[str],
    *,
    step: str,
    scopes: Mapping[str, str] | None = None,
) -> dict[str, str]:
    """Return each permission group's id by its exact name, from Cloudflare's list of them.

    Each name is asked for with the list's `name` filter, every page read, and matched whole
    again on the answer. When more than one group holds the name, the one whose `scopes` hold the
    scope its policy needs is taken.

    Args:
        cloudflare: The owner's client.
        names: The groups' names.
        step: The step, for a refusal's message.
        scopes: The scope each name's policy needs; `GROUP_SCOPES` when none are given.

    Raises:
        ProviderRefused: Cloudflare refused, lists no group of one of the names, or lists more
            than one of it and not exactly one of the scope needed.
    """
    needed = GROUP_SCOPES if scopes is None else scopes
    ids: dict[str, str] = {}
    for name in names:
        listed = list_pages(
            cloudflare,
            "/user/tokens/permission_groups",
            step=step,
            per_page=GROUPS_PER_PAGE,
            params={"name": name},
        )
        matches = [group for group in listed if group.get("name") == name]
        if not matches:
            raise ProviderRefused(CLOUDFLARE, step, f"It lists no permission group named {name}.")
        if len(matches) > 1:
            scope = needed.get(name)
            matches = [group for group in matches if scope is not None and scope in _scopes(group)]
            if len(matches) != 1:
                message = (
                    f"It lists more than one permission group named {name}, and not exactly one"
                    f" of the scope {scope or 'the command needs'}."
                )
                raise ProviderRefused(CLOUDFLARE, step, message)
        ids[name] = _text(matches[0], "id", f"the permission group {name}", step=step)
    return ids


def mint_token(
    cloudflare: Cloudflare,
    name: str,
    policies: Sequence[Mapping[str, object]],
    *,
    expires_on: str | None,
    step: str,
) -> tuple[str, str]:
    """Make a token with `POST /user/tokens`, and return its id and its value.

    **The value MUST NOT be printed, logged, saved or put in a message**; only the id MAY be
    recorded. Cloudflare shows it once.

    Args:
        cloudflare: The owner's client, whose token makes tokens.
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
    answer = cloudflare.post("/user/tokens", step=step, body=body)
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


def roll_token(cloudflare: Cloudflare, token_id: str, name: str, *, domain: str, step: str) -> str:
    """Give the token a new value with `PUT /user/tokens/{id}/value`, and return the value.

    Args:
        cloudflare: The owner's client.
        token_id: The token's id.
        name: The token's name, as Cloudflare lists it.
        domain: The instance's domain.
        step: The step, for a refusal's message.

    Raises:
        CommandError: `name` is not one of the domain's own; nothing was sent.
        ProviderRefused: Cloudflare refused, or its answer is not the value.
    """
    _guard(name, domain, "roll")
    value = cloudflare.put(f"/user/tokens/{token_id}/value", step=step)
    if not isinstance(value, str) or not value:
        message = f"Its answer to rolling the token {name!r} is not the token's new value."
        raise ProviderRefused(CLOUDFLARE, step, message)
    return value


def delete_token(
    cloudflare: Cloudflare, token_id: str, name: str, *, domain: str, step: str
) -> None:
    """Delete the token with `DELETE /user/tokens/{id}`, once its name is one of the domain's own.

    Raises:
        CommandError: `name` is not one of the domain's own; nothing was sent.
        ProviderRefused: Cloudflare refused.
    """
    _guard(name, domain, "delete")
    cloudflare.delete(f"/user/tokens/{token_id}", step=step)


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
        " delete it by hand in the dashboard (My Profile, then API Tokens)."
    )


def delete_tokens_named(
    cloudflare: Cloudflare,
    name: str,
    *,
    domain: str,
    step: str,
    say: Callable[[str], None],
) -> TokensDeleted:
    """Delete every token named exactly `name`, one of the domain's own; return how many.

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
    found = tokens_named(cloudflare, name, step=step, include_expired=True)
    deleted = 0
    kept = 0
    for token in found:
        token_id = _text(token, "id", f"the token {name!r}", step=step)
        token_name = _text(token, "name", "a token", step=step)
        try:
            delete_token(cloudflare, token_id, token_name, domain=domain, step=step)
        except ProviderRefused as refusal:
            if token.get("status") != "expired":
                raise
            kept += 1
            say(_expired_kept_line(name, refusal))
        else:
            deleted += 1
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
        self._groups: dict[str, str] = {}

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

    def permission_ids(self, names: Sequence[str], *, step: str) -> dict[str, str]:
        """Return the permission groups' ids by name, each looked up once in this session."""
        missing = [name for name in names if name not in self._groups]
        if missing:
            self._groups.update(permission_group_ids(self.owner(), missing, step=step))
        return {name: self._groups[name] for name in names}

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
        one included (D205), so that one of each is live at a time. **A second process for the
        same domain, such as `status` during a `setup`, deletes the first process's live lookup or
        setup token when it mints its own**; the first's next call with it is then refused by
        Cloudflare, and it stops with exit 6. Run the command again: it mints its own anew. The
        tokens are not minted again on such a refusal, which would have two processes take turns
        deleting each other's.

        Raises:
            CommandError: This is a dry run, which MUST NOT mint (D181).
            ProviderRefused: Cloudflare refused.
        """
        self._refuse_dry_run(name)
        owner = self.owner()
        delete_tokens_named(owner, name, domain=self.domain, step=step, say=self._context.out.line)
        moment = self._moment()
        _, value = mint_token(
            owner, name, policies, expires_on=expires_on(moment, lifetime), step=step
        )
        return owner.with_token(value), moment + lifetime

    def lookup(self) -> Cloudflare:
        """Return the lookup token's client, minting the token at first use (D181).

        It reads only: Zone Read on every zone, and Account Settings Read and Workers Scripts
        Read on every account, of the owner's; it expires 15 minutes ahead, and is minted again
        when less than a minute of it is left.

        Raises:
            CommandError: This is a dry run.
            ProviderRefused: Cloudflare refused.
        """
        if not self._usable(self._lookup, self._lookup_expires) or self._lookup is None:
            name = lookup_token_name(self.domain)
            self._refuse_dry_run(name)
            ids = self.permission_ids(
                [ZONE_READ, ACCOUNT_SETTINGS_READ, WORKERS_SCRIPTS_READ], step=LOOKUP_STEP
            )
            policies = [
                policy([ids[ZONE_READ]], [EVERY_ZONE]),
                policy([ids[ACCOUNT_SETTINGS_READ], ids[WORKERS_SCRIPTS_READ]], [EVERY_ACCOUNT]),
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
        """Return the zone named the domain, seen exactly once, and its account; read once.

        It records nothing, so that `check` writes no record; the stage's `run` records the ids.

        Args:
            fresh: Whether to read it again, as `state` does, rather than give the one read.

        Raises:
            CheckRefused: The owner's Cloudflare shows no zone of that name, or more than one.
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
                    f"Cloudflare shows no zone named {domain} in your accounts. Add the domain to"
                    " your Cloudflare account as a zone (docs/setup.md 1.3), then run the command"
                    " again."
                )
                raise CheckRefused(message)
            if len(zones) > 1:
                message = (
                    f"Cloudflare shows the zone {domain} {len(zones)} times, in more than one of"
                    " your accounts. Delete it from every account but the instance's own, then"
                    " run the command again."
                )
                raise CheckRefused(message)
            account = zones[0].get("account")
            account_id = account.get("id") if isinstance(account, dict) else None
            if not isinstance(account_id, str) or not account_id:
                message = f"Its answer about the zone {domain} lacks its account's id."
                raise ProviderRefused(CLOUDFLARE, ZONE_STEP, message)
            zone_id = _text(zones[0], "id", f"the zone {domain}", step=ZONE_STEP)
            self._zone = Zone(zone_id=zone_id, account_id=account_id)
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
