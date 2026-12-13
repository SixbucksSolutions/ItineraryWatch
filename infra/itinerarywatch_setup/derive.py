"""The 17 keys of `ITINERARYWATCH_INSTANCE`, derived from the owner's values (D167).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The owner's values" and
"Derived, never asked for") is the rule this follows: the owner gives a few values, and the
command derives every other key, from `gh`, Cloudflare, ACM and Clerk. **The 17 keys and their
checks are `itinerarywatch_infra.config`'s, and MUST NOT change here** (D167).
"""

import json
from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_infra.config import (
    INSTANCE_KEYS,
    KEY_API_CERTIFICATE_ID,
    KEY_API_DOMAIN,
    KEY_AWS_REGION,
    KEY_BOOTSTRAP_QUALIFIER,
    KEY_CHECKER_SCHEDULE_TIME,
    KEY_CLERK_FRONTEND_API_ORIGIN,
    KEY_CLERK_ISSUER,
    KEY_CLERK_PUBLIC_KEY,
    KEY_CLERK_PUBLISHABLE_KEY,
    KEY_CLOUDFLARE_ZONE_ID,
    KEY_DOMAIN,
    KEY_EMAIL_DOMAIN,
    KEY_EMAIL_SENDER,
    KEY_GITHUB_OWNER_ID,
    KEY_GITHUB_REPOSITORY,
    KEY_GITHUB_REPOSITORY_ID,
    KEY_WEB_ORIGIN,
    KEY_WEB_WORKER_NAME,
    OPTIONAL_INSTANCE_KEYS,
    InstanceError,
    parse_instance,
)
from itinerarywatch_setup.clerk_keys import publishable_key
from itinerarywatch_setup.errors import CheckRefused

if TYPE_CHECKING:
    from itinerarywatch_setup.values import OwnerValues

_HTTPS = "https://"


@dataclass(frozen=True)
class DerivedValues:
    """The instance's values the command finds or makes, never asked of the owner.

    Attributes:
        github_repository: The fork, `owner/name`, from `gh` and the clone's `origin`.
        github_owner_id: The fork's owner's numeric id, from `gh`.
        github_repository_id: The fork's numeric id, from `gh`.
        cloudflare_zone_id: The zone's id, from Cloudflare's API by the zone's name.
        api_certificate_id: The API's certificate's id, the UUID after `certificate/` in its ARN.
        clerk_frontend_api_origin: Clerk's Frontend API, such as `https://clerk.example.com`.
        clerk_public_key: Clerk's signing key in PEM, from its JWKS (`clerk_keys.pem_from_jwks`).
    """

    github_repository: str
    github_owner_id: str
    github_repository_id: str
    cloudflare_zone_id: str
    api_certificate_id: str
    clerk_frontend_api_origin: str
    clerk_public_key: str


# Plainly false values, for checking the owner's values before anything is derived; never
# deployed. The key is `instance.example.json`'s example key, which signs nothing of anyone's.
PLACEHOLDER_DERIVED = DerivedValues(
    github_repository="example-owner/itinerarywatch",
    github_owner_id="999999990001",
    github_repository_id="999999990002",
    cloudflare_zone_id="00000000000000000000000000000000",
    api_certificate_id="00000000-0000-4000-8000-000000000000",
    clerk_frontend_api_origin="https://clerk.example.com",
    clerk_public_key=(
        "-----BEGIN PUBLIC KEY-----\n"
        "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAxr3+jo9zU0JvghpEsJUL\n"
        "zCY3BQAeihVp6j0dKJw3eYiRigf4aKJqNbd9tWntSAkRkAjdDNYOUm+sX8+6bE7z\n"
        "5SNuF3c0KVa6LQAF3t3V8oJAyJTc4kYRS+kWXuJQnCmNXEyZLXzJgm3LXJsGD+FE\n"
        "HAOQAqoJQL2i/bOwSMWCzRYrnBvFCt8EGopW2Pr1Yzn5PAgNZdAT7fUt1ujZIE7e\n"
        "broD9+Tm38tsn0IFl7xNqsx/jYNCtRAYBbXnLQ7o9/6cHACi6hoYLGgIHimKMfhj\n"
        "q0omygE3UBsZjN+pQ9KEwdCnPzVuis6Ossqd0OnfM7FQ3kXiz9mNzCWhE5KOQLCz\n"
        "ZQIDAQAB\n"
        "-----END PUBLIC KEY-----\n"
    ),
)


def instance_values(values: OwnerValues, derived: DerivedValues) -> dict[str, object]:
    """Return the 17 keys in `INSTANCE_KEYS`' order, then `webWorkerName`, unchecked.

    `derive_instance` is the checked form; `values.check_values` calls this one so that it can
    name a refused value by the owner's key.
    """
    origin = derived.clerk_frontend_api_origin
    host = origin.removeprefix(_HTTPS)
    result: dict[str, object] = {
        KEY_DOMAIN: values.domain,
        KEY_API_DOMAIN: f"{values.api_subdomain}.{values.domain}",
        KEY_WEB_ORIGIN: f"{_HTTPS}{values.domain}",
        KEY_CLERK_ISSUER: origin,
        KEY_CLERK_PUBLIC_KEY: derived.clerk_public_key,
        KEY_CLERK_PUBLISHABLE_KEY: publishable_key(host),
        KEY_CLERK_FRONTEND_API_ORIGIN: origin,
        KEY_EMAIL_DOMAIN: values.domain,
        KEY_EMAIL_SENDER: f"{values.sender_name}@{values.domain}",
        KEY_AWS_REGION: values.aws_region,
        KEY_CHECKER_SCHEDULE_TIME: values.check_time,
        KEY_API_CERTIFICATE_ID: derived.api_certificate_id,
        KEY_CLOUDFLARE_ZONE_ID: derived.cloudflare_zone_id,
        KEY_GITHUB_REPOSITORY: derived.github_repository,
        KEY_GITHUB_OWNER_ID: derived.github_owner_id,
        KEY_GITHUB_REPOSITORY_ID: derived.github_repository_id,
        KEY_BOOTSTRAP_QUALIFIER: values.bootstrap_qualifier,
        KEY_WEB_WORKER_NAME: values.web_worker_name,
    }
    return {key: result[key] for key in (*INSTANCE_KEYS, *OPTIONAL_INSTANCE_KEYS)}


def derive_instance(values: OwnerValues, derived: DerivedValues) -> dict[str, object]:
    """Derive `ITINERARYWATCH_INSTANCE`'s 17 keys and `webWorkerName`, and check them.

    They are checked as the deploy and the web build will check them. The issuer and the Frontend
    API's origin are Clerk's origin; the publishable key is derived from its host by Clerk's rule
    (`clerk_keys.publishable_key`). `webWorkerName` is always written, from the owner's
    `web_worker_name`, so that the variable names the Worker even when it is the default
    (E0.10-T01-S03, D169).

    Args:
        values: The owner's values.
        derived: What the stages found or made.

    Returns:
        The 17 keys, in `INSTANCE_KEYS`' order, then `webWorkerName`, as
        `ITINERARYWATCH_INSTANCE` holds them.

    Raises:
        CheckRefused: `itinerarywatch_infra.config.parse_instance` refused the result.
    """
    result = instance_values(values, derived)
    try:
        parse_instance(json.dumps(result))
    except InstanceError as error:
        message = f"The derived values do not pass the instance's own check: {error}"
        raise CheckRefused(message) from None
    return result
