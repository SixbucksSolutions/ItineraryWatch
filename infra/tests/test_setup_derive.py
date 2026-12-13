"""Tests of how the owner's values and what the command finds become the instance's 17 keys.

RFC 2119 keywords; the capitals are load-bearing (D167, E0.10-T01-S01). The result MUST be the
17 keys of `ITINERARYWATCH_INSTANCE` and no other, and MUST pass the instance's own check; the
frame adds no check of its own for a derived value.
"""

import dataclasses
import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_infra.config import INSTANCE_KEYS, OPTIONAL_INSTANCE_KEYS, parse_instance
from itinerarywatch_setup.clerk_keys import publishable_key
from itinerarywatch_setup.derive import PLACEHOLDER_DERIVED, DerivedValues, derive_instance
from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.exit_codes import ExitCode
from tests.instance import EXAMPLE
from tests.setup_rig import owner_values

if TYPE_CHECKING:
    from itinerarywatch_setup.values import OwnerValues

# What the command finds, in plainly false values: `instance.example.json`'s own.
DERIVED = DerivedValues(
    github_repository=str(EXAMPLE["githubRepository"]),
    github_owner_id=str(EXAMPLE["githubOwnerId"]),
    github_repository_id=str(EXAMPLE["githubRepositoryId"]),
    cloudflare_zone_id=str(EXAMPLE["cloudflareZoneId"]),
    api_certificate_id=str(EXAMPLE["apiCertificateId"]),
    clerk_frontend_api_origin="https://clerk.example.com",
    clerk_public_key=str(EXAMPLE["clerkPublicKey"]),
)


def _derive(
    values: OwnerValues | None = None, derived: DerivedValues = DERIVED
) -> dict[str, object]:
    return derive_instance(values or owner_values(), derived)


def test_the_result_is_the_instances_17_keys_in_order_then_the_worker_name() -> None:
    """D167's 17 keys, then the one optional key, `webWorkerName`, always (E0.10-T01-S03)."""
    result = _derive()
    assert len(INSTANCE_KEYS) == 17  # noqa: PLR2004 - D167's own count.
    assert OPTIONAL_INSTANCE_KEYS == ("webWorkerName",)
    assert list(result) == [*INSTANCE_KEYS, "webWorkerName"]
    assert result["webWorkerName"] == "itinerarywatch-web"


def test_the_worker_name_is_the_owners_and_passes_the_instances_check() -> None:
    """The owner's `web_worker_name` becomes `webWorkerName`, which `parse_instance` reads."""
    result = _derive(owner_values(web_worker_name="example-web"))
    assert result["webWorkerName"] == "example-web"
    assert parse_instance(json.dumps(result)).web_worker_name == "example-web"


def test_each_value_is_derived_as_the_epic_has_it() -> None:
    """docs/epics/v0.10.md, "The owner's values" and "Derived, never asked for"."""
    result = _derive(
        owner_values(
            api_subdomain="gateway",
            sender_name="news",
            check_time="08:15",
            bootstrap_qualifier="exq",
            aws_region="eu-west-3",
            web_worker_name="example-web",
        )
    )
    assert result == {
        "domain": "example.com",
        "apiDomainName": "gateway.example.com",
        "webOrigin": "https://example.com",
        "clerkIssuer": "https://clerk.example.com",
        "clerkPublicKey": EXAMPLE["clerkPublicKey"],
        "clerkPublishableKey": "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k",
        "clerkFrontendApiOrigin": "https://clerk.example.com",
        "emailDomain": "example.com",
        "emailSender": "news@example.com",
        "awsRegion": "eu-west-3",
        "checkerScheduleTime": "08:15",
        "apiCertificateId": EXAMPLE["apiCertificateId"],
        "cloudflareZoneId": EXAMPLE["cloudflareZoneId"],
        "githubRepository": EXAMPLE["githubRepository"],
        "githubOwnerId": EXAMPLE["githubOwnerId"],
        "githubRepositoryId": EXAMPLE["githubRepositoryId"],
        "bootstrapQualifier": "exq",
        "webWorkerName": "example-web",
    }


def test_the_defaults_derive_the_generic_names() -> None:
    """D147, 6: the defaults `api` and `summaries` are the usual names, no instance's."""
    result = _derive()
    assert result["apiDomainName"] == "api.example.com"
    assert result["emailSender"] == "summaries@example.com"
    assert result["checkerScheduleTime"] == "09:00"
    assert result["bootstrapQualifier"] == "iwatch"


def test_the_issuer_and_the_frontend_origin_are_clerks_origin() -> None:
    """The issuer is the Frontend API's origin as Clerk gives it, not made from the domain."""
    derived = dataclasses.replace(DERIVED, clerk_frontend_api_origin="https://clerk.a.example.com")
    result = _derive(derived=derived)
    assert result["clerkIssuer"] == "https://clerk.a.example.com"
    assert result["clerkFrontendApiOrigin"] == "https://clerk.a.example.com"
    # docs/research/clerk-setup.md S9 and S10: the key is the host's, its padding removed.
    assert result["clerkPublishableKey"] == publishable_key("clerk.a.example.com")


def test_the_result_passes_the_instances_own_check() -> None:
    """The text a deploy sets as `ITINERARYWATCH_INSTANCE` is accepted by `parse_instance`."""
    parsed = parse_instance(json.dumps(_derive()))
    assert parsed.domain == "example.com"
    assert parsed.email_sender == "summaries@example.com"
    assert parsed.cloudflare_zone_id == EXAMPLE["cloudflareZoneId"]


def test_the_placeholder_derived_values_pass_the_check_too() -> None:
    """`check_values` derives with the placeholders, which MUST therefore be valid."""
    result = derive_instance(owner_values(), PLACEHOLDER_DERIVED)
    assert list(result) == [*INSTANCE_KEYS, *OPTIONAL_INSTANCE_KEYS]
    parse_instance(json.dumps(result))


@pytest.mark.parametrize(
    ("change", "key"),
    [
        ({"cloudflare_zone_id": "not-a-zone-id"}, "cloudflareZoneId"),
        ({"cloudflare_zone_id": "0123456789ABCDEF0123456789ABCDEF"}, "cloudflareZoneId"),
        (
            {"api_certificate_id": "arn:aws:acm:eu-west-1:000000000000:certificate/x"},
            "apiCertificateId",
        ),
        ({"github_repository": "example-owner"}, "githubRepository"),
        ({"github_owner_id": "12ab"}, "githubOwnerId"),
        ({"github_repository_id": "0"}, "githubRepositoryId"),
        # The issuer is checked first, and is the same origin.
        ({"clerk_frontend_api_origin": "http://clerk.example.com"}, "clerkIssuer"),
        (
            {"clerk_public_key": "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----"},
            "clerkPublicKey",
        ),
    ],
)
def test_a_derived_value_the_instance_refuses_is_a_refused_check(
    change: dict[str, str], key: str
) -> None:
    """The instance's check on a found value stops the command (exit 3), naming the key."""
    derived = dataclasses.replace(DERIVED, **change)
    with pytest.raises(CheckRefused) as stop:
        _derive(derived=derived)
    assert stop.value.code == ExitCode.REFUSED
    assert key in str(stop.value)
