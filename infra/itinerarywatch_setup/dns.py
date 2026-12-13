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
"""

from typing import TYPE_CHECKING, Protocol, cast

from itinerarywatch_setup.errors import NotBuilt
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

    def delete_own_records(self, *, step: str) -> None:
        """Delete every record the instance wrote, and no other."""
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

    def delete_own_records(self, *, step: str) -> None:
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
