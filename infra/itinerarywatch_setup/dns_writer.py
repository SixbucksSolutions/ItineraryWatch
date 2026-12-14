"""The DNS writer on Cloudflare's API, which every stage writes the instance's records through.

RFC 2119 keywords; the capitals are load-bearing. `dns.py` holds the protocol and the rules every
writer keeps; this is E0.10-T02-S02's, found by `lookup.py` as `make_dns_writer(context)`. D179
(3, 4) and D181 are its design:

- **Every record it writes carries the comment `MARK`, `itinerarywatch <domain>`, and is DNS
  only**, with an automatic TTL.
- **It MUST NOT change or delete a record whose comment is not exactly the mark.** A record it did
  not write whose content is already what is wanted is left as it is, and its id returned, **and
  is never marked or recorded as the instance's** (D179, 4), so that the teardown never deletes it.
  Any other record in the way is refused with exit 3, naming it.
- **It writes only the types that name, type and content carry whole** (`WRITABLE_TYPES`), and
  MUST refuse any other before it sends anything, rather than send a record Cloudflare rejects.
- **Every read and write goes through the command's own setup token** (D181), DNS Write on the
  instance's zone only, which its `CloudflareSession` mints at the first call; never through the
  owner's token, which only makes tokens.

Cloudflare's pages, read 2026-12-13:

- List: https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/list/
- Create: https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/create/
- Edit: https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/edit/
- Delete: https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/delete/
"""

from typing import TYPE_CHECKING

from itinerarywatch_setup.cloudflare_tokens import (
    CloudflareSession,
    list_pages,
    session_for,
)
from itinerarywatch_setup.errors import CheckRefused, CommandError, ProviderRefused
from itinerarywatch_setup.providers import CLOUDFLARE

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping
    from datetime import datetime

    from itinerarywatch_setup.dns import DnsWriterFactory
    from itinerarywatch_setup.stages import Context

__all__ = [
    "MARK",
    "CloudflareDnsWriter",
    "CloudflareSession",
    "make_dns_writer",
    "mark",
    "session_for",
]

# The comment on every record the instance writes, with its domain in place of `{domain}`:
# `itinerarywatch example.com`. `mark(domain)` fills it in.
MARK = "itinerarywatch {domain}"
CNAME = "CNAME"
TXT = "TXT"
# The types the create page describes by `content` alone, which is all the writer's interface
# carries: A, AAAA, CNAME, OPENPGPKEY, PTR and TXT. MX and URI also need `priority`, and CAA, CERT,
# DNSKEY, DS, HTTPS, LOC, NAPTR, SMIMEA, SRV, SSHFP, SVCB, TLSA and URI a `data` object. NS is
# carried by its content too, but is left out: no NS record MAY share its name with another type,
# a rule this writer does not check, and no step writes one.
WRITABLE_TYPES = frozenset({"A", "AAAA", CNAME, "OPENPGPKEY", "PTR", TXT})
# The automatic TTL (the create page: "Setting to 1 means 'automatic'").
AUTOMATIC_TTL = 1
# A page of records; the list takes far more, and a name holds few.
RECORDS_PER_PAGE = 100


def mark(domain: str) -> str:
    """Return the comment that marks a record as `domain`'s: `itinerarywatch <domain>`."""
    return MARK.format(domain=domain)


def _host(name: str) -> str:
    # A name or a CNAME's target, compared without case and without a trailing dot.
    return name.strip().rstrip(".").lower()


def _unquoted(content: str) -> str:
    # A TXT record's content, compared without the quotes around it.
    text = content.strip()
    if len(text) >= 2 and text.startswith('"') and text.endswith('"'):  # noqa: PLR2004 - Two quotes.
        return text[1:-1]
    return text


def same_content(record_type: str, have: str, want: str) -> bool:
    """Say whether a record's content is what is wanted, by the type's own comparison.

    A CNAME's target is compared without case and without a trailing dot, a TXT record's
    without the quotes around it, and any other exactly.

    A TXT over 255 characters is held by DNS as several quoted strings, which Cloudflare MAY give
    back as `"..." "..."`. That is not the same content here, so such a record of the command's
    would be patched on every run, and one that is not its own refused. No step writes one today:
    `_dmarc`'s is short.
    """
    kind = record_type.upper()
    if kind == CNAME:
        return _host(have) == _host(want)
    if kind == TXT:
        return _unquoted(have) == _unquoted(want)
    return have == want


def _field(record: Mapping[str, object], key: str) -> str:
    value = record.get(key)
    return value if isinstance(value, str) else ""


