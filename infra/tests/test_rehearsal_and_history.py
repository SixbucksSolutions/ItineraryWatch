"""Tests of the rehearsal, the history function and their GitHub role (E0.4-T03-S02).

They also pin the four workflows that assume that role by hand: `rehearsal-run.yml`,
`history-show.yml`, `check-run.yml`, the checker's (E0.4-T04-S01), and `summary-run.yml`, the
notifier's (E0.6-T03-S01), whose own rules `test_notifier.py` pins. `deploy.yml`'s `sailing-ids`
job assumes it too (E0.8-T06-S01, D143), and `test_sailing_ids.py` pins it.
"""

import hashlib
import json
import re
import tomllib
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk.assertions import Template

from itinerarywatch_infra.app_stack import (
    CHECKER_STORE_SECONDS_PER_SEARCH,
    CHECKER_TIMEOUT_SECONDS,
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    HISTORY_HEADROOM_SECONDS,
    HISTORY_MANIFEST,
    HISTORY_PAGE_SECONDS,
    HISTORY_PAGE_SIZE,
    HISTORY_READ_SECONDS_PER_SEARCH,
    HISTORY_TABLE_ACTIONS,
    HISTORY_TIMEOUT_SECONDS,
    NOTIFIER_TIMEOUT_SECONDS,
    REHEARSAL_EMPTY_SECONDS,
    REHEARSAL_HEADROOM_SECONDS,
    REHEARSAL_MANIFEST,
    REHEARSAL_MARGIN_SECONDS,
    REHEARSAL_SEARCHES,
    REHEARSAL_TABLE_ACTIONS,
    REHEARSAL_TIMEOUT_SECONDS,
)
from itinerarywatch_infra.config import REHEARSAL_TABLE_NAME
from itinerarywatch_infra.searches import CELEBRITY_CANONICAL_PREFIX, canonical_search
from tests.instance import build_with

if TYPE_CHECKING:
    from collections.abc import Mapping
    from pathlib import Path

CRATES = REHEARSAL_MANIFEST.parent.parent
WORKFLOWS = CRATES.parent / ".github" / "workflows"
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
OIDC_HOST = "token.actions.githubusercontent.com"
# The example's repository, `example-owner/itinerarywatch`, by its immutable subject.
SUBJECT = "repo:example-owner@999999990001/itinerarywatch@999999990002:ref:refs/heads/main"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
REHEARSAL = "itinerarywatch-rehearsal"
REHEARSAL_ROLE = "itinerarywatch-rehearsal-execution"
HISTORY = "itinerarywatch-history"
HISTORY_ROLE = "itinerarywatch-history-execution"
CHECKER = "itinerarywatch-checker"
NOTIFIER = "itinerarywatch-notifier"
SAILING_IDS = "itinerarywatch-sailing-ids"
INVOKER_ROLE = "itinerarywatch-github-history"
PROBE = "itinerarywatch-probe"
DATA_TABLE = "itinerarywatch-data"
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)
# The rehearsal's timeout, 300 s, and the history function's, 900 s, which each workflow's read
# timeout MUST pass.
REHEARSAL_SECONDS = 300
# A step checks two searches (E0.6-T01-S04), sized at 240 s without the margin.
REHEARSAL_SEARCH_COUNT = 2
REHEARSAL_SIZED_SECONDS = 240
HISTORY_SECONDS = 900
MEMORY_MIB = 256
RETENTION_DAYS = 30
ONE_HOUR_IN_SECONDS = 3600
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _template(context: Mapping[str, object] | None = None) -> Template:
    # No asset is bundled, so that the tests build no Rust; `cdk synth` in CI builds it.
    app = build_with(context)
    stack = app.node.find_child(APP)
    assert isinstance(stack, Stack)
    return Template.from_stack(stack)


