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


# The one variable a workflow MAY read: the instance's values (D147, 6), which hold no secret and no
# account id. `deploy.yml` reads it whole, once in its AWS job's `env:` and once in its web job's;
# the four by-hand workflows that invoke a function read its region alone, as `AWS_REGION` in their
# workflow-level `env:`. No other workflow reads it, and none reads any other variable.
INSTANCE_VARIABLE = "vars.ITINERARYWATCH_INSTANCE"
INSTANCE_ENV = "      ITINERARYWATCH_INSTANCE: ${{ vars.ITINERARYWATCH_INSTANCE }}\n"
REGION_ENV = "  AWS_REGION: ${{ fromJSON(vars.ITINERARYWATCH_INSTANCE).awsRegion }}\n"
REGION_READERS = ("check-run.yml", "history-show.yml", "rehearsal-run.yml", "summary-run.yml")
ALLOWED_VARIABLES = {
    "deploy.yml": [INSTANCE_VARIABLE, INSTANCE_VARIABLE],
    **{name: [INSTANCE_VARIABLE] for name in REGION_READERS},
}
# Each line that MAY name a variable, by workflow.
ALLOWED_LINES = {
    "deploy.yml": {INSTANCE_ENV},
    **{name: {REGION_ENV} for name in REGION_READERS},
}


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


def test_only_the_deploy_and_the_region_readers_read_a_variable_and_only_the_instances() -> None:
    """Only the instance's variable is read, by `deploy.yml` and the four, and nowhere else.

    The check is proved able to find one: a variable in a step is caught.
    """
    pattern = re.compile(r"vars\.\w*")
    assert pattern.findall("        run: echo ${{ vars.OTHER }}\n") == ["vars.OTHER"]
    for path in sorted(WORKFLOWS.glob("*.yml")):
        found = pattern.findall(path.read_text(encoding="utf-8"))
        assert found == ALLOWED_VARIABLES.get(path.name, []), path.name


def test_each_variable_is_read_only_in_its_allowed_line() -> None:
    """Every line that names a variable is one of its workflow's allowed lines, whole.

    So the region's expression is `AWS_REGION` in an `env:` and never lands in a `run:` script, and
    `deploy.yml` reads the whole JSON only into its jobs' `env:`. The check is proved able to find
    one: the expression moved into a step's script is caught.
    """
    moved = "        run: echo ${{ fromJSON(vars.ITINERARYWATCH_INSTANCE).awsRegion }}\n"
    assert moved not in ALLOWED_LINES["check-run.yml"]
    for path in sorted(WORKFLOWS.glob("*.yml")):
        lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
        named = {line for line in lines if "vars." in line}
        assert named <= ALLOWED_LINES.get(path.name, set()), path.name


@pytest.mark.parametrize("workflow", REGION_READERS)
def test_a_by_hand_workflow_reads_its_region_from_the_instance_at_the_workflow_level(
    workflow: str,
) -> None:
    """Its `AWS_REGION` is the instance's `awsRegion`, set once before its jobs, and no other."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    head = text.split("\njobs:\n", 1)[0]
    assert "\nenv:\n" in head
    assert REGION_ENV in head.split("\nenv:\n", 1)[1]
    assert text.count("AWS_REGION:") == 1
    assert not re.search(r"AWS_REGION: [a-z]", text), "The region is the instance's"


def test_the_instance_is_read_in_the_aws_and_web_jobs_env_alone() -> None:
    """Once in each job's own `env:`, where every step of it sees it, and in no step or job else."""
    jobs = _deploy_jobs()
    for name in ("deploy", "web"):
        env = jobs[name].split("    steps:\n", 1)[0]
        assert INSTANCE_ENV in env, name
    assert INSTANCE_VARIABLE not in jobs["sailing-ids"]
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert INSTANCE_VARIABLE not in text.split("\njobs:\n", 1)[0]


