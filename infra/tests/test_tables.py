"""Tests of the two tables in the application stack (E0.4-T01-S03, D37, D66), over its template."""

from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk import aws_dynamodb as dynamodb
from aws_cdk.assertions import Template

from app import build
from itinerarywatch_infra.app_stack import AppStack

if TYPE_CHECKING:
    from collections.abc import Mapping

ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
DATA = "itinerarywatch-data"
REHEARSAL = "itinerarywatch-rehearsal"
# The data table's logical id, from its construct id `DataTable`. Renaming the construct changes
# it, and CloudFormation would then try to create a new table under the fixed name, fail the deploy,
# and leave the old table, with the history, outside the stack.
DATA_LOGICAL_ID = "DataTable447BC44E"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
# Both tables are keyed by two strings, `pk` and `sk`, and nothing else (D66).
KEY_SCHEMA = [
    {"AttributeName": "pk", "KeyType": "HASH"},
    {"AttributeName": "sk", "KeyType": "RANGE"},
]
ATTRIBUTES = [
    {"AttributeName": "pk", "AttributeType": "S"},
    {"AttributeName": "sk", "AttributeType": "S"},
]
# What a table resource MAY set. A property outside it, such as an index, a stream, a time to live,
# a customer-managed key or provisioned throughput, is a change the tests MUST be told about.
ALLOWED_PROPERTIES = {
    "AttributeDefinitions",
    "BillingMode",
    "DeletionProtectionEnabled",
    "KeySchema",
    "PointInTimeRecoverySpecification",
    "TableName",
    "Tags",
}


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _app_stack(context: Mapping[str, object] | None = None) -> AppStack:
    # No asset is bundled, so that the tests build no Rust.
    app = build({"aws:cdk:bundling-stacks": [], **(context or {})})
    stack = app.node.find_child(APP)
    assert isinstance(stack, AppStack)
    return stack


def _template() -> Template:
    return Template.from_stack(_app_stack())


def _logical_id(template: Template, name: str) -> str:
    ids = [
        logical_id
        for logical_id, resource in template.find_resources("AWS::DynamoDB::Table").items()
        if resource["Properties"]["TableName"] == name
    ]
    assert len(ids) == 1, name
    return ids[0]


def _table(template: Template, name: str) -> dict[str, Any]:
    resources = template.find_resources("AWS::DynamoDB::Table")
    return dict(resources[_logical_id(template, name)])


def test_the_stack_holds_exactly_the_two_tables() -> None:
    """Two plain tables, by their names, and no global table (D37, D66)."""
    template = _template()
    tables = template.find_resources("AWS::DynamoDB::Table").values()
    assert sorted(table["Properties"]["TableName"] for table in tables) == [DATA, REHEARSAL]
    assert template.find_resources("AWS::DynamoDB::GlobalTable") == {}


@pytest.mark.parametrize("name", [DATA, REHEARSAL])
def test_each_table_is_keyed_by_pk_and_sk_strings(name: str) -> None:
    """The partition key is `pk` and the sort key `sk`, both strings, and no other attribute."""
    properties = _table(_template(), name)["Properties"]
    assert properties["KeySchema"] == KEY_SCHEMA
    assert properties["AttributeDefinitions"] == ATTRIBUTES


@pytest.mark.parametrize("name", [DATA, REHEARSAL])
def test_each_table_is_on_demand(name: str) -> None:
    """Pay per request, with no provisioned throughput (D37)."""
    properties = _table(_template(), name)["Properties"]
    assert properties["BillingMode"] == "PAY_PER_REQUEST"
    assert "ProvisionedThroughput" not in properties


def _sets_only_allowed_properties(properties: Mapping[str, object]) -> bool:
    return set(properties) <= ALLOWED_PROPERTIES


@pytest.mark.parametrize("name", [DATA, REHEARSAL])
def test_each_table_has_no_index_and_nothing_else_set(name: str) -> None:
    """No index, stream, time to live or key of its own: only the properties the story sets."""
    properties = _table(_template(), name)["Properties"]
    assert _sets_only_allowed_properties(properties)
    for index in ("GlobalSecondaryIndexes", "LocalSecondaryIndexes"):
        assert index not in properties


