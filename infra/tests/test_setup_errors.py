"""Tests of the setup command's exit codes and errors (D167, E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. Each exit code is the command's own: 0 done,
2 usage, 3 refused by a check, 4 waiting on the world, 5 waiting on the owner, 6 a provider
refused, and 1 for anything else, including a stage not built yet.
"""

import pytest

from itinerarywatch_setup.errors import (
    CheckRefused,
    CommandError,
    NotBuilt,
    ProviderRefused,
    UsageError,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.exit_codes import ExitCode


def test_the_exit_codes_are_the_epics() -> None:
    """docs/epics/v0.10.md: 0 done, 2 usage, 3 refused, 4 world, 5 owner, 6 provider."""
    assert {code.name: int(code) for code in ExitCode} == {
        "DONE": 0,
        "FAILED": 1,
        "USAGE": 2,
        "REFUSED": 3,
        "WAITING_ON_WORLD": 4,
        "WAITING_ON_OWNER": 5,
        "PROVIDER_REFUSED": 6,
    }


@pytest.mark.parametrize(
    ("error", "code"),
    [
        (UsageError("A flag is missing."), ExitCode.USAGE),
        (CheckRefused("A check refused."), ExitCode.REFUSED),
        (NotBuilt("Not built yet."), ExitCode.FAILED),
        (WaitingOnWorld("dns", "The records are not there yet."), ExitCode.WAITING_ON_WORLD),
        (WaitingOnOwner("ses-link", "Click SES's link."), ExitCode.WAITING_ON_OWNER),
        (ProviderRefused("Cloudflare", "zone", "A made-up refusal."), ExitCode.PROVIDER_REFUSED),
    ],
)
def test_each_error_carries_its_exit_code(error: CommandError, code: ExitCode) -> None:
    """The command exits with the error's `.code`, so each error MUST carry its own."""
    assert isinstance(error, CommandError)
    assert error.code == code


def test_a_waiting_error_carries_its_step_and_message() -> None:
    """D167: "it MUST say which step", so the step and the owner's words are kept."""
    world = WaitingOnWorld("clerk-dns", "Clerk's records are not there yet.")
    assert world.step == "clerk-dns"
    assert str(world) == "Clerk's records are not there yet."
    owner = WaitingOnOwner("ses-link", "Click the link in SES's email.")
    assert owner.step == "ses-link"
    assert str(owner) == "Click the link in SES's email."


def test_a_provider_refusal_keeps_the_providers_words_verbatim() -> None:
    """The provider's own words, lower case and all, are what the owner reads."""
    words = "the zone is not active (code 1049)"
    error = ProviderRefused("Cloudflare", "zone lookup", words)
    assert (error.provider, error.step, error.words) == ("Cloudflare", "zone lookup", words)
    assert words in str(error)
    assert str(error)[0].isupper()
