"""Tests of the sailing ids' backfill, its role and its log group (E0.8-T06-S01, D143).

RFC 2119 keywords; the capitals are load-bearing.

The backfill is a function of its own, `itinerarywatch-sailing-ids`, whose role MAY scan the data
table and read, put and delete its items, and nothing else (D143, 4). `deploy.yml`'s `sailing-ids`
job invokes it through `itinerarywatch-github-history`; `test_workflows.py` pins that job.
"""

import json
import re
import tomllib
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk.assertions import Template

from app import build
from itinerarywatch_infra.app_stack import (
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    SAILING_IDS_BINARY,
    SAILING_IDS_MANIFEST,
    SAILING_IDS_TABLE_ACTIONS,
    SAILING_IDS_TIMEOUT_SECONDS,
)
from itinerarywatch_infra.config import (
    SAILING_IDS_EXECUTION_ROLE_NAME,
    SAILING_IDS_FUNCTION_NAME,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = SAILING_IDS_MANIFEST.parent.parent
WORKFLOWS = CRATES.parent / ".github" / "workflows"
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
FUNCTION = "itinerarywatch-sailing-ids"
ROLE = "itinerarywatch-sailing-ids-execution"
INVOKER_ROLE = "itinerarywatch-github-history"
DATA_TABLE = "itinerarywatch-data"
REHEARSAL_TABLE = "itinerarywatch-rehearsal"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
TIMEOUT_SECONDS = 900
MEMORY_MIB = 256
RETENTION_DAYS = 30
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _template(context: Mapping[str, object] | None = None) -> Template:
    # No asset is bundled, so that the tests build no Rust; `cdk synth` in CI builds it.
    app = build({"aws:cdk:bundling-stacks": [], **(context or {})})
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


def _function(template: Template) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Lambda::Function", "FunctionName", FUNCTION)


def _role(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::IAM::Role", "RoleName", name)


def _log_group(template: Template) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Logs::LogGroup", "LogGroupName", f"/aws/lambda/{FUNCTION}")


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


# The crate.


def test_the_crate_is_a_workspace_member_with_its_binary() -> None:
    """The function is built from `crates/sailing-ids-lambda`, whose binary has its name."""
    assert SAILING_IDS_MANIFEST.is_file()
    workspace = tomllib.loads((CRATES / "Cargo.toml").read_text(encoding="utf-8"))
    assert SAILING_IDS_BINARY in workspace["workspace"]["members"]
    package = tomllib.loads(SAILING_IDS_MANIFEST.read_text(encoding="utf-8"))
    assert package["package"]["name"] == SAILING_IDS_BINARY == "sailing-ids-lambda"
    assert package["lints"] == {"workspace": True}
    assert (SAILING_IDS_MANIFEST.parent / "src" / "main.rs").is_file()


def test_the_names_are_the_configs() -> None:
    """The function's and the role's names, each with the project's prefix."""
    assert SAILING_IDS_FUNCTION_NAME == FUNCTION
    assert SAILING_IDS_EXECUTION_ROLE_NAME == ROLE


def test_the_role_holds_every_call_the_backfill_makes_and_no_other() -> None:
    """The Scan, and a sailing's id's calls: its id item read, its puts and a lost lookup's delete.

    The calls are read from the store's source, so that a call added there without the role's
    action is caught: the client's own calls, and the store's helpers, each of which makes the
    client's call of its name. The patterns are proved able to find a call first.
    """
    source = (CRATES / "store" / "src" / "sailing_ids.rs").read_text(encoding="utf-8")
    calls = set(re.findall(r"\.client\s*\.\s*([a-z_]+)\(\)", source))
    assert "scan" in calls, "The pattern finds the backfill's Scan"
    helpers = set(re.findall(r"self\.(get_item|put_item|delete_item)\(", source))
    assert "get_item" in helpers, "The pattern finds the id item's read"
    lib = (CRATES / "store" / "src" / "lib.rs").read_text(encoding="utf-8")
    for helper in helpers:
        assert re.search(rf"fn {helper}\(&self[^{{]*\{{[^}}]*?\.client\s*\.\s*{helper}\(\)", lib), (
            helper
        )
    actions = {
        "dynamodb:" + "".join(part.title() for part in call.split("_")) for call in calls | helpers
    }
    assert actions == set(SAILING_IDS_TABLE_ACTIONS)
    assert sorted(SAILING_IDS_TABLE_ACTIONS) == [
        "dynamodb:DeleteItem",
        "dynamodb:GetItem",
        "dynamodb:PutItem",
        "dynamodb:Scan",
    ]


def test_the_backfill_scans_by_the_first_version_with_pk_alone() -> None:
    """D143's filter, `begins_with(pk, :sailing) AND sk = :first`, through attribute names."""
    source = (CRATES / "store" / "src" / "sailing_ids.rs").read_text(encoding="utf-8")
    assert '.filter_expression("begins_with(#pk, :sailing) AND #sk = :first")' in source
    assert '.projection_expression("#pk")' in source
    assert '.expression_attribute_names("#pk", "pk")' in source
    assert '.expression_attribute_names("#sk", "sk")' in source


# The function.


def test_the_function_is_a_rust_function_on_arm64() -> None:
    """It runs on `provided.al2023` on arm64, by its fixed name, with its sized timeout."""
    _, function = _function(_template())
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert PROJECT_TAG in function["Tags"]


def test_its_timeout_is_lambdas_longest_and_holds_calls_at_their_worst() -> None:
    """900 s, Lambda's longest: 58 calls at their full 15 s, inside the deploy's read timeout."""
    assert SAILING_IDS_TIMEOUT_SECONDS == LAMBDA_MAX_TIMEOUT_SECONDS == TIMEOUT_SECONDS
    assert SAILING_IDS_TIMEOUT_SECONDS // DYNAMODB_CALL_TIMEOUT_SECONDS - 2 == 58  # noqa: PLR2004
    deploy = (WORKFLOWS / "deploy.yml").read_text(encoding="utf-8")
    reads = [int(seconds) for seconds in re.findall(r"--cli-read-timeout (\d+)", deploy)]
    assert reads == [930]
    assert reads[0] > SAILING_IDS_TIMEOUT_SECONDS


def test_one_run_at_a_time_never_retried_asynchronously() -> None:
    """Reserved concurrency 1, and Lambda's own retries off, so a run is made once a call."""
    template = _template()
    function_id, function = _function(template)
    assert function["ReservedConcurrentExecutions"] == 1
    configs = [
        config["Properties"]
        for config in template.find_resources("AWS::Lambda::EventInvokeConfig").values()
        if config["Properties"]["FunctionName"] == {"Ref": function_id}
    ]
    assert configs == [
        {"FunctionName": {"Ref": function_id}, "MaximumRetryAttempts": 0, "Qualifier": "$LATEST"},
    ]


def test_it_is_told_the_data_table_alone() -> None:
    """The data table, in the checker's variable, and nothing else."""
    _, function = _function(_template())
    assert function["Environment"]["Variables"] == {"ITINERARYWATCH_TABLE": DATA_TABLE}


def test_it_runs_as_its_own_role_and_logs_to_its_own_group() -> None:
    """Its role is its own execution role, and its log group the one made beside it."""
    template = _template()
    _, function = _function(template)
    role_id, _ = _role(template, ROLE)
    log_group_id, log_group = _log_group(template)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert PROJECT_TAG in log_group["Tags"]


# The role.


def test_the_role_may_only_use_the_data_table_and_write_its_own_logs() -> None:
    """Four calls on the data table, the rehearsal's table never, and its own log group."""
    template = _template()
    _, role = _role(template, ROLE)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
    assert sorted(policies) == ["BackfillSailingIds", "WriteOwnLogs"]
    assert policies["BackfillSailingIds"]["Statement"] == [
        {
            "Action": [
                "dynamodb:DeleteItem",
                "dynamodb:GetItem",
                "dynamodb:PutItem",
                "dynamodb:Scan",
            ],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [_table_id(template, DATA_TABLE), "Arn"]},
        },
    ]
    log_group_id, _ = _log_group(template)
    assert policies["WriteOwnLogs"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]
    assert _table_id(template, REHEARSAL_TABLE) not in json.dumps(policies)
    template.resource_count_is("AWS::IAM::Policy", 0)


def test_the_role_carries_the_boundary_and_the_tag() -> None:
    """It carries `itinerarywatch-boundary` (D47) and the project's tag (D46)."""
    _, role = _role(_template(), ROLE)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


def test_the_history_role_may_invoke_the_backfill() -> None:
    """`itinerarywatch-github-history` MAY invoke it, for `deploy.yml`'s `sailing-ids` job."""
    template = _template()
    function_id, _ = _function(template)
    _, role = _role(template, INVOKER_ROLE)
    resources = role["Policies"][0]["PolicyDocument"]["Statement"][0]["Resource"]
    assert {"Fn::GetAtt": [function_id, "Arn"]} in resources
    assert "deploy.yml's sailing-ids job" in role["Description"]
