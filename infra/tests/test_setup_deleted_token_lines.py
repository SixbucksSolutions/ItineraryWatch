"""The command says each earlier token of the domain's it deletes (E0.11-T01-S03; D205).

RFC 2119 keywords; the capitals are load-bearing. **Every token the command deletes is named in a
line**, so that a count of tokens made and a count of tokens gone can be read from what it printed
(v0.10's walk found four earlier tokens deleted by the teardown and none said). The rules checked:

- **Making its own token says one line for each earlier token of that name it deleted**, naming
  it, before the line that says the new one is made: in `setup`, in `status` and in the teardown,
  which all go through `CloudflareSession`.
- **A token that expired and could not be deleted is not said twice**: it has its own line (D205).
- **A line is printed as its token goes**: a later delete that is refused leaves it printed, and
  the refused token has none.
- **The deploy's Workers token that the teardown deletes because it is not active** is said too.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.cloudflare_tokens import CloudflareSession
from itinerarywatch_setup.errors import ProviderRefused
from itinerarywatch_setup.teardown_dns_and_worker import STEP as DNS_AND_WORKER
from itinerarywatch_setup.teardown_tokens import STEP as TOKENS
from tests.setup_rig import REQUIRED_FLAGS, TOKEN, hide_other_stages, invoke, make_rig
from tests.teardown_world import whole_instance
from tests.test_setup_cloudflare_tokens import (
    ACCOUNT_ID,
    LOOKUP_NAME,
    SETUP_NAME,
    WORKERS_NAME,
    CloudflareAccount,
    answer_github,
    assert_no_values,
    make_context,
    printed,
)

if TYPE_CHECKING:
    from pathlib import Path

DELETED = "Deleted an earlier token named {name}."


def _lines(context_text: str) -> list[str]:
    return context_text.splitlines()


@pytest.mark.parametrize(
    ("name", "made"), [(LOOKUP_NAME, "Made the read-only token"), (SETUP_NAME, "Made the token")]
)
def test_each_earlier_token_deleted_while_minting_is_said_before_the_made_line(
    tmp_path: Path, name: str, made: str
) -> None:
    """Two tokens of the name, one live and one expired: two lines, then `Made ...`."""
    account = CloudflareAccount()
    account.add_token(name)
    account.add_token(name, status="expired")
    context = make_context(tmp_path, account)
    session = CloudflareSession(context)
    if name == LOOKUP_NAME:
        session.lookup()
    else:
        session.dns()
    lines = _lines(printed(context))
    said = [i for i, line in enumerate(lines) if line == DELETED.format(name=name)]
    assert len(said) == 2  # noqa: PLR2004
    (made_at,) = [i for i, line in enumerate(lines) if line.startswith(made)]
    assert max(said) < made_at
    assert len(account.named(name)) == 1
    assert_no_values(account, printed(context))


def test_no_earlier_token_says_nothing_of_one(tmp_path: Path) -> None:
    """The first run of a domain deletes none, and says none deleted."""
    account = CloudflareAccount()
    context = make_context(tmp_path, account)
    CloudflareSession(context).lookup()
    assert "earlier token" not in printed(context)


def test_an_expired_token_cloudflare_will_not_delete_is_not_said_twice(tmp_path: Path) -> None:
    """D205's own line says it was not deleted, and the new line is for the one that was."""
    account = CloudflareAccount()
    stuck = account.add_token(LOOKUP_NAME, status="expired")
    account.undeletable.add(stuck.id)
    account.add_token(LOOKUP_NAME)
    context = make_context(tmp_path, account)
    CloudflareSession(context).lookup()
    text = printed(context)
    assert text.count(DELETED.format(name=LOOKUP_NAME)) == 1
    assert text.count(f"An expired token named {LOOKUP_NAME} was not deleted.") == 1


def test_a_token_deleted_before_a_refused_delete_is_said_and_the_refused_one_is_not(
    tmp_path: Path,
) -> None:
    """The run stops at the second delete, and the first token's line is already printed."""
    account = CloudflareAccount()
    account.add_token(LOOKUP_NAME)
    stuck = account.add_token(LOOKUP_NAME)
    account.undeletable.add(stuck.id)
    context = make_context(tmp_path, account)
    with pytest.raises(ProviderRefused):
        CloudflareSession(context).lookup()
    assert [record.id for record in account.named(LOOKUP_NAME)] == [stuck.id]
    assert _lines(printed(context)) == [DELETED.format(name=LOOKUP_NAME)]


def test_the_teardown_says_each_token_gone_before_a_refused_delete(tmp_path: Path) -> None:
    """The `tokens` step stops half-way: the first of two tokens of a name is said, once."""
    instance = whole_instance()
    instance.cloudflare.add_token(SETUP_NAME)
    stuck = instance.cloudflare.add_token(SETUP_NAME)
    instance.cloudflare.undeletable.add(stuck.id)
    context = instance.context(tmp_path)
    with pytest.raises(ProviderRefused):
        TOKENS.run(context)
    lines = _lines(printed(context))
    assert lines.count(f"Deleted the token {SETUP_NAME}.") == 1
    assert not any(LOOKUP_NAME in line for line in lines)
    for token_id in (*instance.cloudflare.tokens, ACCOUNT_ID):
        assert token_id not in printed(context)


def test_status_through_the_command_says_the_earlier_lookup_tokens_it_deleted(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`status --output json` has the line in its `lines`, before the lookup token is made."""
    hide_other_stages(monkeypatch, "cloudflare")
    rig = make_rig(tmp_path, fake_stages=False)
    account = CloudflareAccount(rig.cloudflare, owner_token=TOKEN)
    account.add_token(LOOKUP_NAME)
    answer_github(rig.runner)
    invoke(rig, ["--output", "json", "status", *REQUIRED_FLAGS])
    lines = rig.result()["lines"]
    assert isinstance(lines, list)
    said = DELETED.format(name=LOOKUP_NAME)
    made = [i for i, line in enumerate(lines) if line.startswith("Made the read-only token")]
    assert made
    # Each time it makes its token it deletes the earlier one first: the one found, then its own.
    assert [lines[i - 1] for i in made] == [said] * len(made)
    assert_no_values(account, json.dumps(rig.result()))


def test_the_teardown_says_the_workers_token_it_deletes_for_not_being_active(
    tmp_path: Path,
) -> None:
    """A disabled `itinerarywatch-workers` token is deleted, then made anew; both are said."""
    instance = whole_instance()
    (workers,) = instance.cloudflare.named(WORKERS_NAME)
    workers.status = "disabled"
    context = instance.context(tmp_path)
    DNS_AND_WORKER.run(context)
    lines = _lines(printed(context))
    deleted = f"Deleted the token {WORKERS_NAME}, which was not active."
    assert lines.count(deleted) == 1
    made = f"Made the token {WORKERS_NAME} again, to delete the Worker; the next step deletes it."
    assert lines.index(deleted) < lines.index(made)
