"""The teardown's `tokens` step: every Cloudflare token the command minted for this domain.

RFC 2119 keywords; the capitals are load-bearing. docs/setup.md 9.9, 4 as calls, E0.10-T03-S02,
within D168, D179 (2), D181 and D186:

- **It deletes exactly `cloudflare_tokens.own_token_names(domain)`**, through
  `delete_tokens_named`, which deletes a token only when its name is exactly one of them: the
  deploy's `itinerarywatch-dns <domain>` and `itinerarywatch-workers <domain>` first, then the
  command's own `itinerarywatch-setup <domain>` and `itinerarywatch-lookup <domain>`, which this
  very teardown MAY have minted, last. **No other token is ever deleted**, Terry's own bare names
  and another domain's included.
- **It needs the owner's "Create additional tokens" token again** (D168), which only makes and
  deletes tokens; **the owner MUST delete that token once the teardown is done**, and the step
  says so.
- **It runs after the account guard** (D168), and **is idempotent**: no token of a name is
  success. **Once they are gone, the `cloudflare` stage's record is removed** (D176).

Cloudflare's pages: the tokens' list and delete, as `cloudflare_tokens` cites them.
"""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    delete_tokens_named,
    dns_token_name,
    lookup_token_name,
    setup_token_name,
    tokens_named,
    workers_token_name,
)
from itinerarywatch_setup.stage_cloudflare import STAGE_NAME as CLOUDFLARE_STAGE
from itinerarywatch_setup.undo import forget_stage, guard, guard_report, report

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context, StageReport

STEP_NAME = "tokens"
TOKENS_STEP = "teardown-tokens"
LAST_WORD = (
    "You MUST now delete the token you made from the Create additional tokens template: My"
    " Profile, then API Tokens, in Cloudflare's dashboard (D168)."
)


def names_in_order(domain: str) -> tuple[str, ...]:
    """Return the domain's own token names in the order they are deleted: the command's last."""
    return (
        dns_token_name(domain),
        workers_token_name(domain),
        setup_token_name(domain),
        lookup_token_name(domain),
    )


@dataclass(frozen=True)
class TokensStep:
    """`tokens`: delete this domain's four tokens, and no other."""

    name: str = STEP_NAME
    summary: str = "Delete the Cloudflare tokens the command minted."

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        names = ", ".join(names_in_order(context.values.domain))
        return [
            "Check that the AWS account is the one the saved file records.",
            "Ask for the Cloudflare token from the Create additional tokens template again.",
            f"Delete every token named exactly one of: {names}; and no other token.",
            "Remove the cloudflare stage's record from the saved file.",
            LAST_WORD,
        ]

    def run(self, context: Context) -> None:
        """Delete the domain's own tokens, the command's own last, then forget the stage's record.

        Raises:
            CheckRefused: The account guard refused.
            ProviderRefused: Cloudflare refused.
        """
        guard(context)
        owner = context.providers.cloudflare()
        domain = context.values.domain
        for name in names_in_order(domain):
            count = delete_tokens_named(owner, name, domain=domain, step=TOKENS_STEP)
            context.out.line(
                f"Deleted the token {name}." if count else f"There is no token named {name}."
            )
        forget_stage(context, CLOUDFLARE_STAGE)
        context.out.line(LAST_WORD)

    def state(self, context: Context) -> StageReport:
        """Say whether any of the domain's own tokens is left, reading only."""
        refused = guard_report(context, self.name)
        if refused is not None:
            return refused
        owner = context.providers.cloudflare()
        left = [
            name
            for name in names_in_order(context.values.domain)
            if tokens_named(owner, name, step=TOKENS_STEP)
        ]
        return report(self.name, f"The tokens left: {', '.join(left)}." if left else None)


STEP = TokensStep()
