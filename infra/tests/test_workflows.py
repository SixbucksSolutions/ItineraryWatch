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


def test_the_workflows_that_assume_a_role_are_the_five_known() -> None:
    """A new one MUST be added here on purpose, so that it is held to these rules."""
    assert ASSUMING == [
        "check-run.yml",
        "deploy.yml",
        "history-show.yml",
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
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert INSTANCE_VARIABLE not in text.split("\njobs:\n", 1)[0]


@pytest.mark.parametrize(
    ("workflow", "commands"),
    [
        # svelte-check loads vite.config.ts as its Svelte config, which reads the instance
        # (E0.12-T01-S01).
        ("web.yml", ("npm run check:svelte", "npm run build")),
        ("infra.yml", ('npx --yes "aws-cdk@${CDK_CLI_VERSION}" synth',)),
    ],
)
def test_the_checks_build_with_the_example_instance(
    workflow: str, commands: tuple[str, ...]
) -> None:
    """A pull request's checks, build and synth read `instance.example.json`, never the variable."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8")
    example = 'ITINERARYWATCH_INSTANCE="$(< ../instance.example.json)"'
    for command in commands:
        assert f"run: {example} {command}\n" in text, command
    assert text.count("ITINERARYWATCH_INSTANCE=") == len(commands)
    assert text.count(example) == len(commands)
    assert INSTANCE_VARIABLE not in text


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


def test_the_deploy_has_two_jobs_the_web_one_after_the_aws_one() -> None:
    """`web` needs `deploy`, and runs only when it succeeded."""
    jobs = _deploy_jobs()
    assert list(jobs) == ["deploy", "web"]
    assert "    needs: deploy\n" in jobs["web"]
    assert not re.search(r"^\s+(?:- )?if:", jobs["web"], re.MULTILINE), (
        "Only success(), the default"
    )


def test_no_deploy_job_names_an_environment() -> None:
    """An `environment:` changes a job's OIDC `sub`, which each role's trust refuses (D50).

    The check is proved able to find one: a job that names an environment is caught.
    """
    pattern = re.compile(r"^\s+environment:", re.MULTILINE)
    assert pattern.search("    runs-on: ubuntu-latest\n    environment: production\n")
    for name, job in _deploy_jobs().items():
        assert not pattern.search(job), name
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert not pattern.search(text.split("\njobs:\n", 1)[0]), "Only a comment names it"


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


def test_the_deploys_secrets_are_exactly_the_known_four() -> None:
    """The role's ARN, D116's token, and the web app's token and account id."""
    jobs = _deploy_jobs()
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


def _on_block(text: str) -> str:
    """A workflow's `on:` block, its lines of comment left out."""
    block = text.split("\non:\n", 1)[1].split("\n\n", 1)[0]
    return "\n".join(line for line in block.splitlines() if not line.lstrip().startswith("#"))


def test_the_deploy_runs_on_a_push_to_main_and_by_hand_with_no_inputs() -> None:
    """E0.10-T03-S01: `workflow_dispatch` joins `push` to main, and no other trigger is added.

    The setup command starts a deploy with no commit (docs/epics/v0.10.md); it gives no inputs.
    """
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    assert _on_block(text) == "  push:\n    branches: [main]\n  workflow_dispatch:"
    assert "pull_request" not in _on_block(text)
    assert "inputs:" not in text


def test_a_run_on_any_ref_but_main_stops_in_the_first_step_before_any_aws_step() -> None:
    """D50: a dispatched run MAY name any ref, so the AWS job's first step fails all but main.

    The boundary is the role's trust of main's `sub` alone: a dispatched run runs that ref's own
    copy of the file, so this step can be edited away on that ref. It turns a run on the wrong ref
    into a clear early failure, for the setup command's watch and for a person clicking "Run
    workflow". It fails rather than skips, so that both see a failure; the web job needs the AWS
    job, so it does not run either. The check is proved able to find a guard that is not first. A
    comment before the first step is its own part, not a step, and is left out.
    """
    steps = [step for step in _deploy_steps() if "      - name: " in step]
    guard = "Refuse any ref but main"
    assert _index(steps, guard) == 0
    assert _index(["      - name: Check out\n", f"      - name: {guard}\n"], guard) == 1
    first = steps[0]
    assert '        run: |\n          if [ "$GITHUB_REF" != "refs/heads/main" ]; then\n' in first
    assert "            exit 1\n" in first
    assert "${{" not in first, "The ref is read from the environment, never written in"
    assert "$GITHUB_REF" not in first.split("::error::", 1)[1], "The ref is not printed"
    assert "        working-directory: .\n" in first, "infra/ exists only after the checkout"
    credentials = next(i for i, step in enumerate(steps) if "configure-aws-credentials" in step)
    assert credentials > 0
    assert "    needs: deploy\n" in _deploy_jobs()["web"]


def test_no_step_of_the_aws_job_is_conditional_or_may_fail_unseen() -> None:
    """Every step runs, and a failed one fails the job: the guard, above all, is never skipped.

    The check is proved able to find each: a step with `if:` or `continue-on-error` is caught.
    """
    pattern = re.compile(r"^\s+(if|continue-on-error):", re.MULTILINE)
    assert pattern.search("      - name: A step\n        if: always()\n")
    assert pattern.search("      - name: A step\n        continue-on-error: true\n")
    for step in _deploy_steps():
        assert not pattern.search(step), step.split("\n", 1)[0]


def test_mains_deploys_share_one_group_and_any_other_refs_run_has_its_own() -> None:
    """Main keeps the group it always had; a run on another ref never queues among main's.

    GitHub keeps one waiting run in a group, the newest, so a dispatched run on another ref in
    main's group could replace main's waiting run.
    """
    text = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    block = text.split("\nconcurrency:\n", 1)[1].split("\n\n", 1)[0]
    main = "format('deploy-{0}', github.workflow)"
    other = "format('deploy-{0}-{1}', github.workflow, github.run_id)"
    group = f"  group: ${{{{ github.ref == 'refs/heads/main' && {main} || {other} }}}}\n"
    assert block == f"{group}  cancel-in-progress: false"


# The message a workflow prints when a secret the setup command's `github` stage sets is missing
# (card #102, D158 (b), D169): it names the stage and the guide's section, and no value (D92).
MISSING_LINE = (
    '            echo "::error::The repository secret {name} is empty or not set. The setup'
    " command's github stage sets it (docs/setup.md 2.3).\"\n"
)
MISSING_LINES = {
    "check-run.yml": ["AWS_ACCOUNT_ID", "AWS_ACCOUNT_ID"],
    "deploy.yml": ["AWS_DEPLOY_ROLE_ARN"],
    "history-show.yml": ["AWS_ACCOUNT_ID"],
    "rehearsal-run.yml": ["AWS_ACCOUNT_ID"],
    "summary-run.yml": ["AWS_ACCOUNT_ID"],
}


@pytest.mark.parametrize("workflow", sorted(MISSING_LINES))
def test_a_missing_aws_secret_points_at_the_setup_commands_github_stage(workflow: str) -> None:
    """Card #102: each of the six messages names the stage that sets the secret, and the guide.

    The check is proved able to find one: a line naming the old bootstrap step is not the message.
    """
    lines = (WORKFLOWS / workflow).read_text(encoding="utf-8").splitlines(keepends=True)
    pattern = re.compile(r"::error::The repository secret (\w+) is empty or not set\.")
    old = (
        '            echo "::error::The repository secret AWS_ACCOUNT_ID is empty or not set. Terry'
        ' sets it in step 8 of the bootstrap in infra/README.md."\n'
    )
    assert pattern.search(old)
    assert old != MISSING_LINE.format(name="AWS_ACCOUNT_ID")
    found = [line for line in lines if pattern.search(line)]
    assert found == [MISSING_LINE.format(name=name) for name in MISSING_LINES[workflow]]


def test_no_workflow_names_the_old_bootstrap_step() -> None:
    """No workflow points at "step 8 of the bootstrap", which is gone from infra/README.md.

    The check is proved able to find one.
    """
    pattern = re.compile(r"step 8 of the bootstrap|bootstrap in infra/README\.md")
    assert pattern.search("Terry sets it in step 8 of the bootstrap in infra/README.md.")
    for path in sorted(WORKFLOWS.glob("*.yml")):
        assert not pattern.search(path.read_text(encoding="utf-8")), path.name


def test_the_secret_messages_print_no_value() -> None:
    """D92: the message holds no expression and no variable, so it prints nothing of the run's."""
    assert "${{" not in MISSING_LINE
    assert "$" not in MISSING_LINE
    assert "`" not in MISSING_LINE, "A backquote in double quotes would run a command"


# The notice the web job prints when a Cloudflare secret the `cloudflare` stage sets is missing
# (D199, 3): it names the stage and the guide's section. `$missing` holds only the secrets' names,
# which the step sets itself, never a value (D92).
CLOUDFLARE_NOTICE = (
    'echo "::notice::The web app was not deployed, since a repository secret is not set: $missing.'
    " The setup command's cloudflare stage sets them (docs/setup.md 2.3).\""
)


def test_a_missing_cloudflare_secret_points_at_the_setup_commands_cloudflare_stage() -> None:
    """D199 (3): the web job's notice names the stage that sets the secrets, and the guide.

    The check is proved able to find one: the old line, which named Terry, is not the notice.
    """
    lines = [line.strip() for line in _web_deploy_run().splitlines()]
    notices = [line for line in lines if line.startswith('echo "::notice::')]
    old = (
        'echo "::notice::The web app was not deployed, since a repository secret is not set:'
        ' $missing. web/README.md says how Terry sets them."'
    )
    assert old != CLOUDFLARE_NOTICE
    assert notices == [CLOUDFLARE_NOTICE]
    assert "${{" not in CLOUDFLARE_NOTICE
    assert "`" not in CLOUDFLARE_NOTICE, "A backquote in double quotes would run a command"
    assert CLOUDFLARE_NOTICE.count("$") == 1, "Only the names the step set are printed"


def test_no_workflow_names_terry_as_the_one_who_sets_a_secret() -> None:
    """A fork's owner reads these messages: none MAY say Terry sets a secret.

    The check is proved able to find one.
    """
    pattern = re.compile(r"Terry sets (it|them)")
    assert pattern.search("web/README.md says how Terry sets them.")
    for path in sorted(WORKFLOWS.glob("*.yml")):
        assert not pattern.search(path.read_text(encoding="utf-8")), path.name


def _lint_files_text() -> str:
    return (WORKFLOWS / "lint-files.yml").read_text(encoding="utf-8")


def test_the_lint_files_workflow_pins_each_tool_by_version_and_sha256() -> None:
    """`actionlint` and `shellcheck` are each a pinned release with a 64-digit SHA-256 (D30, D77).

    The check is proved able to find one: a short hash is not a SHA-256.
    """
    pattern = re.compile(r"^      (\w+)_(VERSION|SHA256): (\S+)$", re.MULTILINE)
    assert not re.fullmatch(r"[0-9a-f]{64}", "8aca8db9")
    found = {(tool, kind): value for tool, kind, value in pattern.findall(_lint_files_text())}
    assert sorted(found) == [
        ("ACTIONLINT", "SHA256"),
        ("ACTIONLINT", "VERSION"),
        ("SHELLCHECK", "SHA256"),
        ("SHELLCHECK", "VERSION"),
    ]
    for tool in ("ACTIONLINT", "SHELLCHECK"):
        assert re.fullmatch(r"\d+\.\d+\.\d+", found[(tool, "VERSION")]), tool
        assert re.fullmatch(r"[0-9a-f]{64}", found[(tool, "SHA256")]), tool


def test_the_lint_files_workflow_checks_each_download_before_it_unpacks_it() -> None:
    """Each archive passes `sha256sum --check --strict` before `tar` reads it; none is `latest`."""
    text = _lint_files_text()
    archives = ("actionlint.tar.gz", "shellcheck.tar.xz")
    for archive in archives:
        check = text.index(f'  {archive}" | sha256sum --check --strict')
        unpack = text.index("tar -x", check)
        assert text.index(f"--output {archive}") < check < unpack, archive
    assert text.count("sha256sum --check --strict") == len(archives)
    assert "linux_amd64" in text
    assert "linux.x86_64" in text
    assert "/latest/" not in text


def test_the_lint_files_workflow_reads_no_secret_variable_or_credential() -> None:
    """It only runs the checks: read-only contents, no AWS and no secret, on a PR and on `main`."""
    text = _lint_files_text()
    assert "permissions:\n  contents: read\n" in text
    assert "pull_request:\n  push:\n    branches: [main]\n" in text
    for forbidden in ("secrets.", "vars.", "id-token", "aws-actions", "configure-aws-credentials"):
        assert forbidden not in text, forbidden


def test_the_lint_files_workflow_lints_every_tracked_workflow_and_shell_script() -> None:
    """Its lists come from `git ls-files`, by extension and shebang, and an empty list fails."""
    text = _lint_files_text()
    assert "git ls-files -z -- '.github/workflows/*.yml' '.github/workflows/*.yaml'" in text
    assert "git ls-files -z -- '*.sh' '*.bash'" in text
    assert 'git ls-files -z > "$RUNNER_TEMP/tracked-files.list"' in text
    assert 'IFS= read -r first_line < "$file" || true' in text
    assert text.count("-eq 0 ]") == len(("workflows", "scripts")), "An empty list fails its step"
    assert 'actionlint -color -shellcheck "$shellcheck_path" "${workflows[@]}"\n' in text
    assert '          shellcheck "${scripts[@]}"\n' in text


def test_the_lint_files_workflow_takes_a_shell_shebang_on_the_first_line_and_no_other() -> None:
    """The step's own pattern, from the workflow, against first lines it MUST and MUST NOT take.

    It sees only a file's first line, so a Markdown code block that shows a script is not taken.
    """
    found = re.search(r"^          shebang='([^']+)'$", _lint_files_text(), re.MULTILINE)
    assert found, "The shell step names its shebang pattern"
    shebang = re.compile(found.group(1))
    for line in (
        "#!/bin/sh",
        "#!/bin/bash",
        "#!/usr/bin/env bash",
        "#! /bin/bash -eu",
        "#!/usr/bin/env -S bash -e",
        "#!/bin/dash",
    ):
        assert shebang.search(line), line
    for line in ("#!/usr/bin/env python3", "#![deny(warnings)]", "#!/usr/bin/fish", "# sh", ""):
        assert not shebang.search(line), line


def test_the_lint_files_workflow_fails_on_any_finding() -> None:
    """Every step stops at its first failure, and no linter's failure is let pass unseen.

    Each linter is also proved able to find a fault before its pass is believed.
    """
    text = _lint_files_text()
    steps = ("install", "prove", "lint the workflows", "lint the shell scripts")
    runs = text.count("        run: |\n")
    assert runs == len(steps)
    assert text.count("        run: |\n          set -euo pipefail\n") == runs
    for forbidden in ("continue-on-error", "set +e", '"${scripts[@]}" |', '"${workflows[@]}" |'):
        assert forbidden not in text, forbidden
    assert "- name: Prove the linters find a known fault\n" in text
    assert 'if [ "$shellcheck_path" != "$RUNNER_TEMP/lint-tools/bin/shellcheck" ]; then' in text
