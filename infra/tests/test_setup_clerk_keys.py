"""Tests of the setup command's Clerk key rules (E0.10-T01-S01): pure functions, no provider.

RFC 2119 keywords; the capitals are load-bearing. Each rule is Clerk's published one, cited where
it is checked, and a key is generated at test time so that no key of an instance is committed.
"""

import base64
import json
from typing import TYPE_CHECKING

import pytest
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa

from itinerarywatch_setup.clerk_keys import jwk_to_pem, pem_from_jwks, publishable_key
from tests.instance import instance

if TYPE_CHECKING:
    from collections.abc import Mapping

# RFC 7517, Appendix A.1, "Example Public Keys": the RSA public key, verbatim. The same RFC's text
# says the modulus is 2048 bits and the exponent 65537.
RFC_7517_A1_JWK: dict[str, object] = {
    "kty": "RSA",
    "n": (
        "0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_"
        "BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_"
        "FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhA"
        "I4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw"
    ),
    "e": "AQAB",
    "alg": "RS256",
    "kid": "2011-04-29",
}
# The PEM rule of `itinerarywatch_infra.config` (`_PUBLIC_KEY_PATTERN`): lines of at most 64
# characters, each ended by a newline.
PEM_LINE_WIDTH = 64
RFC_7517_A1_BITS = 2048