@pytest.mark.parametrize(
    ("workflow", "command"),
    [
        ("web.yml", "npm run build"),
        ("infra.yml", 'npx --yes "aws-cdk@${CDK_CLI_VERSION}" synth'),
    ],
)
def test_the_checks_build_with_the_example_instance(workflow: str, command: str) -> None:
    """A pull request's build and synth read `instance.example.json`, never the variable."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    example = 'ITINERARYWATCH_INSTANCE="$(< ../instance.example.json)"'
    assert f"run: {example} {command}\n" in text
    assert text.count("ITINERARYWATCH_INSTANCE=") == 1


def test_the_deploy_reads_its_region_and_toolkit_from_the_instance_before_any_aws_step() -> None:
    """The region and `CDKToolkit-<qualifier>` come from the instance; no region is written in."""
    steps = _deploy_steps()
    read = _index(steps, "Read the instance's region and bootstrap qualifier")
    credentials = next(i for i, step in enumerate(steps) if "configure-aws-credentials" in step)
    assert read < credentials
    assert 'echo "AWS_REGION=$region" >> "$GITHUB_ENV"' in steps[read]
    assert 'echo "CDK_TOOLKIT_STACK_NAME=CDKToolkit-$qualifier" >> "$GITHUB_ENV"' in steps[read]
    assert "aws-region: ${{ env.AWS_REGION }}" in steps[credentials]
    deploy = steps[_index(steps, "Deploy the application stack")]
    assert '--toolkit-stack-name "$CDK_TOOLKIT_STACK_NAME"' in deploy
    jobs = _deploy_jobs()
    assert "      region: ${{ steps.instance.outputs.region }}\n" in jobs["deploy"]
    assert "      AWS_REGION: ${{ needs.deploy.outputs.region }}\n" in jobs["sailing-ids"]
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert not re.search(r"AWS_REGION: [a-z]", text), "The region is the instance's"


def _deploy_jobs() -> dict[str, str]:
    """`deploy.yml`'s jobs, each as its text, by name."""
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    jobs = text.split("\njobs:\n", 1)[1]
    parts = re.split(r"^  ([a-z][a-z0-9_-]*):\n", jobs, flags=re.MULTILINE)
    return dict(zip(parts[1::2], parts[2::2], strict=True))


def _steps(job: str) -> list[str]:
    """A job's steps, each as its text, in order."""
    return re.split(r"\n(?=      - name: )", job.split("    steps:\n", 1)[1])


