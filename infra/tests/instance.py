"""The tests' instance: `instance.example.json`, with the values a test changes (D147, 6).

RFC 2119 keywords; the capitals are load-bearing. No test MAY hold a value of Terry's instance:
each starts from the committed example, whose values are all `example.com`'s or made up.
"""

import json
from pathlib import Path
from typing import TYPE_CHECKING

from app import build
from itinerarywatch_infra.config import (
    INSTANCE_KEYS,
    OPTIONAL_INSTANCE_KEYS,
    Instance,
    parse_instance,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

    import aws_cdk as cdk

EXAMPLE_PATH = Path(__file__).resolve().parents[2] / "instance.example.json"
EXAMPLE_TEXT = EXAMPLE_PATH.read_text(encoding="utf-8")
EXAMPLE: dict[str, object] = json.loads(EXAMPLE_TEXT)
# The example's values the tests name most.
REGION = str(EXAMPLE["awsRegion"])
QUALIFIER = str(EXAMPLE["bootstrapQualifier"])
WEB_ORIGIN = str(EXAMPLE["webOrigin"])
API_DOMAIN = str(EXAMPLE["apiDomainName"])
CLERK_ISSUER = str(EXAMPLE["clerkIssuer"])
CLERK_PUBLIC_KEY = str(EXAMPLE["clerkPublicKey"])
EMAIL_DOMAIN = str(EXAMPLE["emailDomain"])
EMAIL_SENDER = str(EXAMPLE["emailSender"])
CERTIFICATE_ID = str(EXAMPLE["apiCertificateId"])


class _Missing:
    """A value that removes its key from the instance's JSON."""


MISSING = _Missing()


def instance_text(changes: Mapping[str, object] | None = None) -> str:
    """Return the example's JSON with `changes`, a key given `MISSING` removed."""
    values = dict(EXAMPLE)
    for key, value in (changes or {}).items():
        if value is MISSING:
            values.pop(key, None)
        else:
            values[key] = value
    return json.dumps(values)


def instance(changes: Mapping[str, object] | None = None) -> Instance:
    """Return the example's values with `changes`, checked as synthesis checks them."""
    return parse_instance(instance_text(changes))


def build_with(settings: Mapping[str, object] | None = None) -> cdk.App:
    """Build the app with no asset bundled, so that the tests build no Rust.

    Each of `settings` that is an instance's key changes the example's value; every other is
    context. `cdk synth` in CI builds the assets.
    """
    keys = (*INSTANCE_KEYS, *OPTIONAL_INSTANCE_KEYS)
    changes = {key: value for key, value in (settings or {}).items() if key in keys}
    context = {key: value for key, value in (settings or {}).items() if key not in keys}
    return build({"aws:cdk:bundling-stacks": [], **context}, instance(changes))
