"""The `cloudflare` stage: the zone, the Worker's name, and the deploy's two tokens (D167, D168).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The stages", 1 and 2) is
its design, with D168, D179 (2, 5), D181, D220 and D221, and docs/setup-by-hand.md 4.1, 4.3 and
4.4 the steps it takes in place of the owner:

- **`check` reads, and mints only the command's read-only lookup token** (D181): the owner's token
  is its one account's, active, and for the account the saved file records if it records one
  (`CloudflareSession.account_id`; D221; D223, 1), the zone is seen exactly once, and no Worker of
  `web_worker_name` is another instance's (D179, 5).
- **The deploy's two tokens are minted once, by name** (D179, 2): `itinerarywatch-dns <domain>`
  into `CLOUDFLARE_API_TOKEN` and `itinerarywatch-workers <domain>` into
  `CLOUDFLARE_WORKERS_TOKEN`, each value straight onto `gh secret set`'s standard input and never
  shown (D168). An active token found whose secret the record does not mark as set has its
  value rolled, then set; one that is not active is deleted, minted anew and set.
  `CLOUDFLARE_ACCOUNT_ID` is set beside them (D92).
- **The record holds ids only**: the zone's, the account's, and each token's, never a value.
  **Only `run` writes it**: `check` and `state` record nothing.
- **The owner MUST delete the token they gave the command once the whole setup is done** (D168),
  and the stage says so.

Cloudflare's pages, read 2026-12-16:

- The Workers roles: https://developers.cloudflare.com/workers/authorization/workers/ (a new Worker
  takes Workers Admin at the product's scope, and its custom domain Workers Routes Write on the
  zone)
- Workers: https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/list/
  (the page marks the list deprecated, and still documents it, with Workers Content Read-Only among
  the permissions it accepts, as the custom domains' page does)
- Workers' custom domains:
  https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/list/
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    ACCOUNT_ID_KEY,
    ACTIVE,
    DNS_WRITE,
    STAGE_RECORD,
    WORKERS_ADMIN,
    WORKERS_ROUTES_WRITE,
    ZONE_ID_KEY,
    account_resource,
    delete_token,
    dns_token_name,
    find_token,
    list_of_objects,
    lookup_token_name,
    mint_token,
    policy,
    roll_token,
    session_for,
    workers_token_name,
    zone_resource,
)
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.fork import read_fork
from itinerarywatch_setup.providers import (
    CLOUDFLARE,
    CLOUDFLARE_OWNER_TOKEN,
    CLOUDFLARE_TOKENS_PAGE,
)
from itinerarywatch_setup.stages import StageReport, StageState

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping

    from itinerarywatch_setup.cloudflare_tokens import CloudflareSession, Zone
    from itinerarywatch_setup.providers import Cloudflare
    from itinerarywatch_setup.stages import Context

STAGE_NAME = STAGE_RECORD
# The steps, as a refusal names them.
WORKER_STEP = "cloudflare-worker"
TOKENS_STEP = "cloudflare-tokens"
SECRETS_STEP = "cloudflare-secrets"
# The fork's secrets (docs/setup-by-hand.md 4.3 and 4.4).
DNS_SECRET = "CLOUDFLARE_API_TOKEN"  # noqa: S105 - A secret's name, no secret.
WORKERS_SECRET = "CLOUDFLARE_WORKERS_TOKEN"  # noqa: S105 - A secret's name, no secret.
ACCOUNT_SECRET = "CLOUDFLARE_ACCOUNT_ID"  # noqa: S105 - A secret's name, no secret.
# The record's keys for a token's secret: the token's id, and whether its value was set.
TOKEN_ID_SUFFIX = "_token_id"  # noqa: S105 - A key's suffix, no token.
SET_SUFFIX = "_set"
# The `deploy` stage's record and its key that says this instance deployed its Worker
# (E0.10-T03-S01 writes it; D179, 5).
DEPLOY_STAGE = "deploy"
WEB_WORKER_DEPLOYED = "web_worker_deployed"
# The run's last line: the owner deletes the token they made after the whole setup (D168).
LAST_WORD = (
    "Once the whole setup is done, you MUST delete the Cloudflare token you made for the command:"
    f" {CLOUDFLARE_TOKENS_PAGE}, in Cloudflare's dashboard (D168)."
)


def token_id_key(secret: str) -> str:
    """Return the record's key for the id of the token in `secret`."""
    return f"{secret}{TOKEN_ID_SUFFIX}"