def _deploy_steps() -> list[str]:
    """`deploy.yml`'s AWS job's steps, each as its text, in order."""
    return _steps(_deploy_jobs()["deploy"])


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
    """The token is the secret, set in the step's `env:` alone; the zone's id is the instance's."""
    steps = _deploy_steps()
    (cname,) = [step for step in steps if "scripts/api_cname.py" in step]
    assert "CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}" in cname
    assert "CLOUDFLARE_ZONE_ID" not in (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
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


# The web app's deploy (E0.8-T01-S01, D40, D120 3): a job of its own, `web`, after the AWS job, with
# no AWS credential and no OIDC token. The secrets `CLOUDFLARE_WORKERS_TOKEN` and
# `CLOUDFLARE_ACCOUNT_ID` are read by its last step only, in `deploy.yml` only.
WEB_SECRETS = {
    "CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_WORKERS_TOKEN }}",
    "CLOUDFLARE_ACCOUNT_ID: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}",
}


def _web_deploy_run() -> str:
    steps = _steps(_deploy_jobs()["web"])
    return steps[_index(steps, "Deploy the web app")].split("        run: |\n", 1)[1]


def test_the_deploy_has_three_jobs_the_web_one_after_the_aws_one_and_the_sailing_ids() -> None:
    """`web` needs `deploy` and `sailing-ids` (D143 5), and runs only when both succeeded."""
    jobs = _deploy_jobs()
    assert list(jobs) == ["deploy", "sailing-ids", "web"]
    assert "    needs: [deploy, sailing-ids]\n" in jobs["web"]
    assert "    needs: deploy\n" in jobs["sailing-ids"]
    for name in ("sailing-ids", "web"):
        assert not re.search(r"^\s+(?:- )?if:", jobs[name], re.MULTILINE), (
            "Only success(), the default"
        )


def test_no_deploy_job_names_an_environment() -> None:
    """An `environment:` changes a job's OIDC `sub`, which each role's trust refuses (D50, D143 5).

    The check is proved able to find one: a job that names an environment is caught.
    """
    pattern = re.compile(r"^\s+environment:", re.MULTILINE)
    assert pattern.search("    runs-on: ubuntu-latest\n    environment: production\n")
    for name, job in _deploy_jobs().items():
        assert not pattern.search(job), name
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert not pattern.search(text.split("\njobs:\n", 1)[0]), "Only a comment names it"


def test_the_sailing_ids_job_assumes_the_history_role_and_invokes_the_backfill_once() -> None:
    """D143 5: its own OIDC permissions, the history role and one synchronous invoke of it."""
    job = _deploy_jobs()["sailing-ids"]
    assert "    permissions:\n      id-token: write\n      contents: read\n    env:" in job
    assert (
        "role-to-assume: arn:aws:iam::${{ secrets.AWS_ACCOUNT_ID }}:role/"
        "itinerarywatch-github-history\n"
    ) in job
    assert "          retry-max-attempts: 1\n" in job
    assert "          mask-aws-account-id: true\n" in job
    assert 'echo "::add-mask::$AWS_ACCOUNT_ID"' in job
    assert "SAILING_IDS_FUNCTION: itinerarywatch-sailing-ids\n" in job
    assert 'AWS_MAX_ATTEMPTS: "1"' in job
    assert job.count("aws lambda invoke") == 1
    assert "--payload '{\"backfill\":true}'" in job
    assert "--invocation-type" not in job, "RequestResponse, the default, is synchronous"
    reads = [int(seconds) for seconds in re.findall(r"--cli-read-timeout (\d+)", job)]
    found = re.findall(r"^    timeout-minutes: (\d+)$", job, re.MULTILINE)
    minutes = [int(value) for value in found]
    assert reads == [930], "Longer than the function's 900 s"
    assert minutes[0] * 60 > reads[0]
    # It fails on a status other than 200, on a function error and on an answer that is not the
    # counts, and prints the counts alone, never the answer.
    assert '[ "$status" != "200" ]' in job
    assert 'if [ -n "$function_error" ]; then' in job
    assert 'keys == ["found", "made", "sailings"]' in job
    assert 'echo "$counts"' in job
    assert "sailing-ids-response.json" in job
    assert "cat " not in job
    assert "actions/checkout" not in job, "It runs nothing from the repository"


def test_the_web_job_holds_no_aws_credential_and_no_oidc_token() -> None:
    """Its own permissions, `contents: read` alone; no AWS step, secret or key in it."""
    web = _deploy_jobs()["web"]
    assert "    permissions:\n      contents: read\n    env:" in web
    assert "id-token" not in web
    assert "aws-actions" not in web
    assert "AWS_" not in web
    assert "persist-credentials: false" in web
    # The AWS job keeps the credentials step, and no web step.
    aws = _deploy_jobs()["deploy"]
    assert "aws-actions/configure-aws-credentials" in aws
    assert "web" not in "".join(line for line in aws.splitlines() if "working-directory" in line)
    assert "CLOUDFLARE_WORKERS_TOKEN" not in aws
    assert "CLOUDFLARE_ACCOUNT_ID" not in aws


def test_the_deploys_secrets_are_exactly_the_known_five() -> None:
    """The role's ARN, D116's token, the history role's account id, the web app's token and id."""
    jobs = _deploy_jobs()
    assert sorted(re.findall(r"secrets\.(\w+)", jobs["sailing-ids"])) == [
        "AWS_ACCOUNT_ID",
        "AWS_ACCOUNT_ID",
    ]
    assert sorted(re.findall(r"secrets\.(\w+)", jobs["deploy"])) == [
        "AWS_DEPLOY_ROLE_ARN",
        "AWS_DEPLOY_ROLE_ARN",
        "CLOUDFLARE_API_TOKEN",
    ]
    assert sorted(re.findall(r"secrets\.(\w+)", jobs["web"])) == [
        "CLOUDFLARE_ACCOUNT_ID",
        "CLOUDFLARE_WORKERS_TOKEN",
    ]


def test_the_web_job_checks_out_installs_builds_and_deploys_in_web() -> None:
    """Its own checkout and Node, then install, build with the headers' check, and deploy last."""
    web = _deploy_jobs()["web"]
    assert "        working-directory: web\n" in web
    steps = _steps(web)
    names = [step.split("- name: ", 1)[1].split("\n", 1)[0] for step in steps]
    assert names == [
        "Check out the repository",
        "Set up Node",
        "Install the web app's dependencies",
        "Build the web app",
        "Deploy the web app",
    ]
    assert "run: npm ci --ignore-scripts\n" in steps[2]
    assert "npm run build\n" in steps[3]
    assert "npm run check:headers\n" in steps[3]


def test_the_web_deploy_reads_its_secrets_from_its_environment_only() -> None:
    """The step's `env:` holds both, wrangler's own names, and its script names neither secret."""
    steps = _steps(_deploy_jobs()["web"])
    deploy = _index(steps, "Deploy the web app")
    assert deploy == len(steps) - 1
    web = steps[deploy]
    env, run = web.split("        run: |\n", 1)
    assert {line.strip() for line in env.splitlines() if "secrets." in line} == WEB_SECRETS
    for step in steps[:deploy]:
        assert "secrets." not in step
    assert "secrets." not in run
    assert not re.search(r"^\s+if:", web, re.MULTILINE), "The step skips itself, with a notice"
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert text.count("secrets.CLOUDFLARE_WORKERS_TOKEN") == 1
    assert text.count("secrets.CLOUDFLARE_ACCOUNT_ID") == 1
    # Neither value reaches a command line, a file or the log.
    assert "--account-id" not in run
    assert "echo $" not in run
    assert '"$CLOUDFLARE_API_TOKEN"' not in run.replace('[ -z "$CLOUDFLARE_API_TOKEN" ]', "")
    assert '"$CLOUDFLARE_ACCOUNT_ID"' not in run.replace('[ -z "$CLOUDFLARE_ACCOUNT_ID" ]', "")
    assert ">" not in run.replace("::notice::", "")


def test_wrangler_runs_at_warn_with_its_output_redacted() -> None:
    """`WRANGLER_LOG=warn` keeps `whoami`'s account table out of the log, and deploy.ts redacts.

    After a refused call wrangler runs `whoami`, which prints the account's name and, with User
    Details Read, the user's address, all at its `log` level (web/README.md).
    """
    steps = _steps(_deploy_jobs()["web"])
    env = steps[_index(steps, "Deploy the web app")].split("        run: |\n", 1)[0]
    assert "          WRANGLER_LOG: warn\n" in env
    package = (WORKFLOWS.parents[1] / "web" / "package.json").read_text(encoding="utf-8")
    assert '"deploy": "node scripts/deploy.ts"' in package
    script = (WORKFLOWS.parents[1] / "web" / "scripts" / "deploy.ts").read_text(encoding="utf-8")
    assert 'spawn("node_modules/.bin/wrangler", ["deploy", "--config", WORKER_CONFIG]' in script
    assert 'import { WORKER_CONFIG } from "../src/worker-config.ts";' in script
    assert '"check:worker": "wrangler deploy --dry-run --config wrangler.generated.json"' in package
    assert "redact(line)" in script


def test_the_web_deploy_skips_with_a_notice_without_a_secret_and_else_fails_with_wrangler() -> None:
    """D116's pattern: a notice and success when a secret is missing; wrangler's status if not."""
    run = _web_deploy_run()
    lines = [line.strip() for line in run.splitlines() if line.strip()]
    assert 'if [ -z "$CLOUDFLARE_API_TOKEN" ]; then missing="CLOUDFLARE_WORKERS_TOKEN"; fi' in lines
    assert any(line.startswith('if [ -z "$CLOUDFLARE_ACCOUNT_ID" ]') for line in lines)
    assert lines.count("exit 0") == 1
    assert any(line.startswith('echo "::notice::') for line in lines)
    # The deploy is the last command that can fail: GitHub's bash runs with -e, so its failure is
    # the step's, and the closing line is reached only after a success.
    assert lines[-2:] == ["npm run deploy", 'echo "The web app was deployed."']
