"""Rules every workflow that assumes an AWS role MUST follow, since the repository is public (D92).

RFC 2119 keywords; the capitals are load-bearing.
"""

import re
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


# The one variable a workflow that assumes a role MAY read: Cloudflare's zone id, which is not
# secret and holds no account id, read by `deploy.yml`'s CNAME step only (D116).
ALLOWED_VARIABLES = {"deploy.yml": ["vars.CLOUDFLARE_ZONE_ID"]}


@pytest.mark.parametrize("workflow", ASSUMING)
def test_a_workflow_that_assumes_a_role_masks_the_account_id(workflow: str) -> None:
    """Each credentials step masks the bare account id, and no other variable is read (D92)."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    steps = text.count("aws-actions/configure-aws-credentials")
    assert text.count("mask-aws-account-id: true") == steps
    variables = re.findall(r"vars\.\w*", text)
    assert variables == ALLOWED_VARIABLES.get(workflow, []), (
        "A variable is printed in clear in a public repository's log"
    )


def _deploy_steps() -> list[str]:
    """`deploy.yml`'s steps, each as its text, in order."""
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    return re.split(r"\n(?=      - name: )", text.split("    steps:\n", 1)[1])


def test_the_cname_step_runs_after_the_deploy_with_its_outputs() -> None:
    """D116: the deploy writes its outputs file, and the next step, the last, reads it."""
    steps = _deploy_steps()
    deploy = next(
        i for i, step in enumerate(steps) if "- name: Deploy the application stack" in step
    )
    cname = next(i for i, step in enumerate(steps) if "scripts/api_cname.py" in step)
    assert cname == deploy + 1 == len(steps) - 1
    outputs = '--outputs-file "$RUNNER_TEMP/cdk-outputs.json"'
    assert outputs in steps[deploy]
    # infra/'s pinned Python, never the runner's `python3`, which MAY be older than the script's
    # syntax allows.
    run = 'uv run --locked python -I ../scripts/api_cname.py "$RUNNER_TEMP/cdk-outputs.json"'
    assert f"run: {run}" in steps[cname]


def test_the_cname_step_reads_the_token_from_its_environment_only() -> None:
    """The token is the secret, set in the step's `env:` alone; the zone id is the variable."""
    steps = _deploy_steps()
    (cname,) = [step for step in steps if "scripts/api_cname.py" in step]
    assert "CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}" in cname
    assert "CLOUDFLARE_ZONE_ID: ${{ vars.CLOUDFLARE_ZONE_ID }}" in cname
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert text.count("secrets.CLOUDFLARE_API_TOKEN") == 1
    run = cname.split("run:", 1)[1]
    assert "CLOUDFLARE" not in run
    assert "cat " not in text
    assert "\n    environment:" not in text
    assert "if:" not in cname, "The script skips itself, with a notice"


def test_only_the_deploy_reads_the_cloudflare_token() -> None:
    """No other workflow names the token (D116)."""
    for path in WORKFLOWS.glob("*.yml"):
        if path.name != "deploy.yml":
            assert "CLOUDFLARE" not in path.read_text(encoding="utf-8"), path.name