def set_key(secret: str) -> str:
    """Return the record's key that marks `secret` as set."""
    return f"{secret}{SET_SUFFIX}"


@dataclass(frozen=True)
class DeployToken:
    """One of the deploy's two tokens: the secret it goes into, its name and its policies.

    Attributes:
        secret: The fork's secret.
        name: The token's name, for the instance's domain.
        describe: What it may do, for the plan.
        policies: Its policies, given the zone and the permission groups' ids.
        groups: The permission groups it needs, by name.
    """

    secret: str
    name: str
    describe: str
    policies: Callable[[Zone, dict[str, str]], list[dict[str, object]]]
    groups: tuple[str, ...]


def deploy_tokens(domain: str) -> tuple[DeployToken, DeployToken]:
    """Return the deploy's DNS token and Workers token for `domain`, in order (D168; D179, 2).

    The DNS token holds DNS Write on the zone only (docs/setup-by-hand.md 4.3). The Workers token
    holds Workers Admin on the account and Workers Routes Write on the zone, and no DNS permission
    (docs/setup-by-hand.md 4.4): Admin, since the first deploy creates the Worker and the teardown
    deletes it with this token (D190, 1), which Workers Editor cannot do
    (https://developers.cloudflare.com/workers/authorization/workers/). Neither expires.
    """
    return (
        DeployToken(
            secret=DNS_SECRET,
            name=dns_token_name(domain),
            describe="DNS Write on the zone",
            policies=lambda zone, ids: [
                policy([ids[DNS_WRITE]], [zone_resource(zone.zone_id)]),
            ],
            groups=(DNS_WRITE,),
        ),
        DeployToken(
            secret=WORKERS_SECRET,
            name=workers_token_name(domain),
            describe="Workers Admin on the account and Workers Routes Write on the zone",
            policies=lambda zone, ids: [
                policy([ids[WORKERS_ADMIN]], [account_resource(zone.account_id)]),
                policy([ids[WORKERS_ROUTES_WRITE]], [zone_resource(zone.zone_id)]),
            ],
            groups=(WORKERS_ADMIN, WORKERS_ROUTES_WRITE),
        ),
    )


def _set_secret(context: Context, secret: str, value: str, repo: str) -> None:
    # The value goes on `gh secret set`'s standard input only (D168), and MUST NOT reach a
    # message even if `gh` were to echo it.
    try:
        context.providers.gh.secret_set(secret, value, repo, step=SECRETS_STEP)
    except ProviderRefused as error:
        words = error.words.replace(value, "<value>") if value else error.words
        raise ProviderRefused(error.provider, error.step, words) from None


def _settled(record: Mapping[str, object], token: DeployToken, found: Mapping[str, object]) -> bool:
    # A deploy token is left as it is only when it is active and the record marks its secret set
    # for this very token.
    return (
        found.get("status") == ACTIVE
        and record.get(set_key(token.secret)) is True
        and record.get(token_id_key(token.secret)) == found.get("id")
    )