def test_the_property_check_refuses_a_table_with_an_index() -> None:
    """The check above refuses a synthesized table with an index, so its silence means something."""
    stack = Stack(build({"aws:cdk:bundling-stacks": []}), "itinerarywatch-index-probe")
    table = dynamodb.Table(
        stack,
        "Indexed",
        partition_key=dynamodb.Attribute(name="pk", type=dynamodb.AttributeType.STRING),
        billing_mode=dynamodb.BillingMode.PAY_PER_REQUEST,
    )
    table.add_global_secondary_index(
        index_name="byOther",
        partition_key=dynamodb.Attribute(name="other", type=dynamodb.AttributeType.STRING),
    )
    resources = Template.from_stack(stack).find_resources("AWS::DynamoDB::Table").values()
    properties = [resource["Properties"] for resource in resources]
    assert len(properties) == 1
    assert "GlobalSecondaryIndexes" in properties[0]
    assert not _sets_only_allowed_properties(properties[0])


@pytest.mark.parametrize("name", [DATA, REHEARSAL])
def test_each_table_carries_the_project_tag(name: str) -> None:
    """The tag every resource carries (D46), which the execution policy's names stand beside."""
    assert _table(_template(), name)["Properties"]["Tags"] == [PROJECT_TAG]


def test_the_data_tables_logical_id_is_pinned() -> None:
    """Its logical id MUST NOT change, or a deploy fails and the history leaves the stack."""
    assert _logical_id(_template(), DATA) == DATA_LOGICAL_ID


def test_the_history_is_retained_when_the_stack_is_deleted_or_the_table_replaced() -> None:
    """History MUST NOT be discarded (D10): CloudFormation keeps the table in both cases."""
    table = _table(_template(), DATA)
    assert table["DeletionPolicy"] == "Retain"
    assert table["UpdateReplacePolicy"] == "Retain"


def test_the_history_has_deletion_protection_and_point_in_time_recovery() -> None:
    """DynamoDB refuses to delete it, and it can be restored to any second of the last 35 days."""
    properties = _table(_template(), DATA)["Properties"]
    assert properties["DeletionProtectionEnabled"] is True
    assert properties["PointInTimeRecoverySpecification"] == {"PointInTimeRecoveryEnabled": True}


def test_the_rehearsal_table_goes_with_the_stack() -> None:
    """It holds nothing worth keeping (D66), so it is deleted, with no protection to stop it."""
    table = _table(_template(), REHEARSAL)
    assert table["DeletionPolicy"] == "Delete"
    assert table["UpdateReplacePolicy"] == "Delete"
    assert table["Properties"]["DeletionProtectionEnabled"] is False
    assert "PointInTimeRecoverySpecification" not in table["Properties"]


def test_the_stack_exposes_both_tables_for_later_grants() -> None:
    """Later stories grant their functions access through `data_table` and `rehearsal_table`."""
    stack = _app_stack()
    template = Template.from_stack(stack)
    assert isinstance(stack.data_table, dynamodb.Table)
    assert isinstance(stack.rehearsal_table, dynamodb.Table)
    # Each attribute's name resolves to a reference to the resource with that table's name.
    assert stack.resolve(stack.data_table.table_name) == {"Ref": _logical_id(template, DATA)}
    assert stack.resolve(stack.rehearsal_table.table_name) == {
        "Ref": _logical_id(template, REHEARSAL),
    }


def test_without_an_account_the_tables_are_the_same(monkeypatch: pytest.MonkeyPatch) -> None:
    """CI synthesizes with no account; the tables' names and settings do not depend on one."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    template = _template()
    assert _table(template, DATA)["Properties"]["TableName"] == DATA
    assert _table(template, REHEARSAL)["Properties"]["TableName"] == REHEARSAL


def test_the_stack_names_no_other_table() -> None:
    """Each table's name has the project prefix (D46, D47), so the execution policy covers it."""
    stack = _app_stack()
    assert isinstance(stack, Stack)
    names = [
        table["Properties"]["TableName"]
        for table in Template.from_stack(stack).find_resources("AWS::DynamoDB::Table").values()
    ]
    assert all(name.startswith("itinerarywatch-") for name in names)
