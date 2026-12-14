"""Tests of the setup command's DNS writer (E0.10-T02-S02, D179 3 and 4, D181).

RFC 2119 keywords; the capitals are load-bearing. Every request goes to `CloudflareAccount`
(`test_setup_cloudflare_tokens.py`), which answers in Cloudflare's documented shapes and refuses a
call made with a token that lacks the right, so that a write with the owner's create-tokens token,
or with the lookup token, stops the test. The DNS records' shapes are the list, create, edit and
delete pages' (https://developers.cloudflare.com/api/resources/dns/subresources/records/).

The rules checked (docs/epics/v0.10.md, "Rules for every story"; itinerarywatch_setup/dns.py):

- **Every record the writer makes carries the comment `itinerarywatch <domain>`**, and is DNS only.
- **It MUST NOT change or delete a record it did not write**; one that is already exactly what is
  wanted is left as it is, and never marked.
- **Every call it makes carries the command's own setup token**, minted at its first call.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.dns import ensure_dmarc
from itinerarywatch_setup.errors import (
    CheckRefused,
    CommandError,
    ProviderRefused,
    WaitingOnOwner,
)
from tests.test_setup_cloudflare_tokens import (
    DNS_PAGE,
    DOMAIN,
    GROUP_IDS,
    LOOKUP_NAME,
    MARK,
    OTHER_DOMAIN,
    SETUP_MINUTES,
    SETUP_NAME,
    ZONE_ID,
    ZONE_KEY,
    CloudflareAccount,
    as_dict,
    assert_expires_in,
    assert_no_values,
    assert_run_leaks_nothing,
    grants,
    make_context,
    make_runner,
    printed,
    wanted,
)

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.dns import DnsWriter
    from itinerarywatch_setup.stages import Context
    from tests.setup_fakes import CloudflareRequest

API = f"api.{DOMAIN}"
TARGET = "d1111example.cloudfront.example.net"
DMARC = f"_dmarc.{DOMAIN}"
STEP = "clerk"
DNS_RECORDS = f"/zones/{ZONE_ID}/dns_records"


def _writer(tmp_path: Path, account: CloudflareAccount) -> tuple[Context, DnsWriter]:
    context = make_context(tmp_path, account)
    return context, context.dns()


def _dns_writes(account: CloudflareAccount) -> list[CloudflareRequest]:
    return [request for request in account.writes() if request.path.startswith(DNS_RECORDS)]


def test_the_writer_calls_nothing_until_it_is_asked_to_write(tmp_path: Path) -> None:
    """D181: the lookup token is minted at the first Cloudflare call, and the writer makes none."""
    account = CloudflareAccount()
    _, writer = _writer(tmp_path, account)
    assert writer is not None
    assert account.fake.requests == []


def test_a_new_record_is_made_with_the_mark_dns_only_and_the_setup_token(tmp_path: Path) -> None:
    """A record none holds is created: name, type, content, TTL 1 (automatic), not proxied, mark.

    https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/create/
    """
    account = CloudflareAccount()
    context, writer = _writer(tmp_path, account)
    made = writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    (record,) = account.records[ZONE_ID]
    assert made == record["id"]
    (sent,) = _dns_writes(account)
    assert (sent.method, sent.path) == ("POST", DNS_RECORDS)
    assert sent.body == {
        "name": API,
        "type": "CNAME",
        "content": TARGET,
        "ttl": 1,
        "proxied": False,
        "comment": MARK,
    }
    account.assert_who_asked()
    assert account.role_of(sent.authorization) == SETUP_NAME
    assert_run_leaks_nothing(account, context, make_runner())


def test_the_first_write_mints_the_lookup_token_then_the_setup_token(tmp_path: Path) -> None:
    """D181: lookup (reads, 15 minutes), the zone by name, then the setup token (DNS Write, 2 h).

    The setup token writes DNS on the instance's own zone only, and expires two hours ahead.
    """
    account = CloudflareAccount()
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    (setup_body,) = account.minted(SETUP_NAME)
    assert grants(setup_body) == wanted((ZONE_KEY, "DNS Write"))
    assert_expires_in(setup_body, SETUP_MINUTES)
    (lookup_body,) = account.minted(LOOKUP_NAME)
    writing = {
        GROUP_IDS[name] for name in ("DNS Write", "Workers Scripts Write", "Workers Routes Write")
    }
    assert {group for _, _, group in grants(lookup_body)}.isdisjoint(writing)
    sent = [(request.method, request.path) for request in account.fake.requests]
    lookup_at = sent.index(("POST", "/user/tokens"))
    zone_at = sent.index(("GET", "/zones"))
    setup_at = len(sent) - 1 - sent[::-1].index(("POST", "/user/tokens"))
    dns_at = sent.index(("POST", DNS_RECORDS))
    assert lookup_at < zone_at < setup_at < dns_at


def test_earlier_lookup_and_setup_tokens_of_the_domain_are_deleted_before_minting(
    tmp_path: Path,
) -> None:
    """D179 (3) and D181: only this domain's own, by exact name, and each before its new one."""
    account = CloudflareAccount()
    old_lookup = account.add_token(LOOKUP_NAME)
    old_setup = account.add_token(SETUP_NAME)
    bystanders = [
        account.add_token(name)
        for name in (
            "itinerarywatch-setup",
            "itinerarywatch-lookup",
            f"itinerarywatch-setup {OTHER_DOMAIN}",
            f"itinerarywatch-lookup {OTHER_DOMAIN}",
            f"{SETUP_NAME} extra",
        )
    ]
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    deleted = [request.path for request in account.requests("DELETE", "/user/tokens")]
    assert sorted(deleted) == sorted(
        [f"/user/tokens/{old_lookup.id}", f"/user/tokens/{old_setup.id}"]
    )
    assert all(token.id in account.tokens for token in bystanders)
    assert len(account.named(SETUP_NAME)) == 1
    assert len(account.named(LOOKUP_NAME)) == 1
    order = [(request.method, request.path) for request in account.fake.requests]
    posts = [
        index
        for index, (method, path) in enumerate(order)
        if (method, path) == ("POST", "/user/tokens")
    ]
    setup_post = posts[-1]
    assert order.index(("DELETE", f"/user/tokens/{old_setup.id}")) < setup_post
    assert order.index(("DELETE", f"/user/tokens/{old_lookup.id}")) < posts[0]
    account.assert_who_asked()


