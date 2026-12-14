"""The setup command's dependencies MUST include botocore's CRT (E0.10-T04-S01, gap 1).

RFC 2119 keywords; the capitals are load-bearing. A profile signed in with the AWS CLI's `aws login`
holds a `login_session`, and botocore's login credential provider refuses to load it without the
CRT, with a `MissingDependencyException` that the `identity` step reported as exit 6. The owner's
role profile may take its credentials from such a profile (docs/setup.md 1.6), so `pyproject.toml`
MUST name `botocore[crt]`, and this test MUST fail when the lock leaves the CRT out. It makes no
call and needs no credential.
"""

import botocore.credentials


def test_botocore_has_the_crt_its_login_provider_needs() -> None:
    """The login credential provider's guard, `EC is None`, MUST NOT trip."""
    assert getattr(botocore.credentials, "EC", None) is not None