def _named(template: Template, kind: str, key: str, name: str) -> tuple[str, dict[str, Any]]:
    found = [
        (logical_id, resource["Properties"])
        for logical_id, resource in template.find_resources(kind).items()
        if resource["Properties"].get(key) == name
    ]
    assert len(found) == 1, (kind, name)
    return found[0]


def _function(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Lambda::Function", "FunctionName", name)


def _role(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::IAM::Role", "RoleName", name)


def _log_group(template: Template, function: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Logs::LogGroup", "LogGroupName", f"/aws/lambda/{function}")


def _table_id(template: Template, name: str) -> str:
    return _named(template, "AWS::DynamoDB::Table", "TableName", name)[0]


def _resolved(value: object) -> str:
    # An ARN is a join of pseudo parameters and the account; this renders it as CloudFormation
    # resolves it.
    if isinstance(value, str):
        return value
    assert isinstance(value, dict)
    if "Ref" in value:
        return {"AWS::Partition": "aws", "AWS::AccountId": ACCOUNT}[value["Ref"]]
    separator, parts = value["Fn::Join"]
    return str(separator).join(_resolved(part) for part in parts)


def _workflow(name: str) -> str:
    return (WORKFLOWS / name).read_text(encoding="utf-8")


# The crates.


@pytest.mark.parametrize(
    ("manifest", "name"),
    [(REHEARSAL_MANIFEST, "rehearsal-lambda"), (HISTORY_MANIFEST, "history-lambda")],
)
def test_each_crate_is_a_workspace_member_with_its_binary(manifest: Path, name: str) -> None:
    """Each function is built from its crate, whose binary has the crate's name."""
    assert manifest.is_file()
    workspace = tomllib.loads((CRATES / "Cargo.toml").read_text(encoding="utf-8"))
    assert name in workspace["workspace"]["members"]
    package = tomllib.loads(manifest.read_text(encoding="utf-8"))
    assert package["package"]["name"] == name
    assert package["lints"] == {"workspace": True}
    assert (manifest.parent / "src" / "main.rs").is_file()


def test_the_rehearsal_writes_the_rehearsal_table_named_in_its_crate() -> None:
    """The table is fixed in the crate, not configured, and is the stack's rehearsal table."""
    source = (CRATES / "rehearsal-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert f'pub const REHEARSAL_TABLE: &str = "{REHEARSAL_TABLE_NAME}";' in source
    assert REHEARSAL_TABLE_NAME == REHEARSAL


def test_the_rehearsals_search_urls_are_ones_synth_accepts() -> None:
    """Each rehearsal search URL, a pub constant of the crate, is one synth's mirror reads.

    The notifier's rehearsal watch holds them (E0.6-T02-S01), and a watch's URL is matched to a
    search by its canonical form, so each MUST have one, and a line's own.
    """
    source = (CRATES / "rehearsal-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    urls = {
        name: re.search(
            rf'pub const REHEARSAL_{name}_URL: &str =\s*"([^"]+)";',
            source,
        )
        for name in ("CELEBRITY", "NORWEGIAN")
    }
    assert all(urls.values()), "The pattern finds both constants"
    celebrity, norwegian = (match.group(1) for match in urls.values() if match)
    assert celebrity == TERRY
    assert canonical_search(celebrity).startswith(CELEBRITY_CANONICAL_PREFIX)
    assert canonical_search(norwegian) == (
        "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14"
    )


def test_the_norwegian_rehearsal_responses_are_the_hashes_their_readme_gives() -> None:
    """Each derived file's size and sha256 are in `fixtures/norwegian/README.md`, as it says."""
    folder = CRATES.parent / "fixtures" / "norwegian" / "rehearsal"
    readme = (folder.parent / "README.md").read_text(encoding="utf-8")
    files = sorted(folder.iterdir())
    assert len(files) == 4  # noqa: PLR2004 - the search, the sailings and two events.
    for file in files:
        data = file.read_bytes()
        row = f"| `{file.name}` | {len(data)} | `{hashlib.sha256(data).hexdigest()}` |"
        assert row in readme, file.name
    text = "".join(file.read_text(encoding="utf-8") for file in files)
    assert not re.search(r"key|token|cookie|secret", text, re.IGNORECASE)


def test_the_rehearsal_role_holds_every_call_the_store_makes() -> None:
    """The rehearsal calls the store's every method, its Scans and a sailing's id's calls included.

    A check makes each sailing's id (E0.8-T06-S01, D143), in the rehearsal's table too.
    """
    source = "".join(
        (CRATES / "store" / "src" / name).read_text(encoding="utf-8")
        for name in ("lib.rs", "sailing_ids.rs")
    )
    calls = set(re.findall(r"\.client\s*\.\s*([a-z_]+)\(\)", source))
    assert "scan" in calls, "The pattern finds the call step 1 makes"
    actions = {"dynamodb:" + "".join(part.title() for part in call.split("_")) for call in calls}
    assert actions == set(REHEARSAL_TABLE_ACTIONS)


def test_the_history_function_reads_through_the_view_only() -> None:
    """The history crate writes nothing, and its view reads through `Query` methods only.

    `history_view`'s own test pins the four store methods it calls, each a `Query`.
    """
    source = (CRATES / "history-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    source += (CRATES / "history-lambda" / "src" / "main.rs").read_text(encoding="utf-8")
    for write in ("put", "put_check_if_absent", "put_search", "delete_every_item", "record_check"):
        assert f"{write}(" not in source, write
    assert HISTORY_TABLE_ACTIONS == ("dynamodb:Query",)


# The timeouts.


def test_the_rehearsals_timeout_is_its_store_budgets() -> None:
    """Emptying, 30 s; each of 2 searches' check and history, 60 s and 30 s; 30 s; 60 s: 300 s."""
    assert REHEARSAL_SEARCHES == REHEARSAL_SEARCH_COUNT
    assert REHEARSAL_TIMEOUT_SECONDS == (
        REHEARSAL_EMPTY_SECONDS
        + REHEARSAL_SEARCHES * (CHECKER_STORE_SECONDS_PER_SEARCH + HISTORY_READ_SECONDS_PER_SEARCH)
        + REHEARSAL_HEADROOM_SECONDS
        + REHEARSAL_MARGIN_SECONDS
    )
    assert REHEARSAL_TIMEOUT_SECONDS == REHEARSAL_SECONDS
    # The margin is above the sizing, never a part of it.
    assert REHEARSAL_TIMEOUT_SECONDS - REHEARSAL_MARGIN_SECONDS == REHEARSAL_SIZED_SECONDS
    # Each part holds at least two of the store's calls at their full 15 s, retries included.
    for part in (REHEARSAL_EMPTY_SECONDS, HISTORY_READ_SECONDS_PER_SEARCH):
        assert part >= 2 * DYNAMODB_CALL_TIMEOUT_SECONDS


def test_the_history_functions_timeout_covers_a_page() -> None:
    """A page's 10 searches at 30 s each and 30 s once, 330 s, fit 900 s, however many pages."""
    assert HISTORY_PAGE_SIZE == 10  # noqa: PLR2004 - `history-lambda`'s `PAGE_SIZE`.
    assert HISTORY_HEADROOM_SECONDS == 30  # noqa: PLR2004
    assert HISTORY_PAGE_SECONDS == HISTORY_PAGE_SIZE * HISTORY_READ_SECONDS_PER_SEARCH + 30
    assert HISTORY_PAGE_SECONDS == 330  # noqa: PLR2004
    assert HISTORY_PAGE_SECONDS <= HISTORY_TIMEOUT_SECONDS == HISTORY_SECONDS
    _, function = _function(_template(), HISTORY)
    assert function["Timeout"] == HISTORY_SECONDS


@pytest.mark.parametrize(
    ("workflow", "timeout"),
    [
        ("rehearsal-run.yml", REHEARSAL_TIMEOUT_SECONDS),
        ("history-show.yml", HISTORY_TIMEOUT_SECONDS),
        # The checker's timeout is Lambda's longest (E0.5-T03-S01).
        ("check-run.yml", CHECKER_TIMEOUT_SECONDS),
        ("summary-run.yml", NOTIFIER_TIMEOUT_SECONDS),
    ],
)
def test_each_workflow_waits_longer_than_its_function(workflow: str, timeout: int) -> None:
    """The AWS CLI's read timeout passes the function's, so a slow call is never sent again."""
    text = _workflow(workflow)
    reads = [int(seconds) for seconds in re.findall(r"--cli-read-timeout (\d+)", text)]
    assert len(set(reads)) == 1, "One read timeout"
    assert len(reads) == text.count("aws lambda invoke")
    assert reads[0] > timeout
    assert 'AWS_MAX_ATTEMPTS: "1"' in text
    # Each invoking job's own timeout, in minutes, outlasts the read timeout. check-run.yml has two
    # jobs, `searches` and `check`, and each invokes once.
    jobs = text.split("\n  check:\n") if workflow == "check-run.yml" else [text]
    for job in jobs:
        found = re.findall(r"^    timeout-minutes: (\d+)$", job, re.MULTILINE)
        minutes = [int(value) for value in found]
        assert len(minutes) == 1
        assert minutes[0] * 60 > reads[0]
        assert job.count("aws lambda invoke") == 1


def test_the_check_workflow_invokes_each_search_one_at_a_time_and_renders_each_answer() -> None:
    """One matrix job a search, one at a time, none stopping the rest, each with its id."""
    text = _workflow("check-run.yml")
    check = text.split("\n  check:\n")[1]
    assert "CHECKER_FUNCTION: itinerarywatch-checker\n" in text
    assert "checker_searches" not in text
    assert "      max-parallel: 1\n" in check
    assert "      fail-fast: false\n" in check
    assert "search: ${{ fromJSON(needs.searches.outputs.ids) }}" in check
    assert "SEARCH_ID: ${{ matrix.search }}" in check
    assert '[[ "$SEARCH_ID" =~ ^[0-9a-f]{64}$ ]]' in check
    assert '--payload "{\\"searchId\\":\\"$SEARCH_ID\\"}"' in check
    assert "'.searchId == $id and (.searches | length) == 1'" in check
    assert "--payload '{}'" not in text
    assert "python3 -I scripts/history_summary.py check " in check
    # No check job runs on a day with no search: an empty matrix is an error to GitHub.
    assert "needs.searches.outputs.count != '0'" in check
    # Each job assumes the role for itself, and none names an environment.
    assert text.count("aws-actions/configure-aws-credentials@") == 2  # noqa: PLR2004
    assert check.count("aws-actions/configure-aws-credentials@") == 1
    assert "${{ strategy.job-index }}" in check, "An id is too long for a session's name"
    assert re.search(r"^\s+environment:", text, re.MULTILINE) is None


def test_the_check_workflows_searches_job_lists_them_through_the_checker() -> None:
    """The first job invokes the checker with `{"list": "searches"}`: the role stays invoke-only."""
    text = _workflow("check-run.yml")
    searches = text.split("\n  searches:\n")[1].split("\n  check:\n")[0]
    assert '--payload \'{"list":"searches"}\'' in searches
    assert "configure-aws-credentials@" in searches
    assert 'test("^[0-9a-f]{64}$")' in searches
    assert '[ "$count" -gt 256 ]' in searches, "GitHub's matrix holds 256 jobs at most"
    assert "uv run" not in text, "No configuration is read from the commit"


def test_the_history_workflow_pages_until_next_is_null() -> None:
    """`{}`, then `{"after": next}` while `next` is an id after the last; each page shown."""
    text = _workflow("history-show.yml")
    assert "payload='{}'" in text
    assert 'payload="{\\"after\\":\\"$after\\"}"' in text
    assert 'if .next == null then "" else .next end' in text
    assert '[[ "$next" =~ ^[0-9a-f]{64}$ ]]' in text
    assert '[[ "$next" > "$after" ]]' in text, "A `next` that does not move forward stops the run"
    assert "python3 -I scripts/history_summary.py history " in text
    assert '--payload "$payload"' in text


# The functions.


@pytest.mark.parametrize("name", [REHEARSAL, HISTORY])
def test_each_function_is_a_rust_function_on_arm64(name: str) -> None:
    """Each runs on `provided.al2023` on arm64, by its fixed name, with its pinned timeout."""
    _, function = _function(_template(), name)
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == {REHEARSAL: REHEARSAL_SECONDS, HISTORY: HISTORY_SECONDS}[name]
    assert function["MemorySize"] == MEMORY_MIB
    assert PROJECT_TAG in function["Tags"]


def test_one_rehearsal_step_runs_at_a_time_and_the_history_is_unreserved() -> None:
    """Two steps at once would race on one table; the history function only reads."""
    template = _template()
    assert _function(template, REHEARSAL)[1]["ReservedConcurrentExecutions"] == 1
    assert "ReservedConcurrentExecutions" not in _function(template, HISTORY)[1]


def test_the_rehearsal_is_never_retried_asynchronously() -> None:
    """The workflow invokes synchronously; were it invoked asynchronously, Lambda retries none."""
    template = _template()
    rehearsal_id, _ = _function(template, REHEARSAL)
    configs = [
        config["Properties"]
        for config in template.find_resources("AWS::Lambda::EventInvokeConfig").values()
        if config["Properties"]["FunctionName"] == {"Ref": rehearsal_id}
    ]
    assert configs == [
        {"FunctionName": {"Ref": rehearsal_id}, "MaximumRetryAttempts": 0, "Qualifier": "$LATEST"},
    ]


def test_the_rehearsal_has_no_environment() -> None:
    """Its table and search are fixed in its crate, so it is told nothing."""
    _, function = _function(_template(), REHEARSAL)
    assert "Environment" not in function


def test_the_history_function_is_told_the_checkers_table_alone() -> None:
    """The data table, in the checker's variable; no searches, which are the watches' (D110)."""
    template = _template()
    _, history = _function(template, HISTORY)
    _, checker = _function(template, CHECKER)
    variables = history["Environment"]["Variables"]
    assert variables == {"ITINERARYWATCH_TABLE": DATA_TABLE}
    assert checker["Environment"]["Variables"]["ITINERARYWATCH_TABLE"] == DATA_TABLE


@pytest.mark.parametrize(("name", "role"), [(REHEARSAL, REHEARSAL_ROLE), (HISTORY, HISTORY_ROLE)])
def test_each_function_runs_as_its_own_role_and_logs_to_its_own_group(name: str, role: str) -> None:
    """Its role is its own execution role, and its log group the one made beside it."""
    template = _template()
    _, function = _function(template, name)
    role_id, _ = _role(template, role)
    log_group_id, log_group = _log_group(template, name)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert PROJECT_TAG in log_group["Tags"]


def _execution_policies(template: Template, role_name: str) -> dict[str, Any]:
    _, role = _role(template, role_name)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    return {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}


def _own_logs(template: Template, function: str) -> list[dict[str, Any]]:
    log_group_id, _ = _log_group(template, function)
    return [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]


def test_the_rehearsal_may_only_use_the_rehearsal_table_and_write_its_own_logs() -> None:
    """Five calls on the rehearsal table, the data table never, and its own log group."""
    template = _template()
    policies = _execution_policies(template, REHEARSAL_ROLE)
    assert sorted(policies) == ["ReadWriteRehearsal", "WriteOwnLogs"]
    assert policies["ReadWriteRehearsal"]["Statement"] == [
        {
            "Action": [
                "dynamodb:DeleteItem",
                "dynamodb:GetItem",
                "dynamodb:PutItem",
                "dynamodb:Query",
                "dynamodb:Scan",
            ],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [_table_id(template, REHEARSAL), "Arn"]},
        },
    ]
    assert policies["WriteOwnLogs"]["Statement"] == _own_logs(template, REHEARSAL)
    assert _table_id(template, DATA_TABLE) not in json.dumps(policies)


def test_the_history_function_may_only_query_the_data_table_and_write_its_own_logs() -> None:
    """One read action on the data table, and its own log group: no write of any item."""
    template = _template()
    policies = _execution_policies(template, HISTORY_ROLE)
    assert sorted(policies) == ["ReadHistory", "WriteOwnLogs"]
    assert policies["ReadHistory"]["Statement"] == [
        {
            "Action": "dynamodb:Query",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [_table_id(template, DATA_TABLE), "Arn"]},
        },
    ]
    assert policies["WriteOwnLogs"]["Statement"] == _own_logs(template, HISTORY)
    template.resource_count_is("AWS::IAM::Policy", 0)


@pytest.mark.parametrize("name", [REHEARSAL_ROLE, HISTORY_ROLE, INVOKER_ROLE])
def test_every_role_carries_the_boundary_and_the_tag(name: str) -> None:
    """Each role this story adds carries `itinerarywatch-boundary` (D47) and the tag (D46)."""
    _, role = _role(_template(), name)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


# The GitHub role.


def test_the_invoker_trusts_only_main_by_the_immutable_subject() -> None:
    """Exactly the probe invoker's trust: GitHub's OIDC, main only, StringEquals (D50, D51)."""
    template = _template()
    _, role = _role(template, INVOKER_ROLE)
    _, probe_invoker = _role(template, "itinerarywatch-github-probe")
    trust = role["AssumeRolePolicyDocument"]
    assert trust == probe_invoker["AssumeRolePolicyDocument"]
    assert trust["Statement"] == [
        {
            "Action": "sts:AssumeRoleWithWebIdentity",
            "Condition": {
                "StringEquals": {
                    f"{OIDC_HOST}:aud": "sts.amazonaws.com",
                    f"{OIDC_HOST}:sub": SUBJECT,
                },
            },
            "Effect": "Allow",
            "Principal": {
                "Federated": f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}",
            },
        },
    ]
    text = json.dumps(trust)
    assert "*" not in text
    assert "StringLike" not in text
    assert role["MaxSessionDuration"] == ONE_HOUR_IN_SECONDS
    template.resource_count_is("AWS::IAM::OIDCProvider", 0)


def test_the_invoker_may_only_invoke_its_five_functions() -> None:
    """Its one permission is `lambda:InvokeFunction` on the five functions' ARNs, no other.

    The notifier was added by E0.6-T03-S01, for `summary-run.yml`, and the sailing ids' backfill by
    E0.8-T06-S01, for `deploy.yml`'s `sailing-ids` job (D143, 5).
    """
    template = _template()
    _, role = _role(template, INVOKER_ROLE)
    assert "ManagedPolicyArns" not in role
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeHistoryFunctions"]
    statements = role["Policies"][0]["PolicyDocument"]["Statement"]
    assert len(statements) == 1
    statement = statements[0]
    assert sorted(statement) == ["Action", "Effect", "Resource"]
    assert (statement["Action"], statement["Effect"]) == ("lambda:InvokeFunction", "Allow")
    # CDK MAY order the ARNs either way; the set is what matters.
    resources = sorted(json.dumps(resource) for resource in statement["Resource"])
    assert resources == sorted(
        json.dumps({"Fn::GetAtt": [_function(template, name)[0], "Arn"]})
        for name in (CHECKER, REHEARSAL, HISTORY, NOTIFIER, SAILING_IDS)
    )
    assert _function(template, PROBE)[0] not in json.dumps(role)


def test_the_probe_invoker_is_unchanged() -> None:
    """The probe's role still MAY invoke the probe alone."""
    template = _template()
    _, role = _role(template, "itinerarywatch-github-probe")
    assert role["Policies"] == [
        {
            "PolicyDocument": {
                "Statement": [
                    {
                        "Action": "lambda:InvokeFunction",
                        "Effect": "Allow",
                        "Resource": {"Fn::GetAtt": [_function(template, PROBE)[0], "Arn"]},
                    },
                ],
                "Version": "2012-10-17",
            },
            "PolicyName": "InvokeProbe",
        },
    ]


def test_the_invoker_follows_the_configured_repository() -> None:
    """Another instance's repository and branch reach the invoker's trust, as the probe's do."""
    _, role = _role(
        _template(
            {
                "githubRepository": "example/their-fork",
                "githubOwnerId": "1234",
                "githubRepositoryId": "56789",
                "githubBranch": "release/1",
            },
        ),
        INVOKER_ROLE,
    )
    condition = role["AssumeRolePolicyDocument"]["Statement"][0]["Condition"]["StringEquals"]
    assert condition[f"{OIDC_HOST}:sub"] == (
        "repo:example@1234/their-fork@56789:ref:refs/heads/release/1"
    )


def test_every_name_this_story_sets_has_the_project_prefix() -> None:
    """The functions, their log groups and the three roles start with `itinerarywatch-`."""
    template = _template()
    names = [
        _function(template, REHEARSAL)[1]["FunctionName"],
        _function(template, HISTORY)[1]["FunctionName"],
        _log_group(template, REHEARSAL)[1]["LogGroupName"].removeprefix("/aws/lambda/"),
        _log_group(template, HISTORY)[1]["LogGroupName"].removeprefix("/aws/lambda/"),
        _role(template, REHEARSAL_ROLE)[1]["RoleName"],
        _role(template, HISTORY_ROLE)[1]["RoleName"],
        _role(template, INVOKER_ROLE)[1]["RoleName"],
    ]
    assert all(name.startswith("itinerarywatch-") for name in names)


# The workflows' shared rules, as `probe-run.yml` sets them.


@pytest.mark.parametrize(
    "workflow",
    ["rehearsal-run.yml", "history-show.yml", "check-run.yml", "summary-run.yml"],
)
def test_each_workflow_runs_by_hand_on_main_with_the_history_role(workflow: str) -> None:
    """Dispatch only, the main guard, no environment, OIDC, the account id the one secret (D92)."""
    text = _workflow(workflow)
    assert re.search(r"^on:\n  workflow_dispatch:", text, re.MULTILINE)
    assert "    if: github.ref == 'refs/heads/main'\n" in text
    assert not re.search(r"^\s+environment:", text, re.MULTILINE), "Only a comment names it"
    assert set(re.findall(r"secrets\.(\w+)", text)) == {"AWS_ACCOUNT_ID"}, "No other secret"
    # One variable, the instance's region alone, and no other (D92, D147 6; test_workflows.py).
    region = "  AWS_REGION: ${{ fromJSON(vars.ITINERARYWATCH_INSTANCE).awsRegion }}\n"
    assert text.count("vars.") == 1
    assert region in text
    assert "id-token: write" in text
    assert f"role/{INVOKER_ROLE}\n" in text
    assert "mask-aws-account-id: true" in text
    assert 'echo "::add-mask::$AWS_ACCOUNT_ID"' in text
    assert "cancel-in-progress: false" in text
    assert "--invocation-type" not in text, "RequestResponse, the default, is synchronous"


def test_the_rehearsal_workflow_offers_steps_1_to_4_only() -> None:
    """Its one input is a choice of the four steps, sent as a number."""
    text = _workflow("rehearsal-run.yml")
    assert re.search(
        r"      step:\n(?:        .*\n)*?        type: choice\n        options:\n"
        r"          - \"1\"\n          - \"2\"\n          - \"3\"\n          - \"4\"\n",
        text,
    )
    assert '--payload "{\\"step\\": $STEP}"' in text
