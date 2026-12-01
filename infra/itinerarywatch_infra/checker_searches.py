"""The checker's configured searches, read as `cdk deploy` reads them, for `check-run.yml`.

RFC 2119 keywords; the capitals are load-bearing.

`check-run.yml` invokes the checker once for each configured search (E0.5-T03-S01), so it MUST
know the searches of the commit it runs on, and MUST read them from the same source the deployed
stack was synthesized from: `cdk.json`'s context, with `config.DEFAULT_CHECKER_SEARCHES` when it
names none, checked by the same `config.checker_config` and `app_stack.check_search_count`.

    uv run --locked python -m itinerarywatch_infra.checker_searches

prints the searches' indexes as one line of JSON, `[0, 1]` for two, and exits 0; or prints why on
stderr and exits 1 when synthesis would refuse them. It makes no AWS call and reads no credential.
"""

import json
import sys
from pathlib import Path

from aws_cdk import App

from itinerarywatch_infra.app_stack import check_search_count
from itinerarywatch_infra.config import checker_config

# The CDK app's settings, which `cdk deploy` reads its context from.
CDK_JSON = Path(__file__).resolve().parents[1] / "cdk.json"


def configured_searches(cdk_json: Path = CDK_JSON) -> tuple[str, ...]:
    """Return the checker's searches, in order, as synthesis reads them from `cdk_json`.

    Raises `ValueError` when synthesis would refuse them.
    """
    settings = json.loads(cdk_json.read_text(encoding="utf-8"))
    app = App(context=settings.get("context", {}))
    searches = checker_config(app).searches
    check_search_count(len(searches))
    return searches


def main() -> int:
    """Print the configured searches' indexes as JSON; return the exit status."""
    try:
        searches = configured_searches()
    except ValueError as error:
        sys.stderr.write(f"{error}\n")
        return 1
    sys.stdout.write(json.dumps(list(range(len(searches)))) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
