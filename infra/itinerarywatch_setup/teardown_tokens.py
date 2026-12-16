"""The teardown's `tokens` step: every Cloudflare token the command minted for this domain.

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 9.9, 4 as calls,
E0.10-T03-S02, within D168, D179 (2), D181 and D186:

- **It deletes exactly `cloudflare_tokens.own_token_names(domain)`**, through
  `delete_tokens_named`, which deletes a token only when its name is exactly one of them: the
  deploy's `itinerarywatch-dns <domain>` and `itinerarywatch-workers <domain>` first, then the
  command's own `itinerarywatch-setup <domain>` and `itinerarywatch-lookup <domain>`, which this
  very teardown MAY have minted, last. **A token of one of those names that has expired is
  deleted too**, since Cloudflare's list leaves it out unless asked with `include_expired` true
  (D205). **If Cloudflare refuses to delete one that has already expired, the step says so in a
  line naming it and why, and carries on**; `state()` lists expired tokens too, counts only live
  ones as left, and names an expired one it still sees. **No other token is ever deleted**,
  Terry's own bare names and another domain's included.
- **It needs the owner's token** (D168, D220), which only makes and deletes tokens. The teardown's
  first step, `check` (D223, 4), asked for it and verified it; this step takes it from the run's
  `CloudflareSession`, which refuses one for another account than the recorded one (D223, 1) even
  when this step is run alone: that account holds none of these tokens, and the step would forget
  them. **Every token it deletes is named in a line** (`_deleted`).
  **The owner MUST delete that token once the teardown is done**, and the step says so.
- **It runs after the account guard** (D168), and **is idempotent**: no token of a name is
  success. **Once they are gone, the `cloudflare` stage's record is removed** (D176).

Cloudflare's pages: the tokens' list and delete, as `cloudflare_tokens` cites them.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    TokensDeleted,
    delete_tokens_named,
    dns_token_name,
    lookup_token_name,
    session_for,
    setup_token_name,
    tokens_named,
    workers_token_name,
)
from itinerarywatch_setup.providers import CLOUDFLARE_TOKENS_PAGE
from itinerarywatch_setup.stage_cloudflare import STAGE_NAME as CLOUDFLARE_STAGE
from itinerarywatch_setup.stages import StageReport, StageState
from itinerarywatch_setup.undo import forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context

STEP_NAME = "tokens"
TOKENS_STEP = "teardown-tokens"
LAST_WORD = (
    "You MUST now delete the Cloudflare token you made for the command:"
    f" {CLOUDFLARE_TOKENS_PAGE}, in Cloudflare's dashboard (D168)."
)


def names_in_order(domain: str) -> tuple[str, ...]:
    """Return the domain's own token names in the order they are deleted: the command's last."""
    return (
        dns_token_name(domain),
        workers_token_name(domain),
        setup_token_name(domain),
        lookup_token_name(domain),
    )


def _deleted(name: str, result: TokensDeleted) -> str | None:
    """Say what was deleted of `name`, or `None` when only an expired token was left, said so."""
    if result.deleted == 1:
        return f"Deleted the token {name}."
    if result.deleted > 1:
        return f"Deleted the {result.deleted} tokens {name}."
    return None if result.kept else f"There is no token named {name}."


@dataclass
class TokensStep:
    """`tokens`: delete this domain's four tokens, and no other."""

    name: str = STEP_NAME
    summary: str = "Delete the Cloudflare tokens the command minted."

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        names = ", ".join(names_in_order(context.values.domain))
        return [
            "Check that the AWS account is the one the saved file records.",
            f"Delete every token named exactly one of: {names}; and no other token.",
            "Remove the cloudflare stage's record from the saved file.",
            LAST_WORD,
        ]

    def run(self, context: Context) -> None:
        """Delete the domain's own tokens, the command's own last, then forget the stage's record.

        Raises:
            CheckRefused: The account guard refused, or the owner's token is not the one to use.
            ProviderRefused: Cloudflare refused.
        """
        guard(context)
        session = session_for(context)
        owner = session.owner()
        account_id = session.account_id()
        domain = context.values.domain
        for name in names_in_order(domain):
            result = delete_tokens_named(
                owner, account_id, name, domain=domain, step=TOKENS_STEP, say=context.out.line
            )
            line = _deleted(name, result)
            if line is not None:
                context.out.line(line)
        forget_stage(context, CLOUDFLARE_STAGE)
        context.out.line(LAST_WORD)

    def state(self, context: Context) -> StageReport:
        """Say whether any of the domain's own tokens is left, reading only (D205).

        It lists with `include_expired` true, and counts a token as left unless its `status` is
        `expired`: an expired token alone leaves the step done, and is only named in the detail.
        """
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        session = session_for(context)
        owner = session.owner()
        account_id = session.account_id()
        left: list[str] = []
        expired: list[str] = []
        for name in names_in_order(context.values.domain):
            found = tokens_named(owner, account_id, name, step=TOKENS_STEP, include_expired=True)
            if any(token.get("status") != "expired" for token in found):
                left.append(name)
            elif found:
                expired.append(name)
        if left:
            return report(self.name, f"The tokens left: {', '.join(left)}.")
        if expired:
            # An expired token can do nothing, so the step is done; the detail only names it.
            detail = f"An expired token is still listed: {', '.join(expired)}."
            return StageReport(self.name, StageState.DONE, detail)
        return report(self.name, None)


STEP = TokensStep()
