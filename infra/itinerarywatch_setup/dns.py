"""The DNS writer every stage writes the instance's records through (docs/epics/v0.10.md).

RFC 2119 keywords; the capitals are load-bearing. E0.10-T02-S02 builds it on Cloudflare's API, as
the module `itinerarywatch_setup.dns_writer` exposing `make_dns_writer(context)` (`lookup.py`);
until then the frame's placeholder stops the command when a stage asks to write. The rules every
writer MUST keep (docs/epics/v0.10.md, "Rules for every story"):

- **Every record it writes carries a comment naming it as the instance's**, and is DNS only,
  never proxied (docs/research/clerk-setup.md, S18).
- **It MUST NOT change or delete a record it did not write**, except that one Clerk marks
  `already_satisfied` is left as it is.
- **`ensure_record` is idempotent**: a record already right is left, and its id returned.
- **`txt_records` only reads**: it returns every TXT record of a name, whoever wrote it.
- **A zone's `_dmarc` is written only when the zone has none** (D184, `ensure_dmarc`): the
  `clerk` stage and E0.10-T03-S01's `deploy` stage both keep this one rule.
"""

from typing import TYPE_CHECKING, Protocol, cast

from itinerarywatch_setup.errors import NotBuilt, WaitingOnOwner
from itinerarywatch_setup.lookup import attribute, optional_module

if TYPE_CHECKING:
    from collections.abc import Callable

    from itinerarywatch_setup.stages import Context

DNS_WRITER_MODULE = "itinerarywatch_setup.dns_writer"
DNS_WRITER_FACTORY = "make_dns_writer"
DNS_WRITER_STORY = "E0.10-T02-S02"


class DnsWriter(Protocol):
    """Writes and deletes the instance's own DNS records in its zone."""

    def ensure_record(self, name: str, record_type: str, content: str, *, step: str) -> str:
        """Make the record, or leave it when it is already right, and return its id.

        Args:
            name: The record's full name, such as `_dmarc.example.com`.
            record_type: Its type, such as `CNAME` or `TXT`.
            content: Its content.
            step: The step, for a refusal's message.

        Raises:
            CheckRefused: A record of that name that the instance did not write is in the way.
            ProviderRefused: The provider refused.
        """
        ...

    def txt_records(self, name: str, *, step: str) -> tuple[str, ...]:
        """Return the content of every TXT record named `name` in the zone, whoever wrote it.

        A read, which changes nothing: `ensure_dmarc` decides by it, for the `clerk` stage and
        E0.10-T03-S01's `deploy` stage alike (D184). One list call filtered by name and type, read
        across every page, answers it.

        Args:
            name: The records' full name, such as `_dmarc.example.com`.
            step: The step, for a refusal's message.

        Raises:
            ProviderRefused: The provider refused.
        """
        ...

    def delete_own_records(self, *, step: str) -> int:
        """Delete every record the instance wrote, and no other; return how many it deleted."""
        ...


type DnsWriterFactory = Callable[[Context], DnsWriter]


class NotBuiltDnsWriter:
    """The placeholder until E0.10-T02-S02: every call stops the command."""

    def ensure_record(self, name: str, record_type: str, content: str, *, step: str) -> str:
        """Stop the command: the writer is not built yet.

        Raises:
            NotBuilt: Always.
        """
        del name, record_type, content
        message = f"The DNS writer is not built yet ({DNS_WRITER_STORY}), at the step {step}."
        raise NotBuilt(message)

    def txt_records(self, name: str, *, step: str) -> tuple[str, ...]:
        """Stop the command: the writer is not built yet.

        Raises:
            NotBuilt: Always.
        """
        del name
        message = f"The DNS writer is not built yet ({DNS_WRITER_STORY}), at the step {step}."
        raise NotBuilt(message)

    def delete_own_records(self, *, step: str) -> int:
        """Stop the command: the writer is not built yet.

        Raises:
            NotBuilt: Always.
        """
        message = f"The DNS writer is not built yet ({DNS_WRITER_STORY}), at the step {step}."
        raise NotBuilt(message)


def _not_built(context: Context) -> DnsWriter:
    del context
    return NotBuiltDnsWriter()


def load_dns_writer_factory() -> DnsWriterFactory:
    """Return `dns_writer.make_dns_writer` once E0.10-T02-S02 adds it, else the placeholder's."""
    module = optional_module(DNS_WRITER_MODULE)
    if module is None:
        return _not_built
    factory = attribute(module, DNS_WRITER_FACTORY)
    if not callable(factory):
        message = f"{DNS_WRITER_MODULE}.{DNS_WRITER_FACTORY} is not a function."
        raise TypeError(message)
    return cast("DnsWriterFactory", factory)


# A DMARC policy's record starts with its version tag (RFC 7489, 6.3 and 6.4).
DMARC_VERSION = "v=DMARC1"


def _txt_text(content: str) -> str:
    # A TXT record's content MAY come quoted, as a zone file writes it.
    return content.strip().strip('"').strip()


def ensure_dmarc(context: Context, name: str, value: str, *, step: str) -> None:
    """Write the zone's DMARC policy only when it has none (D184).

    The `clerk` stage and E0.10-T03-S01's `deploy` stage both call it. It reads the TXT records at
    `name` through the DNS writer:

    - **One DMARC policy, a record starting `v=DMARC1`, is left as it is**, whoever wrote it.
    - **With no TXT record there, `value` is written** through `ensure_record`, which marks it as
      the instance's, so that `teardown` removes it.
    - **Any other TXT record there stops the run with exit 5, naming it.** So do two DMARC
      policies, since a receiver then applies neither (RFC 7489, 6.6.3).

    Args:
        context: The run's context, whose DNS writer reads and writes.
        name: The record's full name, such as `_dmarc.example.com`.
        value: The policy to write when the zone has none.
        step: The step, for a refusal's message.

    Raises:
        WaitingOnOwner: A TXT record there is not a DMARC policy, or there are two policies.
    """
    found = context.dns().txt_records(name, step=step)
    others = [each for each in found if not _txt_text(each).startswith(DMARC_VERSION)]
    if others:
        named = "; ".join(f"TXT {name} {each}" for each in others)
        message = (
            f"The zone holds a TXT record at {name} that is not a DMARC policy: {named}. Remove"
            f" it, or make it the zone's one DMARC policy, starting {DMARC_VERSION}, then run the"
            " command again."
        )
        raise WaitingOnOwner(step, message)
    if len(found) > 1:
        named = "; ".join(f"TXT {name} {each}" for each in found)
        message = (
            f"The zone holds {len(found)} DMARC policies at {name}: {named}. A receiver applies"
            " none of them while there are several: keep one, then run the command again."
        )
        raise WaitingOnOwner(step, message)
    if found:
        context.out.line(f"DMARC policy already in the zone, left as it is: {name}.")
        return
    context.dns().ensure_record(name, "TXT", value, step=step)
    context.out.line(f"DMARC policy written: TXT {name}.")
