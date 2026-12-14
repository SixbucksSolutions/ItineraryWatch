"""The teardown's `dns-and-worker` step: the DNS records the command wrote, and the Worker.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.9's first two items as calls,
E0.10-T03-S02, within D179 (5), D186 and D190 (1):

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
- **It runs after the account guard** (D168), and **is idempotent**: no record of the command's
  and no Worker is success. **Once both are gone, the `deploy` stage's record is removed** (D176).

Cloudflare's pages, read 2026-12-13: the Workers' list and custom domains as `stage_cloudflare`
cites them, and the delete,
https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/delete/
(`DELETE /accounts/{account_id}/workers/scripts/{script_name}`, with an optional `force`).
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    delete_token,
    find_token,
    list_of_objects,
    mint_token,
    roll_token,
    session_for,
    workers_token_name,
)
from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.stage_cloudflare import ACTIVE, DEPLOY_STAGE, deploy_tokens
from itinerarywatch_setup.stage_cloudflare import STAGE as CLOUDFLARE_STAGE
from itinerarywatch_setup.undo import forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.cloudflare_tokens import CloudflareSession, Zone
    from itinerarywatch_setup.providers import Cloudflare
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "dns-and-worker"
DNS_STEP = "teardown-dns"
WORKER_STEP = "teardown-worker"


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
    try:
        CLOUDFLARE_STAGE._check_worker(context, session.lookup(), zone)  # noqa: SLF001 - D179, 5.
    except CheckRefused as refusal:
        return str(refusal)
    return None


def workers_token_value(context: Context, session: CloudflareSession) -> str:
    """Return a value of the deploy's Workers token, held in memory only (D190, 1).

    An active token of its name is rolled; one that is not active is deleted, and one that is gone
    minted anew, with the `cloudflare` stage's own policies for it.

    Raises:
        CheckRefused: Two tokens hold its name.
        ProviderRefused: Cloudflare refused.
    """
    owner = session.owner()
    domain = context.values.domain
    name = workers_token_name(domain)
    found = find_token(owner, name, step=WORKER_STEP)
    if found is not None:
        token_id = found.get("id")
        if isinstance(token_id, str) and token_id:
            if found.get("status") == ACTIVE:
                return roll_token(owner, token_id, name, domain=domain, step=WORKER_STEP)
            delete_token(owner, token_id, name, domain=domain, step=WORKER_STEP)
    token = deploy_tokens(domain)[1]
    ids = session.permission_ids(list(token.groups), step=WORKER_STEP)
    _, value = mint_token(
        owner, token.name, token.policies(session.zone(), ids), expires_on=None, step=WORKER_STEP
    )
    context.out.line(
        f"Made the token {name} again, to delete the Worker; the next step deletes it."
    )
    return value


@dataclass(frozen=True)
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
                f"Delete every DNS record of the zone {domain} whose comment is exactly"
                f" 'itinerarywatch {domain}', and no other."
            ),
            (
                f"Delete the Worker {worker}, only if it is this instance's, with the token"
                f" {workers_token_name(domain)}, rolled or made again; leave any other Worker."
            ),
            "Remove the deploy stage's record from the saved file.",
        ]

    def run(self, context: Context) -> None:
        """Delete the command's own DNS records, then this instance's Worker.

        Raises:
            CheckRefused: The account guard refused, or the zone is not seen exactly once.
            ProviderRefused: Cloudflare refused.
        """
        guard(context)
        context.dns().delete_own_records(step=DNS_STEP)
        context.out.line(f"Deleted the DNS records this command wrote in {context.values.domain}.")
        self._worker(context)
        forget_stage(context, DEPLOY_STAGE)

    def _worker(self, context: Context) -> None:
        worker = context.values.web_worker_name
        session = session_for(context)
        zone = session.zone()
        if not worker_exists(context, session.lookup(), zone):
            context.out.line(f"There is no Worker named {worker}.")
            return
        why = not_own_worker(context, session, zone)
        if why is not None:
            context.out.line(f"Left the Worker {worker}, which is not this instance's: {why}")
            return
        value = workers_token_value(context, session)
        client = session.owner().with_token(value)
        try:
            client.delete(f"/accounts/{zone.account_id}/workers/scripts/{worker}", step=WORKER_STEP)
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
        zone = session.zone(fresh=True)
        worker = context.values.web_worker_name
        if worker_exists(context, session.lookup(), zone) and (
            not_own_worker(context, session, zone) is None
        ):
            return report(self.name, f"The Worker {worker} is still there.")
        return report(self.name, None)


STEP = DnsAndWorkerStep()