class CloudflareStage:
    """`cloudflare`: the zone, the Worker's name, and the deploy's two tokens in the fork (D167)."""

    name: str = STAGE_NAME
    summary: str = (
        "Find the zone, mint the tokens and put the deploy's two into the fork's secrets."
    )
    description: str = (
        f"Check the Cloudflare token you give, {CLOUDFLARE_OWNER_TOKEN}: it sees exactly one"
        " account, the instance's, and is active there.\n"
        "Then mint a read-only token for 15 minutes, which finds the domain's zone, seen once, and"
        " whether a Worker of web_worker_name is another instance's.\n"
        "Then mint the deploy's two tokens, itinerarywatch-dns <domain> and itinerarywatch-workers"
        " <domain>, once each, and put them into the fork's secrets CLOUDFLARE_API_TOKEN and"
        " CLOUDFLARE_WORKERS_TOKEN with CLOUDFLARE_ACCOUNT_ID; no token's value is shown.\n"
        "Run again, it finds the tokens by name and mints none twice. Delete the token you made"
        " for the command once the whole setup is done."
    )

    # The checks.

    def check(self, context: Context) -> None:
        """Check the owner's token, find the zone once, and check the Worker's name (D181, D221).

        It changes nothing but minting the command's own read-only lookup token.

        Raises:
            CheckRefused: The token is not the one to use (`account_id`), the zone is not seen
                exactly once, or a Worker of `web_worker_name` is another instance's.
            ProviderRefused: Cloudflare refused.
        """
        self._reads(context, session_for(context))

    def _reads(self, context: Context, session: CloudflareSession) -> Zone:
        session.account_id()
        zone = session.zone()
        self.check_worker(context, session.lookup(), zone)
        return zone

    def check_worker(self, context: Context, lookup: Cloudflare, zone: Zone) -> None:
        """Refuse a Worker of the name that is not this instance's (D179, 5).

        Raises:
            CheckRefused: The Worker is there, and neither serves the domain nor was deployed by
                this instance.
            ProviderRefused: Cloudflare refused a read.
        """
        # D179 (5): no Worker of the name; or the domain is its custom domain; or this instance
        # deployed it, by the `deploy` stage's record.
        worker = context.values.web_worker_name
        domain = context.values.domain
        # Cloudflare's page marks this list deprecated, and still documents it; it is the one
        # list of an account's Workers by name that the lookup token's Workers Content Read-Only
        # reads.
        answer = lookup.get(f"/accounts/{zone.account_id}/workers/scripts", step=WORKER_STEP)
        scripts = list_of_objects(answer, "the Workers", step=WORKER_STEP)
        if not any(script.get("id") == worker for script in scripts):
            return
        if context.saved.stages.get(DEPLOY_STAGE, {}).get(WEB_WORKER_DEPLOYED) is True:
            return
        answer = lookup.get(
            f"/accounts/{zone.account_id}/workers/domains",
            step=WORKER_STEP,
            params={"hostname": domain},
        )
        domains = list_of_objects(answer, "the Workers' custom domains", step=WORKER_STEP)
        if any(
            entry.get("hostname") == domain and entry.get("service") == worker for entry in domains
        ):
            return
        # Not this instance's: the refusal names the custom domains the Worker does serve.
        answer = lookup.get(
            f"/accounts/{zone.account_id}/workers/domains",
            step=WORKER_STEP,
            params={"service": worker},
        )
        served = sorted(
            str(entry["hostname"])
            for entry in list_of_objects(answer, "the Workers' custom domains", step=WORKER_STEP)
            if entry.get("service") == worker and isinstance(entry.get("hostname"), str)
        )
        serves = (
            f"it serves {', '.join(served)}, not {domain}"
            if served
            else f"it serves no custom domain, and not {domain}"
        )
        message = (
            f"A Worker named {worker} is in the Cloudflare account, and it is not this instance's:"
            f" {serves}. Choose another web_worker_name, then run the command again."
        )
        raise CheckRefused(message)

    # The plan.

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        domain = context.values.domain
        lines = [
            (
                f"Check the Cloudflare token you give, {CLOUDFLARE_OWNER_TOKEN}: it sees exactly"
                " one account, the one the saved file records if it records one, and is active"
                " there."
            ),
            (
                f"Mint the read-only token {lookup_token_name(domain)} for 15 minutes, after"
                " deleting this domain's earlier ones of that name."
            ),
            f"Find the zone {domain}, seen exactly once, and record its id and the account's.",
            (
                f"Check that a Worker named {context.values.web_worker_name}, if there is one, is"
                " this instance's."
            ),
            "Read the fork's name from the clone's origin and gh.",
        ]
        lines.extend(
            f"Mint {token.name} ({token.describe}, with no expiry) unless it exists, and put it"
            f" into the fork's secret {token.secret}; roll it first if the secret is not marked"
            " set, or delete it and mint it anew if it is not active."
            for token in deploy_tokens(domain)
        )
        lines.append(f"Set the fork's secret {ACCOUNT_SECRET} to the account's id.")
        lines.append(LAST_WORD)
        return lines

    # The run.

    def run(self, context: Context) -> None:
        """Read as `check` does, then mint and set the deploy's tokens and the account's id.

        Raises:
            CheckRefused: A check refused, the fork is not one, or a token's name is held twice.
            ProviderRefused: Cloudflare or GitHub refused.
        """
        session = session_for(context)
        zone = self._reads(context, session)
        record = context.record(STAGE_NAME)
        record[ZONE_ID_KEY] = zone.zone_id
        record[ACCOUNT_ID_KEY] = zone.account_id
        # Saved before a token is minted, so that a run killed after a mint still leaves the account
        # that holds the token, which the teardown compares with its own token's (D223, 1).
        context.save()
        context.out.line(f"Found the zone {context.values.domain}, once.")
        fork = read_fork(context)
        for token in deploy_tokens(context.values.domain):
            self._deploy_token(context, session, zone, token, fork.full_name)
        if record.get(set_key(ACCOUNT_SECRET)) != zone.account_id:
            _set_secret(context, ACCOUNT_SECRET, zone.account_id, fork.full_name)
            record[set_key(ACCOUNT_SECRET)] = zone.account_id
            context.save()
            context.out.line(f"Set the fork's secret {ACCOUNT_SECRET}.")
        context.out.line(LAST_WORD)

    def _deploy_token(
        self,
        context: Context,
        session: CloudflareSession,
        zone: Zone,
        token: DeployToken,
        repo: str,
    ) -> None:
        owner = session.owner()
        account_id = session.account_id()
        domain = context.values.domain
        record = context.record(STAGE_NAME)
        found = find_token(owner, account_id, token.name, step=TOKENS_STEP)
        # The found token's id and name, while it is one to roll.
        existing: tuple[str, str] | None = None
        if found is not None:
            found_id = found.get("id")
            found_name = found.get("name")
            if not isinstance(found_id, str) or not found_id or not isinstance(found_name, str):
                message = f"Its answer about the token {token.name!r} lacks its id."
                raise ProviderRefused(CLOUDFLARE, TOKENS_STEP, message)
            if _settled(record, token, found):
                context.out.line(
                    f"The token {token.name} is there, and the fork's secret {token.secret} is set."
                )
                return
            if found.get("status") != ACTIVE:
                # A disabled token is not brought back by a new value: it is deleted, by its own
                # name only (the guard), and minted anew below. An expired one is not listed
                # here, since `find_token` does not ask for it (D205), and the deploy's tokens
                # carry no expiry; it is not found, and a new one is minted below.
                delete_token(
                    owner, account_id, found_id, found_name, domain=domain, step=TOKENS_STEP
                )
                context.out.line(f"Deleted the token {token.name}, which was not active.")
            else:
                existing = (found_id, found_name)
        if existing is None:
            ids = session.permission_ids(list(token.groups), step=TOKENS_STEP)
            token_id, value = mint_token(
                owner,
                account_id,
                token.name,
                token.policies(zone, ids),
                expires_on=None,
                step=TOKENS_STEP,
            )
            done = f"Made the token {token.name} and set the fork's secret {token.secret}."
        else:
            # Active, and its secret not marked set for it: a new value, set again.
            token_id, found_name = existing
            value = roll_token(
                owner, account_id, token_id, found_name, domain=domain, step=TOKENS_STEP
            )
            done = f"Rolled the token {token.name} and set the fork's secret {token.secret}."
        # The id first, so that a run stopped before the secret is set rolls it next time.
        record[token_id_key(token.secret)] = token_id
        record[set_key(token.secret)] = False
        context.save()
        _set_secret(context, token.secret, value, repo)
        record[set_key(token.secret)] = True
        context.save()
        context.out.line(done)

    # The state.

    def state(self, context: Context) -> StageReport:
        """Say whether the zone reads once, both tokens exist, and the three secrets are set.

        It reads, minting only the command's read-only lookup token (D181), and records nothing.

        Raises:
            CheckRefused: The owner's token is not the one to use, or a token's name is held twice.
            ProviderRefused: Cloudflare refused.
        """
        session = session_for(context)
        # Before the zone, so that a token of another account is refused rather than read as a
        # stage that is not done (D223, 1).
        account_id = session.account_id()
        try:
            zone = session.zone(fresh=True)
        except CheckRefused as error:
            return StageReport(self.name, StageState.NOT_DONE, str(error))
        owner = session.owner()
        record = context.saved.stages.get(STAGE_NAME, {})
        found: dict[str, dict[str, object]] = {}
        for token in deploy_tokens(context.values.domain):
            entry = find_token(owner, account_id, token.name, step=TOKENS_STEP)
            if entry is None:
                return self._not_done(f"The token {token.name} does not exist.")
            if entry.get("status") != ACTIVE:
                return self._not_done(f"The token {token.name} is not active.")
            found[token.secret] = entry
        for token in deploy_tokens(context.values.domain):
            if not _settled(record, token, found[token.secret]):
                return self._not_done(f"The fork's secret {token.secret} is not marked set.")
        if record.get(set_key(ACCOUNT_SECRET)) != zone.account_id:
            return self._not_done(f"The fork's secret {ACCOUNT_SECRET} is not marked set.")
        return StageReport(self.name, StageState.DONE)

    def _not_done(self, detail: str) -> StageReport:
        return StageReport(self.name, StageState.NOT_DONE, detail)


STAGE = CloudflareStage()