def test_the_setup_token_is_minted_once_for_many_writes(tmp_path: Path) -> None:
    """One token serves every write of the process, and no write is made with another."""
    account = CloudflareAccount()
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    assert len(account.minted(SETUP_NAME)) == 1
    assert len(account.minted(LOOKUP_NAME)) == 1
    assert len([request for request in account.requests("GET") if request.path == "/zones"]) == 1
    account.assert_who_asked()


def test_a_zone_the_lookup_token_does_not_see_is_refused_with_what_to_do(tmp_path: Path) -> None:
    """No zone named for the domain: exit 3, naming the domain and saying to add it."""
    account = CloudflareAccount()
    account.zones.clear()
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    assert DOMAIN in str(stop.value)
    assert stop.value.code == 3  # noqa: PLR2004
    assert account.minted(SETUP_NAME) == []
    assert _dns_writes(account) == []


# A record that is the command's own: its comment is the mark.


def test_a_record_of_its_own_that_is_right_is_left(tmp_path: Path) -> None:
    """Content equal, not proxied, marked: no write; its id is returned (D179, 4)."""
    account = CloudflareAccount()
    own = account.add_record(API, "CNAME", TARGET, comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(API, "CNAME", TARGET, step=STEP) == own["id"]
    assert _dns_writes(account) == []


@pytest.mark.parametrize(
    ("held", "asked"),
    [
        ("D1111EXAMPLE.cloudfront.example.net", TARGET),
        (TARGET, "D1111EXAMPLE.cloudfront.example.net"),
        (TARGET, f"{TARGET}."),
        (f"{TARGET}.", TARGET),
    ],
    ids=["held-upper-case", "asked-upper-case", "asked-trailing-dot", "held-trailing-dot"],
)
def test_a_cnames_target_is_compared_without_case_and_without_a_trailing_dot(
    tmp_path: Path, held: str, asked: str
) -> None:
    """Spec: a CNAME's target is compared case-insensitively, with no trailing dot."""
    account = CloudflareAccount()
    own = account.add_record(API, "CNAME", held, comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(API, "CNAME", asked, step=STEP) == own["id"]
    assert _dns_writes(account) == []


def test_a_record_of_its_own_with_other_content_is_patched(tmp_path: Path) -> None:
    """The content, `proxied` false and the mark are sent to the record's id.

    https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/edit/
    """
    account = CloudflareAccount()
    own = account.add_record(API, "CNAME", "old.example.net", comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(API, "CNAME", TARGET, step=STEP) == own["id"]
    (sent,) = _dns_writes(account)
    assert (sent.method, sent.path) == ("PATCH", f"{DNS_RECORDS}/{own['id']}")
    body = as_dict(sent.body)
    assert body["content"] == TARGET
    assert body["proxied"] is False
    assert body["comment"] == MARK
    assert own["content"] == TARGET
    account.assert_who_asked()


def test_a_record_of_its_own_that_is_proxied_is_patched_to_dns_only(tmp_path: Path) -> None:
    """The writer is DNS only, never proxied (docs/research/clerk-setup.md, S18)."""
    account = CloudflareAccount()
    own = account.add_record(API, "CNAME", TARGET, comment=MARK, proxied=True)
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    (sent,) = _dns_writes(account)
    assert sent.method == "PATCH"
    assert as_dict(sent.body)["proxied"] is False
    assert own["proxied"] is False


def test_a_txt_is_compared_without_its_surrounding_quotes(tmp_path: Path) -> None:
    """Cloudflare gives a TXT's content quoted; both texts are compared without quotes."""
    account = CloudflareAccount()
    own = account.add_record(DMARC, "TXT", '"v=DMARC1; p=none"', comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP) == own["id"]
    assert writer.ensure_record(DMARC, "TXT", '"v=DMARC1; p=none"', step=STEP) == own["id"]
    assert _dns_writes(account) == []


def test_a_txt_of_its_own_with_other_text_is_patched(tmp_path: Path) -> None:
    """A different TXT is the same case as a different CNAME target."""
    account = CloudflareAccount()
    own = account.add_record(DMARC, "TXT", '"v=DMARC1; p=reject"', comment=MARK)
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    (sent,) = _dns_writes(account)
    assert (sent.method, sent.path) == ("PATCH", f"{DNS_RECORDS}/{own['id']}")


# A record the command did not write.


@pytest.mark.parametrize(
    "comment", [None, "Terry's own", f"itinerarywatch {OTHER_DOMAIN}", f"{MARK} "]
)
def test_a_record_it_did_not_write_that_is_already_right_is_left_and_not_marked(
    tmp_path: Path, comment: str | None
) -> None:
    """D179 (4): its id is returned; it is never patched, so never marked as the command's."""
    account = CloudflareAccount()
    foreign = account.add_record(API, "CNAME", TARGET, comment=comment)
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(API, "CNAME", TARGET, step=STEP) == foreign["id"]
    assert _dns_writes(account) == []
    assert foreign["comment"] == comment
    writer.delete_own_records(step=STEP)
    assert account.requests("DELETE", DNS_RECORDS) == []
    assert foreign in account.records[ZONE_ID]


def test_a_foreign_txt_that_differs_only_in_its_quotes_is_right_and_left(tmp_path: Path) -> None:
    """The quotes are Cloudflare's, so a foreign TXT of the same text is the wanted one."""
    account = CloudflareAccount()
    foreign = account.add_record(DMARC, "TXT", '"v=DMARC1; p=none"')
    _, writer = _writer(tmp_path, account)
    assert writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP) == foreign["id"]
    assert _dns_writes(account) == []


@pytest.mark.parametrize("comment", [None, "Terry's own", f"itinerarywatch {OTHER_DOMAIN}"])
def test_a_record_it_did_not_write_with_other_content_is_refused_naming_it(
    tmp_path: Path, comment: str | None
) -> None:
    """D179 (4): exit 3, naming the record's name, type and content; nothing is changed."""
    account = CloudflareAccount()
    account.add_record(API, "CNAME", "theirs.example.org", comment=comment)
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    message = str(stop.value)
    assert API in message
    assert "CNAME" in message
    assert "theirs.example.org" in message
    assert stop.value.code == 3  # noqa: PLR2004
    assert message[:1].isupper()
    assert _dns_writes(account) == []


def test_a_foreign_txt_with_other_text_is_refused(tmp_path: Path) -> None:
    """The same rule for a TXT: a different text of that name that the command did not write."""
    account = CloudflareAccount()
    account.add_record(DMARC, "TXT", '"v=DMARC1; p=reject"')
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    assert "v=DMARC1; p=reject" in str(stop.value)
    assert _dns_writes(account) == []


def test_a_cname_wanted_where_another_type_is_is_refused(tmp_path: Path) -> None:
    """D179 (4): a CNAME clashes with any other record of that name."""
    account = CloudflareAccount()
    account.add_record(API, "TXT", '"hello"')
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    assert API in str(stop.value)
    assert "TXT" in str(stop.value)
    assert _dns_writes(account) == []


def test_a_record_wanted_where_a_cname_is_is_refused(tmp_path: Path) -> None:
    """D179 (4): any record clashes with a CNAME of that name."""
    account = CloudflareAccount()
    account.add_record(DMARC, "CNAME", "elsewhere.example.net")
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    assert "CNAME" in str(stop.value)
    assert "elsewhere.example.net" in str(stop.value)
    assert _dns_writes(account) == []


def test_a_foreign_record_of_another_type_beside_a_wanted_one_is_left(tmp_path: Path) -> None:
    """D179 (4) refuses only a CNAME clash across types: a TXT beside a wanted A is left alone.

    The A record is made with the mark, and the TXT is neither changed nor marked. The address
    is from RFC 5737's documentation range.
    """
    account = CloudflareAccount()
    theirs = account.add_record(DOMAIN, "TXT", '"v=spf1 -all"', comment="Terry's own")
    _, writer = _writer(tmp_path, account)
    made = writer.ensure_record(DOMAIN, "A", "192.0.2.10", step=STEP)
    (sent,) = _dns_writes(account)
    assert (sent.method, sent.path) == ("POST", DNS_RECORDS)
    assert as_dict(sent.body)["type"] == "A"
    assert as_dict(sent.body)["comment"] == MARK
    assert made != theirs["id"]
    assert theirs["comment"] == "Terry's own"
    assert theirs["content"] == '"v=spf1 -all"'


def test_a_second_dmarc_txt_with_other_text_is_still_refused(tmp_path: Path) -> None:
    """Of the wanted type, a record the command did not write with other content is refused."""
    account = CloudflareAccount()
    account.add_record(DMARC, "A", "192.0.2.20")
    account.add_record(DMARC, "TXT", '"v=DMARC1; p=quarantine"')
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    assert "p=quarantine" in str(stop.value)
    assert "192.0.2.20" not in str(stop.value)
    assert _dns_writes(account) == []


@pytest.mark.parametrize("record_type", ["MX", "mx", "SRV", "CAA", "URI", "NS", "HTTPS"])
def test_a_type_the_writer_cannot_carry_is_refused_before_anything_is_sent(
    tmp_path: Path, record_type: str
) -> None:
    """An MX needs a priority, others a `data` object, which name, type and content cannot carry.

    https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/create/
    The writer refuses such a type by name, with nothing sent: no token minted, no record listed.
    """
    account = CloudflareAccount()
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CommandError) as stop:
        writer.ensure_record(DOMAIN, record_type, "inbound.example.net", step=STEP)
    message = str(stop.value)
    assert record_type.upper() in message
    assert "nothing was sent" in message
    assert message[:1].isupper()
    assert not isinstance(stop.value, CheckRefused)
    assert account.fake.requests == []


@pytest.mark.parametrize("record_type", ["A", "AAAA", "CNAME", "OPENPGPKEY", "PTR", "TXT"])
def test_the_types_name_type_and_content_carry_are_written(
    tmp_path: Path, record_type: str
) -> None:
    """The create page's types of content alone are made, with the mark."""
    account = CloudflareAccount()
    _, writer = _writer(tmp_path, account)
    writer.ensure_record(f"x.{DOMAIN}", record_type, "made-up-content", step=STEP)
    (sent,) = _dns_writes(account)
    assert as_dict(sent.body)["type"] == record_type
    assert as_dict(sent.body)["comment"] == MARK


@pytest.mark.parametrize(("comment", "words"), [(None, "did not write"), (MARK, "wrote it")])
def test_a_cname_clash_says_whether_the_command_wrote_the_record_in_the_way(
    tmp_path: Path, comment: str | None, words: str
) -> None:
    """The clash's refusal is worded by whether the record in the way carries the mark."""
    account = CloudflareAccount()
    account.add_record(API, "TXT", '"hello"', comment=comment)
    _, writer = _writer(tmp_path, account)
    with pytest.raises(CheckRefused) as stop:
        writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    assert words in str(stop.value)
    assert _dns_writes(account) == []


def test_a_record_of_another_name_is_no_clash(tmp_path: Path) -> None:
    """Only records of the same name count: the listing is by name."""
    account = CloudflareAccount()
    account.add_record(f"www.{DOMAIN}", "CNAME", "elsewhere.example.net")
    account.add_record(DOMAIN, "TXT", '"hello"')
    _, writer = _writer(tmp_path, account)
    made = writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    assert made in {record["id"] for record in account.records[ZONE_ID]}
    listing = [
        request for request in account.requests("GET", DNS_RECORDS) if request.path == DNS_RECORDS
    ]
    assert listing
    assert all(request.params.get("name") == API for request in listing)


def test_a_cloudflare_refusal_is_exit_6_with_its_words_and_no_value(tmp_path: Path) -> None:
    """The record's create refused: Cloudflare's words, exit 6, the step, and no token value."""
    account = CloudflareAccount()
    account.fake.refuse(
        "POST", DNS_RECORDS, [(81058, "An identical record already exists.")], status=400
    )
    context, writer = _writer(tmp_path, account)
    with pytest.raises(ProviderRefused) as stop:
        writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    assert "An identical record already exists." in str(stop.value)
    assert stop.value.code == 6  # noqa: PLR2004
    assert_no_values(account, str(stop.value), repr(stop.value), repr(writer))
    assert_run_leaks_nothing(account, context, make_runner())


# `delete_own_records`.


def test_delete_own_records_deletes_only_the_marked_ones_across_pages(tmp_path: Path) -> None:
    """Every page is read first, then each marked record is deleted; no other is touched.

    More marked records than a page of 100 hold, so the list has a second page, with records that
    are not the command's among them.
    """
    account = CloudflareAccount()
    marked = [
        account.add_record(f"host{number}.{DOMAIN}", "CNAME", TARGET, comment=MARK)
        for number in range(DNS_PAGE + 30)
    ]
    others = [
        account.add_record(f"www.{DOMAIN}", "CNAME", TARGET),
        account.add_record(f"mail.{DOMAIN}", "TXT", '"hello"', comment="Terry's own"),
        account.add_record(
            f"x.{DOMAIN}", "CNAME", TARGET, comment=f"itinerarywatch {OTHER_DOMAIN}"
        ),
        account.add_record(f"y.{DOMAIN}", "CNAME", TARGET, comment=f"{MARK} and more"),
    ]
    _, writer = _writer(tmp_path, account)
    writer.delete_own_records(step=STEP)
    assert account.records[ZONE_ID] == others
    deleted = [
        request.path.rsplit("/", 1)[1] for request in account.requests("DELETE", DNS_RECORDS)
    ]
    assert sorted(deleted) == sorted(str(record["id"]) for record in marked)
    listings = [
        request for request in account.requests("GET", DNS_RECORDS) if request.path == DNS_RECORDS
    ]
    assert all(
        request.params.get("comment.exact", request.params.get("comment")) == MARK
        for request in listings
    )
    account.assert_who_asked()


def test_delete_own_records_checks_the_comment_again_on_what_it_is_given(tmp_path: Path) -> None:
    """Spec: it deletes each whose comment is exactly the mark, whatever a listing returned."""
    account = CloudflareAccount(sloppy_comment_filter=True)
    own = account.add_record(API, "CNAME", TARGET, comment=MARK)
    decoys = [
        account.add_record(f"a.{DOMAIN}", "CNAME", TARGET, comment=f"{MARK} and more"),
        account.add_record(f"b.{DOMAIN}", "CNAME", TARGET, comment=f"not {MARK}"),
    ]
    _, writer = _writer(tmp_path, account)
    writer.delete_own_records(step=STEP)
    assert own not in account.records[ZONE_ID]
    assert all(decoy in account.records[ZONE_ID] for decoy in decoys)
    deleted = [request.path for request in account.requests("DELETE", DNS_RECORDS)]
    assert deleted == [f"{DNS_RECORDS}/{own['id']}"]


def test_delete_own_records_with_none_to_delete_deletes_nothing(tmp_path: Path) -> None:
    """A teardown run again finds none, and makes no delete."""
    account = CloudflareAccount()
    account.add_record(API, "CNAME", TARGET)
    _, writer = _writer(tmp_path, account)
    writer.delete_own_records(step=STEP)
    assert account.requests("DELETE", DNS_RECORDS) == []
    assert len(account.records[ZONE_ID]) == 1


def test_delete_own_records_uses_the_setup_token_and_mints_it(tmp_path: Path) -> None:
    """A delete is a write: it carries the setup token, never the owner's or the lookup's."""
    account = CloudflareAccount()
    account.add_record(API, "CNAME", TARGET, comment=MARK)
    _, writer = _writer(tmp_path, account)
    writer.delete_own_records(step=STEP)
    assert len(account.minted(SETUP_NAME)) == 1
    for request in account.requests("DELETE", DNS_RECORDS):
        assert account.role_of(request.authorization) == SETUP_NAME
    account.assert_who_asked()


def test_a_run_of_the_writer_puts_no_token_value_in_its_bodies_or_its_records(
    tmp_path: Path,
) -> None:
    """No token value is in a DNS record's body, or in the saved record."""
    account = CloudflareAccount()
    context, writer = _writer(tmp_path, account)
    writer.ensure_record(API, "CNAME", TARGET, step=STEP)
    writer.ensure_record(DMARC, "TXT", "v=DMARC1; p=none", step=STEP)
    writer.delete_own_records(step=STEP)
    for request in _dns_writes(account):
        assert_no_values(account, json.dumps(request.body))
    assert_run_leaks_nothing(account, context, make_runner())


# `txt_records`, which `dns.ensure_dmarc` decides by (D184). The list page's `name` and `type`
# query parameters filter it, and a TXT record's content comes quoted:
# https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/list/


def _txt_listings(account: CloudflareAccount) -> list[CloudflareRequest]:
    return [
        request for request in account.requests("GET", DNS_RECORDS) if request.path == DNS_RECORDS
    ]


def test_txt_records_with_none_returns_none(tmp_path: Path) -> None:
    """No TXT record of the name: an empty tuple, and nothing written."""
    account = CloudflareAccount()
    account.add_record(f"www.{DOMAIN}", "TXT", '"v=DMARC1; p=none"')
    account.add_record(DMARC, "CNAME", TARGET)
    _, writer = _writer(tmp_path, account)
    assert writer.txt_records(DMARC, step=STEP) == ()
    assert _dns_writes(account) == []


def test_txt_records_asks_by_name_and_type_with_the_setup_token(tmp_path: Path) -> None:
    """One list call, by `name` and `type=TXT`, with the setup token; the content as given."""
    account = CloudflareAccount()
    account.add_record(DMARC, "TXT", '"v=DMARC1; p=none"', comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.txt_records(DMARC, step=STEP) == ('"v=DMARC1; p=none"',)
    (listing,) = _txt_listings(account)
    assert listing.params["name"] == DMARC
    assert listing.params["type"] == "TXT"
    assert account.role_of(listing.authorization) == SETUP_NAME
    assert _dns_writes(account) == []
    account.assert_who_asked()


def test_txt_records_reads_every_page(tmp_path: Path) -> None:
    """More records than a page holds: each page is read, and every record returned."""
    account = CloudflareAccount()
    contents = [f'"made-up {number}"' for number in range(DNS_PAGE + 5)]
    for content in contents:
        account.add_record(DMARC, "TXT", content)
    _, writer = _writer(tmp_path, account)
    assert writer.txt_records(DMARC, step=STEP) == tuple(contents)
    assert [request.params["page"] for request in _txt_listings(account)] == ["1", "2"]


def test_txt_records_returns_a_record_the_command_did_not_write(tmp_path: Path) -> None:
    """A read is whoever wrote it: the owner's record is returned beside the command's."""
    account = CloudflareAccount()
    account.add_record(DMARC, "TXT", '"v=DMARC1; p=reject"', comment="Terry's own")
    account.add_record(DMARC, "TXT", '"v=DMARC1; p=none"', comment=MARK)
    _, writer = _writer(tmp_path, account)
    assert writer.txt_records(DMARC, step=STEP) == ('"v=DMARC1; p=reject"', '"v=DMARC1; p=none"')


# `dns.ensure_dmarc` through the real writer (D184).


def test_ensure_dmarc_writes_clerks_value_marked_when_the_zone_has_none(tmp_path: Path) -> None:
    """No `_dmarc` TXT: the value is written with the mark, so that the teardown removes it."""
    account = CloudflareAccount()
    context, _ = _writer(tmp_path, account)
    ensure_dmarc(context, DMARC, "v=DMARC1; p=none;", step=STEP)
    (record,) = account.records[ZONE_ID]
    assert (record["name"], record["type"], record["content"]) == (
        DMARC,
        "TXT",
        "v=DMARC1; p=none;",
    )
    assert record["comment"] == MARK
    assert f"DMARC policy written: TXT {DMARC}." in printed(context)
    context.dns().delete_own_records(step=STEP)
    assert account.records[ZONE_ID] == []


def test_ensure_dmarc_leaves_a_quoted_policy_already_there(tmp_path: Path) -> None:
    """Cloudflare's quoted `"v=DMARC1; p=none"`, not the command's, is left and never marked."""
    account = CloudflareAccount()
    theirs = account.add_record(DMARC, "TXT", '"v=DMARC1; p=none"')
    context, _ = _writer(tmp_path, account)
    ensure_dmarc(context, DMARC, "v=DMARC1; p=none;", step=STEP)
    assert account.records[ZONE_ID] == [theirs]
    assert theirs["comment"] is None
    assert _dns_writes(account) == []
    assert f"DMARC policy already in the zone, left as it is: {DMARC}." in printed(context)


def test_ensure_dmarc_stops_for_another_txt_at_dmarc(tmp_path: Path) -> None:
    """A `_dmarc` TXT that is not a policy: exit 5, naming it, and nothing written."""
    account = CloudflareAccount()
    account.add_record(DMARC, "TXT", '"made-up-verification=1"')
    context, _ = _writer(tmp_path, account)
    with pytest.raises(WaitingOnOwner) as stop:
        ensure_dmarc(context, DMARC, "v=DMARC1; p=none;", step=STEP)
    assert '"made-up-verification=1"' in str(stop.value)
    assert _dns_writes(account) == []
