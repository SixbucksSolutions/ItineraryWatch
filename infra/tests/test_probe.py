"""Tests of the probe in the application stack (E0.2-T04-S01, D51), over its template."""

import json
import re
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk.assertions import Template

from itinerarywatch_infra.app_stack import (
    CELEBRITY_MAX_REQUESTS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    NORWEGIAN_DEADLINE_SECONDS,
    NORWEGIAN_MAX_REQUESTS,
    NORWEGIAN_REQUEST_ALLOWANCE_SECONDS,
    PROBE_HEADROOM_SECONDS,
    PROBE_MANIFEST,
    PROBE_READS_SECONDS,
    PROBE_TIMEOUT,
    READER_REQUEST_TIMEOUT_SECONDS,
    REQUEST_WINDOWS,
)
from tests.instance import build_with

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = PROBE_MANIFEST.parent.parent
WORKFLOW = CRATES.parent / ".github" / "workflows" / "probe-run.yml"
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
OIDC_HOST = "token.actions.githubusercontent.com"
# The example's repository, `example-owner/itinerarywatch`, by its immutable subject.
SUBJECT = "repo:example-owner@999999990001/itinerarywatch@999999990002:ref:refs/heads/main"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-probe"
EXECUTION_ROLE = "itinerarywatch-probe-execution"
INVOKER_ROLE = "itinerarywatch-github-probe"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
TIMEOUT_SECONDS = 810
# Reqwest 0.13.5's blocking client gives one request's timeout to the headers and again, fresh, to
# the body, so a request MAY take two windows.
WINDOWS_PER_REQUEST = 2
MEMORY_MIB = 256
SECONDS_PER_MINUTE = 60
# What the job's other steps MAY take: the runner's start, the AWS login, the summary.
OTHER_STEPS_SECONDS = 180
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
    """The one resource of `kind` whose property `key` is `name`: the stack holds others."""
    found = [
        (logical_id, resource["Properties"])
        for logical_id, resource in template.find_resources(kind).items()
        if resource["Properties"].get(key) == name
    ]
    assert len(found) == 1, (kind, name)
    return found[0]


def _probe_function(template: Template) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Lambda::Function", "FunctionName", FUNCTION)


def _probe_log_group(template: Template) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)