def _base64url(number: int) -> str:
    # RFC 7518, 6.3.1.1 and 6.3.1.2: a big-endian unsigned integer in its fewest octets, as
    # base64url with no padding (RFC 7515, 2, "Base64url Encoding").
    octets = number.to_bytes((number.bit_length() + 7) // 8, "big")
    return base64.urlsafe_b64encode(octets).decode("ascii").rstrip("=")


def _rsa_public(bits: int) -> rsa.RSAPublicKey:
    return rsa.generate_private_key(public_exponent=65537, key_size=bits).public_key()


def _jwk_of(key: rsa.RSAPublicKey, **extra: str) -> dict[str, object]:
    numbers = key.public_numbers()
    return {"kty": "RSA", "n": _base64url(numbers.n), "e": _base64url(numbers.e), **extra}


def _spki_pem(key: rsa.RSAPublicKey) -> str:
    return key.public_bytes(
        serialization.Encoding.PEM, serialization.PublicFormat.SubjectPublicKeyInfo
    ).decode("ascii")


def _assert_config_pem(pem: str) -> None:
    # The PEM MUST pass the instance's own check of `clerkPublicKey`, not a copy of it.
    assert instance({"clerkPublicKey": pem}).clerk_public_key == pem
    assert pem.endswith("-----END PUBLIC KEY-----\n")
    for line in pem.splitlines():
        assert len(line) <= PEM_LINE_WIDTH


def test_the_publishable_key_of_the_example_host() -> None:
    """`pk_live_` and the base64 of the host and `$`: Clerk's rule, with the host of the example.

    docs/research/clerk-setup.md S9 (Clerk, "How Clerk works: overview") documents the rule, and
    S10 is `buildPublishableKey` in Clerk's `packages/shared/src/keys.ts`, which joins the host
    and `$` and base64-encodes it.
    """
    assert publishable_key("clerk.example.com") == "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k"


@pytest.mark.parametrize(
    ("host", "padding"),
    [
        ("clerk.example.com", 0),  # 18 octets with the `$`.
        ("clerk.a.example.com", 1),  # 20 octets.
        ("clerk.abc.example.com", 2),  # 22 octets.
    ],
)
def test_the_publishable_key_has_no_padding(host: str, padding: int) -> None:
    """docs/research/clerk-setup.md S10: Clerk's key has the base64's `=` padding removed.

    The cases hold none, one and two padding characters in the plain base64, which the test
    checks, so that a stripped one is not a coincidence of the host.
    """
    plain = base64.b64encode(f"{host}$".encode("ascii")).decode("ascii")
    assert plain.count("=") == padding
    key = publishable_key(host)
    assert key == f"pk_live_{plain.rstrip('=')}"
    assert "=" not in key


@pytest.mark.parametrize(
    "host", ["clerk.example.com", "clerk.a.example.com", "clerk.abc.example.com"]
)
def test_the_publishable_key_passes_the_instances_own_check(host: str) -> None:
    """The key names the Frontend API of its origin, as `parse_instance` checks (config.py)."""
    origin = f"https://{host}"
    parsed = instance(
        {
            "clerkIssuer": origin,
            "clerkFrontendApiOrigin": origin,
            "clerkPublishableKey": publishable_key(host),
        }
    )
    assert parsed.clerk_frontend_api_origin == origin


@pytest.mark.parametrize("bits", [2048, 3072])
def test_a_jwk_becomes_the_same_pem_as_the_libraries(bits: int) -> None:
    """RFC 7517, 4.1 and RFC 7518, 6.3.1: `n` and `e` give the SubjectPublicKeyInfo PEM.

    docs/research/clerk-setup.md S11: the size of Clerk's key varies, some being 3072-bit, so the
    conversion MUST NOT assume 2048. The expected PEM is `cryptography`'s own.
    """
    key = _rsa_public(bits)
    pem = jwk_to_pem(_jwk_of(key))
    assert pem == _spki_pem(key)
    _assert_config_pem(pem)
    loaded = serialization.load_pem_public_key(pem.encode("ascii"))
    assert isinstance(loaded, rsa.RSAPublicKey)
    assert loaded.key_size == bits
    assert loaded.public_numbers() == key.public_numbers()


def test_a_jwk_with_extra_members_still_converts() -> None:
    """RFC 7517, 4: a key's `kid`, `use` and `alg` members are no part of the PEM."""
    key = _rsa_public(2048)
    jwk = _jwk_of(key, kid="ins_example", use="sig", alg="RS256")
    assert jwk_to_pem(jwk) == _spki_pem(key)


def test_the_rfc_7517_example_key_converts_and_loads() -> None:
    """RFC 7517, Appendix A.1's RSA public key is 2048 bits with the exponent 65537."""
    pem = jwk_to_pem(RFC_7517_A1_JWK)
    _assert_config_pem(pem)
    loaded = serialization.load_pem_public_key(pem.encode("ascii"))
    assert isinstance(loaded, rsa.RSAPublicKey)
    assert loaded.key_size == RFC_7517_A1_BITS
    assert loaded.public_numbers().e == 65537  # noqa: PLR2004 - RFC 7517's own exponent.


def _ec_jwk() -> dict[str, object]:
    # RFC 7517, Appendix A.1's EC key shape: `kty` `EC`, a curve and the point's coordinates.
    numbers = ec.generate_private_key(ec.SECP256R1()).public_key().public_numbers()
    return {"kty": "EC", "crv": "P-256", "x": _base64url(numbers.x), "y": _base64url(numbers.y)}


def _without(jwk: Mapping[str, object], key: str) -> dict[str, object]:
    return {name: value for name, value in jwk.items() if name != key}


@pytest.mark.parametrize(
    "jwk",
    [
        _ec_jwk(),
        _without(RFC_7517_A1_JWK, "n"),
        _without(RFC_7517_A1_JWK, "e"),
        _without(RFC_7517_A1_JWK, "kty"),
        {**RFC_7517_A1_JWK, "kty": "oct"},
        {},
    ],
    ids=["ec", "no-n", "no-e", "no-kty", "oct", "empty"],
)
def test_a_jwk_that_is_not_an_rsa_public_key_is_refused(jwk: dict[str, object]) -> None:
    """Only a `kty` of `RSA` with its `n` and `e` converts; anything else is a `ValueError`."""
    with pytest.raises(ValueError, match=r"."):
        jwk_to_pem(jwk)


def test_a_jwks_with_one_rsa_key_gives_its_pem() -> None:
    """Clerk's JWKS (docs/research/clerk-setup.md S11) is `{"keys": [...]}` with one key."""
    key = _rsa_public(3072)
    assert pem_from_jwks({"keys": [_jwk_of(key, kid="ins_example")]}) == _spki_pem(key)


def test_a_jwks_may_hold_other_kinds_of_key_beside_the_rsa_one() -> None:
    """RFC 7517, 5: a set holds any keys; only the one RSA key is the signing key."""
    key = _rsa_public(2048)
    assert pem_from_jwks({"keys": [_ec_jwk(), _jwk_of(key)]}) == _spki_pem(key)


@pytest.mark.parametrize(
    "jwks",
    [
        {"keys": []},
        {"keys": [_ec_jwk()]},
        {"keys": [RFC_7517_A1_JWK, {**RFC_7517_A1_JWK, "kid": "another"}]},
        {},
        {"keys": "not a list"},
    ],
    ids=["empty", "only-ec", "two-rsa", "no-keys-member", "keys-not-a-list"],
)
def test_a_jwks_without_exactly_one_rsa_key_is_refused(jwks: dict[str, object]) -> None:
    """The PEM is made only when there is exactly one RSA key to make it from."""
    with pytest.raises(ValueError, match=r"."):
        pem_from_jwks(jwks)


def test_a_jwks_parsed_from_json_text_converts() -> None:
    """The command reads the JWKS as JSON text from the Frontend API (S11), then converts it."""
    text = json.dumps({"keys": [RFC_7517_A1_JWK]})
    assert pem_from_jwks(json.loads(text)) == jwk_to_pem(RFC_7517_A1_JWK)
