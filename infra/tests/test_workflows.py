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


def _index(steps: list[str], name: str) -> int:
    (found,) = [i for i, step in enumerate(steps) if f"- name: {name}\n" in step]
    return found


def test_the_cname_step_runs_after_the_deploy_with_its_outputs() -> None:
    """D116: the deploy writes its outputs file, and the next step reads it."""
    steps = _deploy_steps()
    deploy = _index(steps, "Deploy the application stack")
    cname = next(i for i, step in enumerate(steps) if "scripts/api_cname.py" in step)
    assert cname == deploy + 1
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


# The web app's deploy (E0.8-T01-S01, D40, D120 3): the secrets `CLOUDFLARE_WORKERS_TOKEN` and
# `CLOUDFLARE_ACCOUNT_ID`, read by its last step only, in `deploy.yml` only.
WEB_SECRETS = {
    "CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_WORKERS_TOKEN }}",
    "CLOUDFLARE_ACCOUNT_ID: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}",
}


def test_the_deploys_secrets_are_exactly_the_known_four() -> None:
    """The role's ARN, D116's DNS token, and the web app's token and account id; nothing else."""
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert sorted(re.findall(r"secrets\.(\w+)", text)) == [
        "AWS_DEPLOY_ROLE_ARN",
        "AWS_DEPLOY_ROLE_ARN",
        "CLOUDFLARE_ACCOUNT_ID",
        "CLOUDFLARE_API_TOKEN",
        "CLOUDFLARE_WORKERS_TOKEN",
    ]


def test_the_web_app_is_built_and_deployed_last_after_the_api() -> None:
    """After the stack and its CNAME: install, build and deploy, in web/, the last three steps."""
    steps = _deploy_steps()
    cname = next(i for i, step in enumerate(steps) if "scripts/api_cname.py" in step)
    install = _index(steps, "Install the web app's dependencies")
    build = _index(steps, "Build the web app")
    deploy = _index(steps, "Deploy the web app")
    assert (install, build, deploy) == (cname + 1, cname + 2, cname + 3)
    assert deploy == len(steps) - 1
    for step in steps[install:]:
        assert "        working-directory: web\n" in step
    assert "run: npm ci --ignore-scripts\n" in steps[install]
    assert "run: npm run build\n" in steps[build]


def test_the_web_deploy_reads_its_secrets_from_its_environment_only() -> None:
    """The step's `env:` holds both, wrangler's own names, and its script names neither secret."""
    steps = _deploy_steps()
    web = steps[_index(steps, "Deploy the web app")]
    env, run = web.split("        run: |\n", 1)
    assert {line.strip() for line in env.splitlines() if "secrets." in line} == WEB_SECRETS
    assert "secrets." not in run
    assert "if:" not in web, "The step skips itself, with a notice"
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert text.count("secrets.CLOUDFLARE_WORKERS_TOKEN") == 1
    assert text.count("secrets.CLOUDFLARE_ACCOUNT_ID") == 1
    # Neither value reaches a command line, a file or the log.
    assert "--account-id" not in run
    assert "echo $" not in run
    assert '"$CLOUDFLARE_API_TOKEN"' not in run.replace('[ -z "$CLOUDFLARE_API_TOKEN" ]', "")
    assert '"$CLOUDFLARE_ACCOUNT_ID"' not in run.replace('[ -z "$CLOUDFLARE_ACCOUNT_ID" ]', "")
    assert ">" not in run.replace("::notice::", "")


def test_the_web_deploy_skips_with_a_notice_without_a_secret_and_else_fails_with_wrangler() -> None:
    """D116's pattern: a notice and success when a secret is missing; wrangler's status if not."""
    steps = _deploy_steps()
    run = steps[_index(steps, "Deploy the web app")].split("        run: |\n", 1)[1]
    lines = [line.strip() for line in run.splitlines() if line.strip()]
    assert 'if [ -z "$CLOUDFLARE_API_TOKEN" ]; then missing="CLOUDFLARE_WORKERS_TOKEN"; fi' in lines
    assert any(line.startswith('if [ -z "$CLOUDFLARE_ACCOUNT_ID" ]') for line in lines)
    assert lines.count("exit 0") == 1
    assert any(line.startswith('echo "::notice::') for line in lines)
    # The last command is wrangler's deploy, so its exit status is the step's.
    assert lines[-1] == "npm run deploy"
    package = (WORKFLOWS.parents[1] / "web" / "package.json").read_text(encoding="utf-8")
    assert '"deploy": "wrangler deploy"' in package
