"""The three scoped policies, rendered in code for the instance's region and qualifier (D157).

RFC 2119 keywords; the capitals are load-bearing. The files in `infra/policies/` are exactly what
is applied to the upstream instance's account (D147, 8), so they name its region, `us-east-2`, and
its bootstrap qualifier, `itinwatch`. The `aws` stage (E0.10-T02-S01) makes each instance's
policies from them, as docs/setup-by-hand.md 2.5 made its copies by hand:

- **Every `us-east-2` becomes the instance's region and every `itinwatch` its qualifier**, in the
  whole of each file, the ARNs and the `aws:RequestedRegion` conditions alike.
- **Both are replaced in one pass**, so that one replacement is never rewritten by the other, such
  as a qualifier that holds `us-east-2`.
- **The files in the repository MUST NOT be changed**: only the rendered text is used.
"""

import json
import re
from pathlib import Path

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    PERMISSIONS_BOUNDARY_NAME,
)
from itinerarywatch_setup.errors import CheckRefused

# The policies, in the order they are made: the boundary first, then the two execution policies.
POLICY_NAMES = (PERMISSIONS_BOUNDARY_NAME, CFN_EXEC_POLICY_NAME, CFN_EXEC_2_POLICY_NAME)
# What the files in `infra/policies/` hold, since they are exactly the upstream account's (D157).
REGION_PLACEHOLDER = "us-east-2"
QUALIFIER_PLACEHOLDER = "itinwatch"
_PLACEHOLDERS = re.compile(f"{re.escape(REGION_PLACEHOLDER)}|{re.escape(QUALIFIER_PLACEHOLDER)}")
_SUFFIX = ".json"


def policies_directory() -> Path:
    """Return `infra/policies/`, beside this package."""
    return Path(__file__).resolve().parent.parent / "policies"


def render_policy(text: str, region: str, qualifier: str) -> str:
    """Return `text` with every `us-east-2` as `region` and every `itinwatch` as `qualifier`.

    Both are replaced in one pass, so that a region or a qualifier that holds the other
    placeholder is never rewritten.
    """

    def replacement(match: re.Match[str]) -> str:
        return region if match.group() == REGION_PLACEHOLDER else qualifier

    return _PLACEHOLDERS.sub(replacement, text)


def rendered_policies(
    region: str, qualifier: str, directory: Path | None = None
) -> dict[str, dict[str, object]]:
    """Return each policy's name and its document, rendered and parsed, in `POLICY_NAMES`' order.

    Args:
        region: The instance's region, in place of `us-east-2`.
        qualifier: The instance's bootstrap qualifier, in place of `itinwatch`.
        directory: Where the files are; `None` is `infra/policies/`.

    Raises:
        CheckRefused: A file is missing, cannot be read, or is not a JSON object.
    """
    folder = directory if directory is not None else policies_directory()
    documents: dict[str, dict[str, object]] = {}
    for name in POLICY_NAMES:
        path = folder / f"{name}{_SUFFIX}"
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as error:
            message = (
                f"The policy file {path} cannot be read: {error.strerror or error}. Run the"
                " command from infra/ of your clone."
            )
            raise CheckRefused(message) from None
        try:
            document = json.loads(render_policy(text, region, qualifier))
        except json.JSONDecodeError as error:
            message = (
                f"The policy file {path} is not JSON: {error.msg}, at line {error.lineno}. Run the"
                " command from infra/ of your clone."
            )
            raise CheckRefused(message) from None
        if not isinstance(document, dict):
            message = (
                f"The policy file {path} is not a JSON object. Run the command from infra/ of your"
                " clone."
            )
            raise CheckRefused(message)
        documents[name] = document
    return documents
