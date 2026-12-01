"""Rules every workflow that assumes an AWS role MUST follow, since the repository is public (D92).

RFC 2119 keywords; the capitals are load-bearing.
"""

from pathlib import Path

import pytest

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"
ASSUMING = sorted(
    path.name
    for path in WORKFLOWS.glob("*.yml")
    if "aws-actions/configure-aws-credentials" in path.read_text(encoding="utf-8")
)


def test_the_workflows_that_assume_a_role_are_the_six_known() -> None:
    """A new one MUST be added here on purpose, so that it is held to these rules."""
    assert ASSUMING == [
        "check-run.yml",
        "deploy.yml",
        "history-show.yml",
        "probe-run.yml",
        "rehearsal-run.yml",
        "summary-run.yml",
    ]


@pytest.mark.parametrize("workflow", ASSUMING)
def test_a_workflow_that_assumes_a_role_masks_the_account_id(workflow: str) -> None:
    """Each credentials step masks the bare account id, and no variable is read (D92)."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    steps = text.count("aws-actions/configure-aws-credentials")
    assert text.count("mask-aws-account-id: true") == steps
    assert "vars." not in text, "A variable is printed in clear in a public repository's log"
