"""Clerk's two public values the command derives with no credential (D165).

RFC 2119 keywords; the capitals are load-bearing. docs/research/clerk-setup.md ("Values derived
with no credential") is the source:

- **The publishable key is `pk_live_` and the base64 of the Frontend API's host followed by `$`**
  (S9), with the base64's `=` padding removed, as Clerk's SDK's `buildPublishableKey` does (S10).
- **The public key is the one RSA key of the Frontend API's `/.well-known/jwks.json`** (S11),
  turned into the SPKI PEM that `clerkPublicKey` holds. **Its size varies** (S11), so no size
  MAY be assumed.

These functions are pure: they read no network and hold no secret.
"""

import base64
from typing import TYPE_CHECKING

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa

if TYPE_CHECKING:
    from collections.abc import Mapping

_LIVE_PREFIX = "pk_live_"


def publishable_key(frontend_api_host: str) -> str:
    """Return a production instance's publishable key for its Frontend API's host (S9, S10).

    Args:
        frontend_api_host: The host alone, such as `clerk.example.com`.

    Returns:
        `pk_live_` and the unpadded base64 of the host and `$`.
    """
    encoded = base64.b64encode(f"{frontend_api_host}$".encode()).decode("ascii")
    return _LIVE_PREFIX + encoded.rstrip("=")


def _integer(jwk: Mapping[str, object], name: str) -> int:
    # A JWK's integer: base64url with no padding (RFC 7518, 6.3.1).
    value = jwk.get(name)
    if not isinstance(value, str) or not value:
        message = f"The JWK has no {name!r}, the base64url of an integer."
        raise ValueError(message)
    try:
        raw = base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))
    except ValueError as error:  # binascii.Error is a ValueError.
        message = f"The JWK's {name!r} is not base64url: {error}."
        raise ValueError(message) from None
    return int.from_bytes(raw, "big")


def jwk_to_pem(jwk: Mapping[str, object]) -> str:
    """Turn one RSA JWK into an SPKI PEM, as `clerkPublicKey` holds it (S11).

    The PEM's base64 is in lines of 64 characters, each ended by a newline, between its labels,
    as `itinerarywatch_infra.config`'s check wants. Any key size is taken.

    Args:
        jwk: The key: `kty` `RSA`, and `n` and `e` in base64url.

    Returns:
        The PEM, ending in a newline.

    Raises:
        ValueError: The JWK is not RSA, or lacks `n` or `e`, or they are not a public key.
    """
    if jwk.get("kty") != "RSA":
        message = f"The JWK's kty is {jwk.get('kty')!r}, not 'RSA'."
        raise ValueError(message)
    numbers = rsa.RSAPublicNumbers(e=_integer(jwk, "e"), n=_integer(jwk, "n"))
    key = numbers.public_key()
    pem = key.public_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PublicFormat.SubjectPublicKeyInfo,
    )
    return pem.decode("ascii")


def pem_from_jwks(jwks: Mapping[str, object]) -> str:
    """Return the PEM of a JWKS document's one RSA signing key (S11).

    A key is a signing key when its `use` is `sig` or absent.

    Args:
        jwks: The JWKS document, `{"keys": [...]}`.

    Returns:
        The key's PEM, by `jwk_to_pem`.

    Raises:
        ValueError: The document does not hold exactly one RSA signing key in its `keys`.
    """
    found = jwks.get("keys")
    keys: list[object] = found if isinstance(found, list) else []
    signing = [
        key
        for key in keys
        if isinstance(key, dict) and key.get("kty") == "RSA" and key.get("use", "sig") == "sig"
    ]
    if len(signing) != 1:
        message = f"The JWKS document holds {len(signing)} RSA signing keys, not exactly one."
        raise ValueError(message)
    return jwk_to_pem(signing[0])