def _describe(record: Mapping[str, object]) -> str:
    return f"{_field(record, 'name')} {_field(record, 'type')} {_field(record, 'content')!r}"


class CloudflareDnsWriter:
    """A `dns.DnsWriter` on Cloudflare's API, through the command's own setup token (D181).

    Attributes:
        session: The run's Cloudflare session, which the `cloudflare` stage shares
            (`session_for`).
    """

    def __init__(self, context: Context, session: CloudflareSession) -> None:
        """Hold the run's context and session; nothing is called yet."""
        self._context = context
        self.session = session

    def __repr__(self) -> str:
        """Name the class, and nothing it holds: no token, and no context it MAY lack."""
        return "CloudflareDnsWriter()"

    @property
    def mark(self) -> str:
        """The comment on every record this writer writes."""
        return mark(self.session.domain)

    def _records_path(self) -> str:
        return f"/zones/{self.session.zone().zone_id}/dns_records"

    def _records(self, params: Mapping[str, str], *, step: str) -> list[dict[str, object]]:
        client = self.session.dns()
        return list_pages(
            client, self._records_path(), step=step, per_page=RECORDS_PER_PAGE, params=params
        )

    def _id(self, record: Mapping[str, object], *, step: str) -> str:
        record_id = record.get("id")
        if not isinstance(record_id, str) or not record_id:
            message = f"Its answer about the record {_describe(record)} lacks its id."
            raise ProviderRefused(CLOUDFLARE, step, message)
        return record_id

    def _right(self, record: Mapping[str, object], record_type: str, content: str) -> bool:
        return (
            same_content(record_type, _field(record, "content"), content)
            and record.get("proxied") is not True
        )

    def ensure_record(self, name: str, record_type: str, content: str, *, step: str) -> str:
        """Make the record, or leave it when it is already right, and return its id (D179, 4).

        Args:
            name: The record's full name, such as `_dmarc.example.com`.
            record_type: Its type, such as `CNAME` or `TXT`.
            content: Its content.
            step: The step, for a refusal's message.

        Only a CNAME clashes across types (D179, 4): a CNAME wanted where a record of another
        type is, or a record wanted where a CNAME is. Otherwise only records of the wanted type
        are compared, so a TXT the command did not write beside a wanted A record is left as it
        is.

        Raises:
            CommandError: The type is not one of `WRITABLE_TYPES`; nothing was sent.
            CheckRefused: A record of that name is in the way: a CNAME clash, or one of the wanted
                type that the instance did not write, with other content or proxied.
            ProviderRefused: Cloudflare refused.
        """
        kind = record_type.upper()
        if kind not in WRITABLE_TYPES:
            message = (
                f"The DNS writer cannot write the {kind} record {name}: Cloudflare needs more than"
                " a name, a type and content for it, such as an MX record's priority. It writes"
                f" only {', '.join(sorted(WRITABLE_TYPES))}; nothing was sent."
            )
            raise CommandError(message)
        own_mark = self.mark
        records = [
            record
            for record in self._records({"name": name}, step=step)
            if _host(_field(record, "name")) == _host(name)
        ]
        if kind == CNAME:
            clash = [record for record in records if _field(record, "type").upper() != CNAME]
        else:
            clash = [record for record in records if _field(record, "type").upper() == CNAME]
        if clash:
            self._refuse_clash(name, kind, clash[0], own=clash[0].get("comment") == own_mark)
        same_type = [record for record in records if _field(record, "type").upper() == kind]
        own = [record for record in same_type if record.get("comment") == own_mark]
        for record in own:
            if self._right(record, kind, content):
                return self._id(record, step=step)
        foreign = [record for record in same_type if record.get("comment") != own_mark]
        for record in foreign:
            if self._right(record, kind, content):
                # Already what is wanted, and not the command's: left, never marked (D179, 4).
                self._context.out.line(
                    f"Left the record {name} {kind}, which is already right and is not this"
                    " command's."
                )
                return self._id(record, step=step)
        if foreign:
            record = foreign[0]
            why = (
                "it is proxied"
                if same_content(kind, _field(record, "content"), content)
                else "it holds other content"
            )
            self._refuse(name, kind, record, why)
        if own:
            return self._edit(own[0], name, kind, content, step=step)
        return self._create(name, kind, content, step=step)

    def _refuse_clash(
        self, name: str, kind: str, record: Mapping[str, object], *, own: bool
    ) -> None:
        if own:
            message = (
                f"The record {_describe(record)} is in the zone, and this command wrote it for this"
                f" instance; a CNAME cannot share its name with another record, so the {kind}"
                f" record {name} cannot be written, and the command will not replace one of its"
                " own records with another type. Remove it in Cloudflare's dashboard, then run the"
                " command again."
            )
        else:
            message = (
                f"The record {_describe(record)} is in the zone, and this command did not write it;"
                f" a CNAME cannot share its name with another record, so the {kind} record {name}"
                " cannot be written. Remove it in Cloudflare's dashboard, or choose another value,"
                " then run the command again."
            )
        raise CheckRefused(message)

    def _refuse(self, name: str, kind: str, record: Mapping[str, object], why: str) -> None:
        message = (
            f"The record {_describe(record)} is in the zone, and this command did not write it:"
            f" {why}, so the {kind} record {name} cannot be written. Remove it in Cloudflare's"
            " dashboard, or choose another value, then run the command again."
        )
        raise CheckRefused(message)

    def _edit(
        self, record: Mapping[str, object], name: str, kind: str, content: str, *, step: str
    ) -> str:
        record_id = self._id(record, step=step)
        body = {"content": content, "proxied": False, "comment": self.mark}
        answer = self.session.dns().patch(
            f"{self._records_path()}/{record_id}", step=step, body=body
        )
        self._context.out.line(f"Brought the record {name} {kind} to its content.")
        return self._answered_id(answer, record_id)

    def _create(self, name: str, kind: str, content: str, *, step: str) -> str:
        body = {
            "name": name,
            "type": kind,
            "content": content,
            "ttl": AUTOMATIC_TTL,
            "proxied": False,
            "comment": self.mark,
        }
        answer = self.session.dns().post(self._records_path(), step=step, body=body)
        record_id = answer.get("id") if isinstance(answer, dict) else None
        if not isinstance(record_id, str) or not record_id:
            message = f"Its answer to making the record {name} {kind} lacks its id."
            raise ProviderRefused(CLOUDFLARE, step, message)
        self._context.out.line(f"Wrote the record {name} {kind}.")
        return record_id

    @staticmethod
    def _answered_id(answer: object, known: str) -> str:
        record_id = answer.get("id") if isinstance(answer, dict) else None
        return record_id if isinstance(record_id, str) and record_id else known

    def txt_records(self, name: str, *, step: str) -> tuple[str, ...]:
        """Return the content of every TXT record named `name` in the zone, whoever wrote it.

        One list call, filtered by `name` and `type=TXT` (the list page's query parameters), read
        across every page, with the setup token like every other call (D181). It changes nothing.
        Cloudflare gives a TXT record's content in quotes, and it is returned as given:
        `dns.ensure_dmarc`, which the `clerk` and `deploy` stages call, compares it unquoted.

        Raises:
            ProviderRefused: Cloudflare refused.
        """
        records = self._records({"name": name, "type": TXT}, step=step)
        return tuple(
            _field(record, "content")
            for record in records
            if _host(_field(record, "name")) == _host(name)
            and _field(record, "type").upper() == TXT
        )

    def delete_own_records(self, *, step: str) -> int:
        """Delete every record whose comment is exactly the mark, and no other.

        The list is asked for by `comment.exact`, and each answer's comment is checked again
        before its delete. A delete refused for a record no longer listed is a record already
        gone, such as one the owner deleted meanwhile (E0.10-T03-S02).

        Returns:
            How many records it deleted.

        Raises:
            ProviderRefused: Cloudflare refused.
        """
        own_mark = self.mark
        records = self._records({"comment.exact": own_mark}, step=step)
        deleted = 0
        for record in records:
            if record.get("comment") != own_mark:
                continue
            record_id = self._id(record, step=step)
            try:
                self.session.dns().delete(f"{self._records_path()}/{record_id}", step=step)
            except ProviderRefused:
                listed = self._records({"comment.exact": own_mark}, step=step)
                if any(each.get("id") == record_id for each in listed):
                    raise
                continue
            deleted += 1
            self._context.out.line(
                f"Deleted the record {_field(record, 'name')} {_field(record, 'type')}."
            )
        return deleted


def make_dns_writer(
    context: Context, *, now: Callable[[], datetime] | None = None
) -> CloudflareDnsWriter:
    """Return the DNS writer for the run, with a new `CloudflareSession` (`lookup.py`'s name).

    Args:
        context: The run's context.
        now: The wall clock for the session's tokens' expiry; the tests fix it.
    """
    return CloudflareDnsWriter(context, CloudflareSession(context, now=now))


# `dns.load_dns_writer_factory` casts what it loads, so mypy checks the writer against the
# `DnsWriter` protocol here instead: a method the protocol names and the writer lacks fails it.
_CHECKED: DnsWriterFactory = make_dns_writer
