"""The teardown's `dns-and-worker` step: the DNS records the command wrote, and the Worker.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.9's first two items as
calls, E0.10-T03-S02, within D179 (5), D186 and D190 (1):

- **Only the records the command wrote are deleted**: those whose comment is exactly the mark,
  `itinerarywatch <domain>`, through the DNS writer's `delete_own_records` (D186). A record it
  left because it was already right, and every other record, stays (D179, 4).
- **The Worker is deleted only when it is this instance's by D179 (5)'s rule**, the `cloudflare`
  stage's own check: the `deploy` stage's record says this instance deployed it
  (`web_worker_deployed`), or the account's Workers custom domains hold the instance's domain
  with that Worker. **A Worker that is not this instance's is left**, and the step says so. **It
  is deleted without `force`.**
- **The Worker is deleted with the deploy's own token, `itinerarywatch-workers <domain>`** (D190,
  1): the token is rolled and its new value held in memory only; a token gone, or not active, is
  minted anew exactly as the `cloudflare` stage mints it. The `tokens` step then deletes it.
  **Before the roll, the fork's secret is marked as not set in the saved file**, since it then
  holds a dead value: a `setup` after a teardown stopped half-way sets it again.
- **What the owner already deleted by hand counts as undone** (D195, 2): a zone that is gone holds
  no records, and the Worker is then looked for in the account the `cloudflare` stage recorded, or
  skipped with a line saying so. **The owner's token MUST be for the recorded account** (D223, 1),
  which the teardown's first step, `check` (D223, 4), verifies before anything is deleted, and the
  session refuses otherwise here too, since this step MAY be run alone: it sees one account only,
  and another's holds no such zone. A record or a Worker gone between its read and its delete is
  gone, not a refusal.
- **It runs after the account guard** (D168), and **is idempotent**: no record of the command's
  and no Worker is success. **Once both are gone, the `deploy` stage's record is removed** (D176),
  **and so is the `aws` stage's**, since the certificate's validation record, which the `aws`
  stage wrote, is the last thing of that stage's to go.

Cloudflare's pages, read 2026-12-16: the Workers' list and custom domains as `stage_cloudflare`
cites them, and the delete, which accepts Workers Admin,
https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/delete/
(`DELETE /accounts/{account_id}/workers/scripts/{script_name}`, with an optional `force`).
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    ACCOUNT_ID_KEY,
    ACTIVE,
    Zone,
    delete_token,
    find_token,
    list_of_objects,
    mint_token,
    roll_token,
    session_for,
    workers_token_name,
)
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.providers import CLOUDFLARE_OWNER_TOKEN
from itinerarywatch_setup.stage_aws import STAGE_NAME as AWS_STAGE
from itinerarywatch_setup.stage_cloudflare import (
    DEPLOY_STAGE,
    WORKERS_SECRET,
    deploy_tokens,
    set_key,
)
from itinerarywatch_setup.stage_cloudflare import STAGE as CLOUDFLARE_STAGE
from itinerarywatch_setup.stage_cloudflare import STAGE_NAME as CLOUDFLARE_STAGE_NAME
from itinerarywatch_setup.undo import forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.cloudflare_tokens import CloudflareSession
    from itinerarywatch_setup.providers import Cloudflare
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "dns-and-worker"
DNS_STEP = "teardown-dns"
WORKER_STEP = "teardown-worker"


def zone_or_none(
    context: Context, session: CloudflareSession, *, fresh: bool = False
) -> Zone | None:
    """Return the instance's zone, or `None` when the token's account no longer shows it.

    Raises:
        CheckRefused: The zone is seen more than once, or the owner's token is not the one to use.
        ProviderRefused: Cloudflare refused.
    """
    domain = context.values.domain
    answer = session.lookup().get("/zones", step=DNS_STEP, params={"name": domain})
    zones = list_of_objects(answer, "the zones", step=DNS_STEP)
    if not any(str(zone.get("name", "")).lower() == domain for zone in zones):
        return None
    return session.zone(fresh=fresh)


def recorded_account(context: Context) -> Zone | None:
    """Return the account the `cloudflare` stage recorded, as a zone with no zone id, or `None`.

    Only its `account_id` is read: the Workers are the account's, not the zone's.
    """
    account_id = context.saved.stages.get(CLOUDFLARE_STAGE_NAME, {}).get(ACCOUNT_ID_KEY)
    if not isinstance(account_id, str) or not account_id:
        return None
    return Zone(zone_id="", account_id=account_id)


def worker_exists(context: Context, lookup: Cloudflare, zone: Zone) -> bool:
    """Say whether the account holds a Worker named `web_worker_name`, by the lookup token."""
    answer = lookup.get(f"/accounts/{zone.account_id}/workers/scripts", step=WORKER_STEP)
    scripts = list_of_objects(answer, "the Workers", step=WORKER_STEP)
    return any(script.get("id") == context.values.web_worker_name for script in scripts)


def not_own_worker(context: Context, session: CloudflareSession, zone: Zone) -> str | None:
    """Return why the Worker, which exists, is not this instance's, or `None` when it is.

    It is the `cloudflare` stage's own D179 (5) check, which passes for this instance's Worker
    and refuses any other, naming it and the domains it serves.
    """
    # Outside the `try`: a refusal of the owner's token is not one of the Worker.
    lookup = session.lookup()
    try:
        CLOUDFLARE_STAGE.check_worker(context, lookup, zone)  # D179, 5.
    except CheckRefused as refusal:
        return str(refusal)
    return None


def workers_token_value(
    context: Context, session: CloudflareSession, zone: Zone | None
) -> str | None:
    """Return a value of the deploy's Workers token, held in memory only (D190, 1).

    An active token of its name is rolled; one that is not active is deleted, and one that is gone
    minted anew, with the `cloudflare` stage's own policies for it. With the zone gone (`zone` is
    `None`) those policies cannot be made, and `None` is returned. **The roll ends the value the
    fork's secret holds, so the secret is first marked as not set** in the stage's record.

    Raises:
        CheckRefused: Two tokens hold its name.
        ProviderRefused: Cloudflare refused.
    """
    owner = session.owner()
    account_id = session.account_id()
    domain = context.values.domain
    name = workers_token_name(domain)
    found = find_token(owner, account_id, name, step=WORKER_STEP)
    if found is not None:
        token_id = found.get("id")
        if isinstance(token_id, str) and token_id:
            if found.get("status") == ACTIVE:
                record = context.saved.stages.get(CLOUDFLARE_STAGE_NAME)
                if record is not None:
                    record[set_key(WORKERS_SECRET)] = False
                    context.save()
                return roll_token(
                    owner, account_id, token_id, name, domain=domain, step=WORKER_STEP
                )
            delete_token(owner, account_id, token_id, name, domain=domain, step=WORKER_STEP)
            context.out.line(f"Deleted the token {name}, which was not active.")
    if zone is None:
        return None
    token = deploy_tokens(domain)[1]
    ids = session.permission_ids(list(token.groups), step=WORKER_STEP)
    _, value = mint_token(
        owner,
        account_id,
        token.name,
        token.policies(zone, ids),
        expires_on=None,
        step=WORKER_STEP,
    )
    context.out.line(
        f"Made the token {name} again, to delete the Worker; the next step deletes it."
    )
    return value


@dataclass
class DnsAndWorkerStep:
    """`dns-and-worker`: the command's own DNS records, then this instance's Worker."""

    name: str = STEP_NAME
    summary: str = "Delete the DNS records the command wrote, and the Worker."

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        domain = context.values.domain
        worker = context.values.web_worker_name
        return [
            "Check that the AWS account is the one the saved file records.",
            (
                "Use the Cloudflare token the `check` step asked for and verified: "
                f"{CLOUDFLARE_OWNER_TOKEN}, active and for the account the saved file records."
                " Run alone, this step asks for it."
            ),
            (
                f"Delete every DNS record of the zone {domain} whose comment is exactly"
                f" 'itinerarywatch {domain}', and no other; a zone already gone holds none."
            ),
            (
                f"Delete the Worker {worker}, only if it is this instance's, with the token"
                f" {workers_token_name(domain)}, rolled or made again; leave any other Worker."
            ),
            "Remove the deploy and aws stages' records from the saved file.",
        ]

    def run(self, context: Context) -> None:
        """Delete the command's own DNS records, then this instance's Worker.

        Raises:
            CheckRefused: The account guard refused, the owner's token is not the one to use, or
                the zone is seen more than once.
            ProviderRefused: Cloudflare refused.
        """
        guard(context)
        domain = context.values.domain
        session = session_for(context)
        zone = zone_or_none(context, session)
        if zone is None:
            context.out.line(
                f"The zone {domain} is gone from Cloudflare, so no DNS record of the command's is"
                " left."
            )
        else:
            count = context.dns().delete_own_records(step=DNS_STEP)
            context.out.line(
                f"Deleted {count} DNS record{'' if count == 1 else 's'} the command wrote in"
                f" {domain}."
                if count
                else f"No DNS record of the command's was left in {domain}."
            )
        self._worker(context, session, zone)
        forget_stage(context, DEPLOY_STAGE)
        forget_stage(context, AWS_STAGE)

    def _worker(self, context: Context, session: CloudflareSession, zone: Zone | None) -> None:
        worker = context.values.web_worker_name
        account = zone if zone is not None else recorded_account(context)
        if account is None:
            context.out.line(
                f"Skipped the Worker {worker}: the zone is gone and the saved file records no"
                " Cloudflare account to look in. Delete it by hand if it is there"
                " (docs/setup.md 5.3)."
            )
            return
        lookup = session.lookup()
        if not worker_exists(context, lookup, account):
            context.out.line(f"There is no Worker named {worker}.")
            return
        why = not_own_worker(context, session, account)
        if why is not None:
            context.out.line(f"Left the Worker {worker}, which is not this instance's: {why}")
            return
        value = workers_token_value(context, session, zone)
        if value is None:
            context.out.line(
                f"Skipped the Worker {worker}: the zone is gone, and so is the token"
                f" {workers_token_name(context.values.domain)}, which cannot be made again"
                " without it. Delete the Worker by hand (docs/setup.md 5.3)."
            )
            return
        client = session.owner().with_token(value)
        path = f"/accounts/{account.account_id}/workers/scripts/{worker}"
        try:
            client.delete(path, step=WORKER_STEP)
        except ProviderRefused:
            if worker_exists(context, lookup, account):
                raise
            context.out.line(f"The Worker {worker} is already gone.")
            return
        finally:
            client.close()
        context.out.line(f"Deleted the Worker {worker}.")

    def state(self, context: Context) -> StageReport:
        """Say whether this instance's Worker is gone; the DNS records are not read.

        It mints only the command's read-only lookup token (D181): reading the zone's records
        would need the setup token, which writes.
        """
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        session = session_for(context)
        zone = zone_or_none(context, session, fresh=True)
        account = zone if zone is not None else recorded_account(context)
        worker = context.values.web_worker_name
        if account is None:
            return report(self.name, None)
        if worker_exists(context, session.lookup(), account) and (
            not_own_worker(context, session, account) is None
        ):
            return report(self.name, f"The Worker {worker} is still there.")
        return report(self.name, None)


STEP = DnsAndWorkerStep()