def _role(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    roles = [
        (logical_id, resource["Properties"])
        for logical_id, resource in template.find_resources("AWS::IAM::Role").items()
        if resource["Properties"]["RoleName"] == name
    ]
    assert len(roles) == 1, name
    return roles[0]


def _resolved(value: object) -> str:
    # The boundary's ARN is a join of the partition pseudo parameter and the account; this renders
    # it as CloudFormation resolves it.
    if isinstance(value, str):
        return value
    assert isinstance(value, dict)
    if "Ref" in value:
        return {"AWS::Partition": "aws", "AWS::AccountId": ACCOUNT}[value["Ref"]]
    separator, parts = value["Fn::Join"]
    return str(separator).join(_resolved(part) for part in parts)


def test_the_stack_holds_the_probe_the_checker_and_nothing_else() -> None:
    """The probe's function, log group, role and invoker role, and no OIDC provider (D51).

    Beside them are the two tables (E0.4-T01-S03), which `test_tables.py` checks; the checker's
    function, its asynchronous invocation's settings, its log group and its role, the checks queue,
    its dead-letter queue and the queue's trigger of the checker, and the dispatcher's function, its
    asynchronous invocation's settings, its log group, its role, its schedule and that schedule's
    role (E0.7-T04-S01), which `test_checker.py` checks; and the rehearsal's function, its
    asynchronous invocation's settings, its log group and its role, the history function, its log
    group and its role, and the role GitHub assumes to invoke them and the checker (E0.4-T03-S02),
    which `test_rehearsal_and_history.py` checks; and SES's domain identity, the notifier's
    function, its asynchronous invocation's settings, its log group, its role, its schedule and
    that schedule's role (E0.6-T03-S01), which `test_notifier.py` checks;
    and the API's HTTP API, integration, route and stage, its function, its permission for API
    Gateway, its log group and its role, with no custom domain while no certificate id is given
    (E0.7-T04-S02), and its asynchronous invocation's settings, its warming schedule and that
    schedule's role (E0.8-T02-S03), which `test_api.py` checks; and the sailing ids' backfill's
    function, its asynchronous invocation's settings, its log group and its role (E0.8-T06-S01),
    which `test_sailing_ids.py` checks.
    """
    resources = _template({"apiCertificateId": None}).to_json()["Resources"].values()
    assert sorted(resource["Type"] for resource in resources) == [
        "AWS::ApiGatewayV2::Api",
        "AWS::ApiGatewayV2::Integration",
        "AWS::ApiGatewayV2::Route",
        "AWS::ApiGatewayV2::Stage",
        "AWS::DynamoDB::Table",
        "AWS::DynamoDB::Table",
        *["AWS::IAM::Role"] * 13,
        *["AWS::Lambda::EventInvokeConfig"] * 6,
        "AWS::Lambda::EventSourceMapping",
        *["AWS::Lambda::Function"] * 8,
        "AWS::Lambda::Permission",
        *["AWS::Logs::LogGroup"] * 8,
        "AWS::SES::EmailIdentity",
        *["AWS::SQS::Queue"] * 2,
        *["AWS::Scheduler::Schedule"] * 3,
    ]


def test_the_probe_crate_is_where_the_stack_builds_it_from() -> None:
    """The manifest the function is built from is the workspace's probe crate."""
    assert PROBE_MANIFEST.is_file()
    assert PROBE_MANIFEST.parent.name == "probe"
    assert PROBE_MANIFEST.parent.parent.name == "crates"


def _crate_constant(crate_file: str, pattern: str) -> int:
    """The integer that `pattern`'s one group captures in a file of the crates."""
    match = re.search(pattern, (CRATES / crate_file).read_text(encoding="utf-8"))
    assert match is not None, f"{crate_file} no longer matches {pattern}"
    return int(match.group(1))


def test_the_crates_limits_are_the_ones_the_timeout_is_sized_from() -> None:
    """The timeout's arithmetic holds the crates' own limits: a change to one fails here."""
    transport = r"const TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("celebrity/src/transport.rs", transport) == (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    assert _crate_constant("norwegian/src/transport.rs", transport) == (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    # Celebrity: one request for each page, at most `MAX_PAGES` (D57).
    max_pages = _crate_constant("celebrity/src/lib.rs", r"pub const MAX_PAGES: u32 = (\d+);")
    assert max_pages == CELEBRITY_MAX_REQUESTS
    # Norwegian (D89): at most `MAX_REQUESTS` requests, within `DEADLINE`, and no request starts
    # with less than `REQUEST_ALLOWANCE` of it left.
    adapter = "norwegian/src/adapter.rs"
    assert _crate_constant(adapter, r"pub const MAX_REQUESTS: usize = (\d+);") == (
        NORWEGIAN_MAX_REQUESTS
    )
    deadline_minutes = _crate_constant(
        adapter,
        r"pub const DEADLINE: Duration = Duration::from_mins\((\d+)\);",
    )
    assert deadline_minutes * SECONDS_PER_MINUTE == NORWEGIAN_DEADLINE_SECONDS
    allowance = _crate_constant(
        adapter,
        r"pub const REQUEST_ALLOWANCE: Duration = Duration::from_secs\((\d+)\);",
    )
    assert allowance == NORWEGIAN_REQUEST_ALLOWANCE_SECONDS


def test_the_crates_limits_are_the_documented_ones() -> None:
    """Norwegian's read is at most 49 requests within 780 s (D89), each allowed two windows."""
    assert NORWEGIAN_MAX_REQUESTS == 49  # noqa: PLR2004
    assert NORWEGIAN_DEADLINE_SECONDS == 780  # noqa: PLR2004
    assert NORWEGIAN_REQUEST_ALLOWANCE_SECONDS == WINDOWS_PER_REQUEST * (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    assert NORWEGIAN_REQUEST_ALLOWANCE_SECONDS == 30  # noqa: PLR2004


def test_the_timeout_outlasts_the_slower_line_with_headroom() -> None:
    """The two lines are read at once, so Lambda waits for the slower one, plus its headroom."""
    assert REQUEST_WINDOWS == WINDOWS_PER_REQUEST
    celebrity_seconds = (
        CELEBRITY_MAX_REQUESTS * WINDOWS_PER_REQUEST * READER_REQUEST_TIMEOUT_SECONDS
    )
    # Celebrity's 5 pages of 2 windows of 15 s are 150 s, shorter than Norwegian's 780 s deadline,
    # which sets the probe's reads.
    assert celebrity_seconds == 150  # noqa: PLR2004
    assert celebrity_seconds < NORWEGIAN_DEADLINE_SECONDS
    assert max(celebrity_seconds, NORWEGIAN_DEADLINE_SECONDS) == PROBE_READS_SECONDS
    assert PROBE_READS_SECONDS == NORWEGIAN_DEADLINE_SECONDS
    assert PROBE_HEADROOM_SECONDS >= NORWEGIAN_REQUEST_ALLOWANCE_SECONDS
    assert PROBE_READS_SECONDS + PROBE_HEADROOM_SECONDS == TIMEOUT_SECONDS
    assert TIMEOUT_SECONDS > NORWEGIAN_DEADLINE_SECONDS
    assert TIMEOUT_SECONDS <= LAMBDA_MAX_TIMEOUT_SECONDS


def test_the_workflow_waits_longer_than_the_probe() -> None:
    """`probe-run.yml`'s read timeout passes the probe's 810 s, so a slow read is never cut off."""
    text = WORKFLOW.read_text(encoding="utf-8")
    reads = [int(seconds) for seconds in re.findall(r"--cli-read-timeout (\d+)", text)]
    assert len(reads) == 1, "One invocation a run"
    assert PROBE_TIMEOUT.to_seconds() == TIMEOUT_SECONDS
    assert reads[0] > TIMEOUT_SECONDS
    assert 'AWS_MAX_ATTEMPTS: "1"' in text
    found = re.findall(r"^    timeout-minutes: (\d+)$", text, re.MULTILINE)
    minutes = [int(value) for value in found]
    assert len(minutes) == 1
    # The job's own timeout leaves room for its other steps beside the invocation.
    assert minutes[0] * SECONDS_PER_MINUTE >= reads[0] + OTHER_STEPS_SECONDS


def test_the_function_is_a_rust_function_on_arm64() -> None:
    """The probe runs on `provided.al2023` on arm64, by its fixed name (D35, D46)."""
    _, function = _probe_function(_template())
    assert function["FunctionName"] == FUNCTION
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert PROJECT_TAG in function["Tags"]
    # No environment: the searches are fixed in the code, and nothing else is configured.
    assert "Environment" not in function


def test_the_function_runs_as_its_own_role_and_logs_to_its_own_group() -> None:
    """The function's role is the execution role, and its log group the one made beside it."""
    template = _template()
    _, function = _probe_function(template)
    role_id, _ = _role(template, EXECUTION_ROLE)
    log_group_id, _ = _probe_log_group(template)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}


def test_the_log_group_is_named_for_the_function_and_has_a_retention() -> None:
    """The log group carries the prefix, a retention and the project's tag (D46)."""
    _, log_group = _probe_log_group(_template())
    assert log_group["LogGroupName"] == LOG_GROUP
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert PROJECT_TAG in log_group["Tags"]


def test_the_execution_role_may_only_write_its_own_logs() -> None:
    """The function's role is Lambda's alone, with one inline policy on its log group."""
    template = _template()
    _, role = _role(template, EXECUTION_ROLE)
    log_group_id, _ = _probe_log_group(template)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["WriteOwnLogs"]
    assert role["Policies"][0]["PolicyDocument"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]
    template.resource_count_is("AWS::IAM::Policy", 0)


@pytest.mark.parametrize("name", [EXECUTION_ROLE, INVOKER_ROLE])
def test_both_roles_carry_the_boundary_and_the_tag(name: str) -> None:
    """Each role the probe adds carries `itinerarywatch-boundary` (D47) and the tag (D46)."""
    _, role = _role(_template(), name)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


def test_the_invoker_trusts_only_main_by_the_immutable_subject() -> None:
    """The invoker role trusts GitHub's OIDC for `main` only, by exact StringEquals (D50, D51)."""
    _, role = _role(_template(), INVOKER_ROLE)
    trust = role["AssumeRolePolicyDocument"]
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
    assert "repo:example-owner/itinerarywatch:" not in text
    assert role["MaxSessionDuration"] == ONE_HOUR_IN_SECONDS


def test_the_invoker_references_the_provider_and_creates_none() -> None:
    """The OIDC provider is the deploy-role stack's; the application stack MUST NOT create one."""
    template = _template()
    template.resource_count_is("AWS::IAM::OIDCProvider", 0)
    assert "Custom::AWSCDKOpenIdConnectProvider" not in json.dumps(template.to_json())


def test_the_invoker_may_only_invoke_the_probe() -> None:
    """The invoker's one permission is `lambda:InvokeFunction` on the probe function alone (D51)."""
    template = _template()
    _, role = _role(template, INVOKER_ROLE)
    function_id, _ = _probe_function(template)
    assert "ManagedPolicyArns" not in role
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeProbe"]
    assert role["Policies"][0]["PolicyDocument"]["Statement"] == [
        {
            "Action": "lambda:InvokeFunction",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [function_id, "Arn"]},
        },
    ]


def test_every_name_the_probe_sets_has_the_project_prefix() -> None:
    """The function, the log group and both roles are named with `itinerarywatch` (D46, D47)."""
    template = _template()
    _, function = _probe_function(template)
    _, log_group = _probe_log_group(template)
    names = [
        function["FunctionName"],
        log_group["LogGroupName"].removeprefix("/aws/lambda/"),
        _role(template, EXECUTION_ROLE)[1]["RoleName"],
        _role(template, INVOKER_ROLE)[1]["RoleName"],
    ]
    assert sorted(names) == sorted([FUNCTION, FUNCTION, EXECUTION_ROLE, INVOKER_ROLE])
    assert all(name.startswith("itinerarywatch-") for name in names)


def test_without_an_account_the_provider_arn_uses_the_pseudo_parameter(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """CI synthesizes with no account; the provider's ARN then names CloudFormation's account."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    _, role = _role(_template(), INVOKER_ROLE)
    federated = role["AssumeRolePolicyDocument"]["Statement"][0]["Principal"]["Federated"]
    assert _resolved(federated) == f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}"
    assert {"Ref": "AWS::AccountId"} in federated["Fn::Join"][1]


def test_the_invoker_follows_the_configured_repository() -> None:
    """Another instance's repository and branch reach the invoker's trust, as the deploy role's."""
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
