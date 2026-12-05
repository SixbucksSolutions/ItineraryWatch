"""Tests of the day's checks: the checks queue, the checker, the dispatcher and its schedule.

E0.4-T03-S01, E0.5-T03-S01 and E0.7-T04-S01.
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
    CELEBRITY_MAX_REQUESTS,
    CELEBRITY_READ_SECONDS,
    CHECKER_HAND_INVOCATIONS,
    CHECKER_HEADROOM_SECONDS,
    CHECKER_LINES,
    CHECKER_MANIFEST,
    CHECKER_QUEUE_ACTIONS,
    CHECKER_READ_SECONDS,
    CHECKER_RESERVED_CONCURRENCY,
    CHECKER_STORE_SECONDS_PER_SEARCH,
    CHECKER_TABLE_ACTIONS,
    CHECKER_THROTTLE_MARGIN,
    CHECKER_TIMEOUT_SECONDS,
    CHECKS_MAX_CONCURRENCY,
    CHECKS_VISIBILITY_TIMEOUT_SECONDS,
    DISPATCHER_BATCH_SIZE,
    DISPATCHER_HEADROOM_SECONDS,
    DISPATCHER_MANIFEST,
    DISPATCHER_TIMEOUT_SECONDS,
    DISPATCHER_WATCHES_CALLS,
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    HISTORY_PAGE_SIZE,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    NORWEGIAN_READ_DEADLINE_SECONDS,
    READER_REQUEST_TIMEOUT_SECONDS,
    REQUEST_WINDOWS,
)
from itinerarywatch_infra.config import (
    CHECKS_BEFORE_BACKSTOP_MINUTES,
    NOTIFIER_BACKSTOP_MINUTES,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = CHECKER_MANIFEST.parent.parent
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-checker"
EXECUTION_ROLE = "itinerarywatch-checker-execution"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
QUEUE = "itinerarywatch-checks.fifo"
DEAD_LETTER_QUEUE = "itinerarywatch-checks-dlq.fifo"
NOTIFIER = "itinerarywatch-notifier"
DISPATCHER = "itinerarywatch-dispatcher"
DISPATCHER_ROLE = "itinerarywatch-dispatcher-execution"
DISPATCHER_SCHEDULE = "itinerarywatch-dispatcher-daily"
DISPATCHER_SCHEDULE_ROLE = "itinerarywatch-dispatcher-schedule"
DISPATCHER_LOG_GROUP = f"/aws/lambda/{DISPATCHER}"
DATA_TABLE = "itinerarywatch-data"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
# The checker's timeout: Lambda's longest.
TIMEOUT_SECONDS = 900
MEMORY_MIB = 256
RETENTION_DAYS = 30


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


def _function_named(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Lambda::Function", "FunctionName", name)


def _queue(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::SQS::Queue", "QueueName", name)


def _schedule(template: Template, name: str) -> dict[str, Any]:
    return _named(template, "AWS::Scheduler::Schedule", "Name", name)[1]


def _mapping(template: Template) -> dict[str, Any]:
    mappings = template.find_resources("AWS::Lambda::EventSourceMapping")
    assert len(mappings) == 1
    properties: dict[str, Any] = next(iter(mappings.values()))["Properties"]
    return properties


def _table_id(template: Template) -> str:
    return _named(template, "AWS::DynamoDB::Table", "TableName", DATA_TABLE)[0]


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


def _crate_constant(crate_file: str, pattern: str) -> int:
    """The integer that `pattern`'s one group captures in a file of the crates."""
    match = re.search(pattern, (CRATES / crate_file).read_text(encoding="utf-8"))
    assert match is not None, f"{crate_file} no longer matches {pattern}"
    return int(match.group(1))


# The crate.


def test_the_checker_crate_is_a_workspace_member_with_its_binary() -> None:
    """The function is built from `crates/checker-lambda`, whose binary is `checker-lambda`."""
    assert CHECKER_MANIFEST.is_file()
    workspace = tomllib.loads((CRATES / "Cargo.toml").read_text(encoding="utf-8"))
    assert "checker-lambda" in workspace["workspace"]["members"]
    manifest = tomllib.loads(CHECKER_MANIFEST.read_text(encoding="utf-8"))
    assert manifest["package"]["name"] == "checker-lambda"
    assert manifest["lints"] == {"workspace": True}
    assert (CHECKER_MANIFEST.parent / "src" / "main.rs").is_file()


def test_the_crate_reads_the_variables_the_stack_sets() -> None:
    """The variables' names in the crate are the ones the stack writes."""
    source = (CRATES / "checker-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert 'pub const TABLE_VARIABLE: &str = "ITINERARYWATCH_TABLE";' in source
    queue = (CRATES / "checker-lambda" / "src" / "queue.rs").read_text(encoding="utf-8")
    assert 'pub const NOTIFIER_VARIABLE: &str = "ITINERARYWATCH_NOTIFIER";' in queue
    dispatcher = (CRATES / "dispatcher-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert 'pub const QUEUE_VARIABLE: &str = "ITINERARYWATCH_QUEUE_URL";' in dispatcher


def test_no_crate_reads_the_searches_variable_any_more() -> None:
    """`ITINERARYWATCH_SEARCHES` is gone from every crate's code (D110, E0.7-T04-S01)."""
    for path in CRATES.glob("*/src/**/*.rs"):
        text = path.read_text(encoding="utf-8")
        code = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("//"))
        if path.name != "tests.rs":
            assert "ITINERARYWATCH_SEARCHES" not in code, path
    assert any(
        "ITINERARYWATCH_TABLE" in path.read_text(encoding="utf-8")
        for path in CRATES.glob("*/src/**/*.rs")
    ), "The scan reads the crates"


# The timeout.


def test_the_crates_limits_are_the_ones_the_timeout_is_sized_from() -> None:
    """The timeout's arithmetic holds the crates' own limits: a change to one fails here."""
    transport = r"const TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("celebrity/src/transport.rs", transport) == (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    assert _crate_constant("norwegian/src/transport.rs", transport) == (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    max_pages = _crate_constant("celebrity/src/lib.rs", r"pub const MAX_PAGES: u32 = (\d+);")
    assert max_pages == CELEBRITY_MAX_REQUESTS
    call = r"pub const DYNAMODB_CALL_TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("checker-lambda/src/lib.rs", call) == DYNAMODB_CALL_TIMEOUT_SECONDS


def test_norwegians_deadline_is_780_seconds_and_leaves_a_requests_two_windows() -> None:
    """`norwegian::DEADLINE` is 13 minutes, 780 s (D89), and a request needs two 15 s windows."""
    minutes = r"pub const DEADLINE: Duration = Duration::from_mins\((\d+)\);"
    assert _crate_constant("norwegian/src/adapter.rs", minutes) * 60 == (
        NORWEGIAN_READ_DEADLINE_SECONDS
    )
    assert NORWEGIAN_READ_DEADLINE_SECONDS == 780  # noqa: PLR2004 - D89's deadline.
    allowance = r"pub const REQUEST_ALLOWANCE: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("norwegian/src/adapter.rs", allowance) == (
        REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS
    )


def test_the_timeout_holds_the_slower_reads_the_stores_calls_and_headroom() -> None:
    """Celebrity 150 s, Norwegian 780 s; the slower, 60 s for the store and 30 s fit in 900 s."""
    assert CELEBRITY_READ_SECONDS == (
        CELEBRITY_MAX_REQUESTS * REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS
    )
    assert CELEBRITY_READ_SECONDS == 150  # noqa: PLR2004 - 5 x 2 x 15 s.
    assert CHECKER_READ_SECONDS == NORWEGIAN_READ_DEADLINE_SECONDS
    # The store's budget holds four of its calls at their full timeout, retries included.
    assert CHECKER_STORE_SECONDS_PER_SEARCH >= 4 * DYNAMODB_CALL_TIMEOUT_SECONDS
    assert CHECKER_HEADROOM_SECONDS >= 2 * READER_REQUEST_TIMEOUT_SECONDS
    needed = CHECKER_READ_SECONDS + CHECKER_STORE_SECONDS_PER_SEARCH + CHECKER_HEADROOM_SECONDS
    assert needed == 870  # noqa: PLR2004 - 780 s, 60 s and 30 s.
    assert needed <= CHECKER_TIMEOUT_SECONDS
    assert CHECKER_TIMEOUT_SECONDS == LAMBDA_MAX_TIMEOUT_SECONDS == TIMEOUT_SECONDS


# The function.


def test_the_function_is_a_rust_function_on_arm64_held_to_its_reserved_concurrency() -> None:
    """The checker runs on `provided.al2023` on arm64, by its fixed name, three at most."""
    _, function = _function(_template())
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert function["ReservedConcurrentExecutions"] == CHECKER_RESERVED_CONCURRENCY == 5  # noqa: PLR2004
    assert PROJECT_TAG in function["Tags"]


def test_the_function_is_told_the_table_the_notifiers_name_and_the_queue_and_nothing_else() -> None:
    """The data table's name, the notifier's function name, not ARN, and the checks queue's URL."""
    template = _template()
    _, function = _function(template)
    queue_id, _ = _queue(template, QUEUE)
    assert function["Environment"]["Variables"] == {
        "ITINERARYWATCH_TABLE": DATA_TABLE,
        "ITINERARYWATCH_NOTIFIER": NOTIFIER,
        "ITINERARYWATCH_QUEUE_URL": {"Ref": queue_id},
    }


def test_a_failed_invocations_release_is_allowed_by_the_role_and_the_boundary() -> None:
    """`sqs:ChangeMessageVisibility` on the checks queue: the role's and the boundary's (D117).

    The checker sets a failed invocation's message's visibility to 0, so no policy is widened.
    """
    assert "sqs:ChangeMessageVisibility" in CHECKER_QUEUE_ACTIONS
    boundary = json.loads(
        (CRATES.parent / "infra" / "policies" / "itinerarywatch-boundary.json").read_text(
            encoding="utf-8"
        )
    )
    (statement,) = [s for s in boundary["Statement"] if s["Sid"] == "QueueMessages"]
    assert "sqs:ChangeMessageVisibility" in statement["Action"]
    assert statement["Resource"] == "arn:aws:sqs:us-east-2:*:itinerarywatch-*"
    source = (CRATES / "checker-lambda" / "src" / "release.rs").read_text(encoding="utf-8")
    assert ".change_message_visibility()" in source
    assert ".visibility_timeout(0)" in source
    assert 'pub const QUEUE_URL_VARIABLE: &str = "ITINERARYWATCH_QUEUE_URL";' in source


def test_an_asynchronous_invocation_is_never_retried() -> None:
    """Nothing invokes it asynchronously; were anything to, Lambda's retries are off (D57)."""
    template = _template()
    function_id, _ = _function(template)
    configs = template.find_resources("AWS::Lambda::EventInvokeConfig")
    assert [
        config["Properties"]
        for config in configs.values()
        if config["Properties"]["FunctionName"] == {"Ref": function_id}
    ] == [
        {"FunctionName": {"Ref": function_id}, "MaximumRetryAttempts": 0, "Qualifier": "$LATEST"},
    ]


def test_the_function_runs_as_its_own_role_and_logs_to_its_own_group() -> None:
    """Its role is the checker's execution role, and its log group the one made beside it."""
    template = _template()
    _, function = _function(template)
    role_id, _ = _role(template, EXECUTION_ROLE)
    log_group_id, log_group = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert PROJECT_TAG in log_group["Tags"]


def test_the_store_calls_only_the_actions_the_role_allows() -> None:
    """The role's DynamoDB actions are the calls `store::DynamoStore` makes, but its one Scan.

    The Scan is `delete_every_item`'s, which only the rehearsal calls (E0.4-T03-S02): the checker's
    crate never calls it, so its role holds no Scan.
    """
    source = (CRATES / "store" / "src" / "lib.rs").read_text(encoding="utf-8")
    # `self.client` then `.get_item()`, on one line or the next; tests build no client this way.
    calls = set(re.findall(r"\.client\s*\.\s*([a-z_]+)\(\)", source))
    assert "get_item" in calls, "The pattern finds a call the store is known to make"
    actions = {"dynamodb:" + "".join(part.title() for part in call.split("_")) for call in calls}
    assert actions == {*CHECKER_TABLE_ACTIONS, "dynamodb:Scan"}
    assert len(re.findall(r"\.client\s*\.\s*scan\(\)", source)) == 1
    for path in (CRATES / "checker-lambda" / "src").glob("*.rs"):
        assert "delete_every_item" not in path.read_text(encoding="utf-8"), path


def test_the_execution_role_holds_the_table_the_queue_the_notifier_and_its_logs() -> None:
    """Lambda's role, with four inline policies and nothing wider, and no separate policy."""
    template = _template()
    _, role = _role(template, EXECUTION_ROLE)
    log_group_id, _ = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    queue_id, _ = _queue(template, QUEUE)
    notifier_id, _ = _function_named(template, NOTIFIER)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
    assert sorted(policies) == [
        "InvokeNotifier",
        "ReadWriteHistory",
        "ReceiveChecks",
        "WriteOwnLogs",
    ]
    assert policies["ReadWriteHistory"]["Statement"] == [
        {
            "Action": [
                "dynamodb:DeleteItem",
                "dynamodb:GetItem",
                "dynamodb:PutItem",
                "dynamodb:Query",
            ],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [_table_id(template), "Arn"]},
        },
    ]
    assert policies["ReceiveChecks"]["Statement"] == [
        {
            "Action": [
                "sqs:ChangeMessageVisibility",
                "sqs:DeleteMessage",
                "sqs:GetQueueAttributes",
                "sqs:ReceiveMessage",
            ],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [queue_id, "Arn"]},
        },
    ]
    assert list(CHECKER_QUEUE_ACTIONS) == policies["ReceiveChecks"]["Statement"][0]["Action"]
    # The notifier alone, by its ARN: not the dead-letter queue, not any other function (D112).
    assert policies["InvokeNotifier"]["Statement"] == [
        {
            "Action": "lambda:InvokeFunction",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [notifier_id, "Arn"]},
        },
    ]
    assert policies["WriteOwnLogs"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]
    template.resource_count_is("AWS::IAM::Policy", 0)


@pytest.mark.parametrize(
    "name",
    [EXECUTION_ROLE, DISPATCHER_ROLE, DISPATCHER_SCHEDULE_ROLE],
)
def test_each_role_carries_the_boundary_and_the_tag(name: str) -> None:
    """Each role of the day's checks carries `itinerarywatch-boundary` (D47) and the tag (D46)."""
    _, role = _role(_template(), name)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


def test_the_checkers_schedules_and_their_role_are_gone() -> None:
    """No schedule invokes the checker, and its schedules' role is gone (E0.7-T04-S01)."""
    template = _template()
    function_id, _ = _function(template)
    for schedule in template.find_resources("AWS::Scheduler::Schedule").values():
        assert schedule["Properties"]["Target"]["Arn"] != {"Fn::GetAtt": [function_id, "Arn"]}
        assert not schedule["Properties"]["Name"].startswith("itinerarywatch-checker-daily")
    names = [
        r["Properties"]["RoleName"] for r in template.find_resources("AWS::IAM::Role").values()
    ]
    assert "itinerarywatch-checker-schedule" not in names
    assert "itinerarywatch-dispatcher-schedule" in names, "The scan finds a schedule role"


# The checks queue.


def test_the_queue_is_fifo_named_tagged_and_encrypted_by_sqs() -> None:
    """`itinerarywatch-checks.fifo`: FIFO, no content deduplication, SQS's own encryption."""
    template = _template()
    _, queue = _queue(template, QUEUE)
    dead_letters_id, dead_letters = _queue(template, DEAD_LETTER_QUEUE)
    for each in (queue, dead_letters):
        assert each["FifoQueue"] is True
        assert each["SqsManagedSseEnabled"] is True
        assert "KmsMasterKeyId" not in each
        assert PROJECT_TAG in each["Tags"]
    assert queue["ContentBasedDeduplication"] is False
    assert queue["RedrivePolicy"] == {
        "deadLetterTargetArn": {"Fn::GetAtt": [dead_letters_id, "Arn"]},
        "maxReceiveCount": 1,
    }
    assert "RedrivePolicy" not in dead_letters
    template.resource_count_is("AWS::SQS::Queue", 2)
    template.resource_count_is("AWS::SQS::QueuePolicy", 0)


def test_the_visibility_timeout_is_six_times_the_checkers_and_retention_a_day() -> None:
    """5,400 s, as Lambda's SQS trigger asks; a day's retention; the dead letters for 14 days."""
    template = _template()
    _, queue = _queue(template, QUEUE)
    _, dead_letters = _queue(template, DEAD_LETTER_QUEUE)
    assert CHECKS_VISIBILITY_TIMEOUT_SECONDS == 6 * CHECKER_TIMEOUT_SECONDS == 5400  # noqa: PLR2004
    assert queue["VisibilityTimeout"] == CHECKS_VISIBILITY_TIMEOUT_SECONDS
    assert queue["MessageRetentionPeriod"] == 86_400  # noqa: PLR2004 - One day.
    assert dead_letters["MessageRetentionPeriod"] == 14 * 86_400


def test_the_stack_exposes_the_queue_for_the_api() -> None:
    """E0.7-T04-S02 grants the API's role a send on `checks_queue`."""
    app = build({"aws:cdk:bundling-stacks": []})
    stack = app.node.find_child(APP)
    assert stack.checks_queue.node.id == "ChecksQueue"  # type: ignore[attr-defined]


# The queue's trigger, and the concurrency that never throttles it.


def test_the_queue_triggers_the_checker_one_message_at_a_time() -> None:
    """One mapping, batch size 1, from the checks queue to the checker, tagged, enabled."""
    template = _template()
    function_id, _ = _function(template)
    queue_id, _ = _queue(template, QUEUE)
    mapping = _mapping(template)
    assert mapping == {
        "BatchSize": 1,
        "Enabled": True,
        "EventSourceArn": {"Fn::GetAtt": [queue_id, "Arn"]},
        "FunctionName": {"Ref": function_id},
        "ScalingConfig": {"MaximumConcurrency": CHECKS_MAX_CONCURRENCY},
        "Tags": [PROJECT_TAG],
    }


def test_the_lines_are_the_cruise_line_enums_variants() -> None:
    """`CHECKER_LINES` is the number of `report::CruiseLine`'s variants: a new line fails here."""
    source = (CRATES / "report" / "src" / "lib.rs").read_text(encoding="utf-8")
    match = re.search(r"pub enum CruiseLine \{(.*?)\n\}", source, re.DOTALL)
    assert match is not None, "The pattern finds the enum"
    variants = re.findall(r"^    ([A-Z][A-Za-z]+),$", match.group(1), re.MULTILINE)
    assert variants == ["Celebrity", "Norwegian"]
    assert len(variants) == CHECKER_LINES


def test_no_invocation_the_mapping_makes_is_ever_throttled() -> None:
    """The reserved concurrency is the mapping's maximum, one run by hand and a margin of 2 (D117).

    A throttled invocation is retried until its message's visibility timeout runs out, and with
    `maxReceiveCount` 1 the message then goes to the dead-letter queue unchecked. The mapping makes
    at most its maximum at once, one a line (each line is one message group), `check-run.yml` one
    more, and 2 more are kept as AWS recommends where concurrency is reserved.
    """
    assert max(2, CHECKER_LINES) <= CHECKS_MAX_CONCURRENCY, "One a line, and Lambda's least is 2"
    assert CHECKS_MAX_CONCURRENCY == 2  # noqa: PLR2004 - The trigger's maximum stays 2.
    assert CHECKER_HAND_INVOCATIONS == 1
    assert CHECKER_THROTTLE_MARGIN == 2  # noqa: PLR2004
    assert CHECKER_RESERVED_CONCURRENCY == (
        CHECKS_MAX_CONCURRENCY + CHECKER_HAND_INVOCATIONS + CHECKER_THROTTLE_MARGIN
    )
    template = _template()
    _, function = _function(template)
    assert (
        _mapping(template)["ScalingConfig"]["MaximumConcurrency"]
        < function["ReservedConcurrentExecutions"]
    )


# The dispatcher.


def test_the_dispatcher_crate_is_a_workspace_member_with_its_binary() -> None:
    """The dispatcher is built from `crates/dispatcher-lambda`, whose binary is its name."""
    workspace = tomllib.loads((CRATES / "Cargo.toml").read_text(encoding="utf-8"))
    assert "dispatcher-lambda" in workspace["workspace"]["members"]
    manifest = tomllib.loads(DISPATCHER_MANIFEST.read_text(encoding="utf-8"))
    assert manifest["package"]["name"] == "dispatcher-lambda"
    assert (DISPATCHER_MANIFEST.parent / "src" / "main.rs").is_file()


def test_the_dispatchers_timeout_holds_terrys_calls_and_its_batch_is_sqss_most() -> None:
    """900 s, Lambda's longest; Terry's two calls at 15 s each and 30 s fit many times over."""
    batch = r"pub const BATCH_SIZE: usize = (\d+);"
    assert _crate_constant("dispatcher-lambda/src/lib.rs", batch) == DISPATCHER_BATCH_SIZE == 10  # noqa: PLR2004
    terrys = (DISPATCHER_WATCHES_CALLS + 1) * DYNAMODB_CALL_TIMEOUT_SECONDS
    assert terrys + DISPATCHER_HEADROOM_SECONDS == 60  # noqa: PLR2004
    assert DISPATCHER_TIMEOUT_SECONDS == LAMBDA_MAX_TIMEOUT_SECONDS
    calls = (
        DISPATCHER_TIMEOUT_SECONDS - DISPATCHER_HEADROOM_SECONDS
    ) // DYNAMODB_CALL_TIMEOUT_SECONDS
    assert calls == 58  # noqa: PLR2004 - One page of watches and 57 batches.
    assert (calls - DISPATCHER_WATCHES_CALLS) * DISPATCHER_BATCH_SIZE == 570  # noqa: PLR2004


def test_the_dispatcher_is_a_rust_function_run_once_at_a_time_never_retried() -> None:
    """`provided.al2023` on arm64, one at a time, no asynchronous retry, its own role and logs."""
    template = _template()
    function_id, function = _function_named(template, DISPATCHER)
    role_id, _ = _role(template, DISPATCHER_ROLE)
    log_group_id, log_group = _named(
        template, "AWS::Logs::LogGroup", "LogGroupName", DISPATCHER_LOG_GROUP
    )
    queue_id, _ = _queue(template, QUEUE)
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Timeout"] == DISPATCHER_TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert function["ReservedConcurrentExecutions"] == 1
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert function["Environment"]["Variables"] == {
        "ITINERARYWATCH_TABLE": DATA_TABLE,
        "ITINERARYWATCH_QUEUE_URL": {"Ref": queue_id},
    }
    assert PROJECT_TAG in function["Tags"]
    configs = [
        config["Properties"]
        for config in template.find_resources("AWS::Lambda::EventInvokeConfig").values()
        if config["Properties"]["FunctionName"] == {"Ref": function_id}
    ]
    assert configs == [
        {"FunctionName": {"Ref": function_id}, "MaximumRetryAttempts": 0, "Qualifier": "$LATEST"},
    ]


def test_the_dispatchers_role_queries_the_table_sends_to_the_queue_and_logs() -> None:
    """Its role: one Query on the data table, a send to the checks queue alone, and its logs."""
    template = _template()
    _, role = _role(template, DISPATCHER_ROLE)
    log_group_id, _ = _named(template, "AWS::Logs::LogGroup", "LogGroupName", DISPATCHER_LOG_GROUP)
    queue_id, _ = _queue(template, QUEUE)
    assert "ManagedPolicyArns" not in role
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
    assert policies == {
        "ReadWatches": {
            "Statement": [
                {
                    "Action": "dynamodb:Query",
                    "Effect": "Allow",
                    "Resource": {"Fn::GetAtt": [_table_id(template), "Arn"]},
                },
            ],
            "Version": "2012-10-17",
        },
        "SendChecks": {
            "Statement": [
                {
                    "Action": "sqs:SendMessage",
                    "Effect": "Allow",
                    "Resource": {"Fn::GetAtt": [queue_id, "Arn"]},
                },
            ],
            "Version": "2012-10-17",
        },
        "WriteOwnLogs": {
            "Statement": [
                {
                    "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
                    "Effect": "Allow",
                    "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
                },
            ],
            "Version": "2012-10-17",
        },
    }


def test_the_dispatchers_schedule_runs_at_the_configured_time_with_no_retry() -> None:
    """10:00 UTC by default, `{}`, no flexible window, no retry, its own role."""
    template = _template()
    function_id, _ = _function_named(template, DISPATCHER)
    role_id, role = _role(template, DISPATCHER_SCHEDULE_ROLE)
    schedule = _schedule(template, DISPATCHER_SCHEDULE)
    assert schedule["ScheduleExpression"] == "cron(0 10 * * ? *)"
    assert schedule["ScheduleExpressionTimezone"] == "UTC"
    assert schedule["FlexibleTimeWindow"] == {"Mode": "OFF"}
    assert schedule["State"] == "ENABLED"
    assert schedule["Target"] == {
        "Arn": {"Fn::GetAtt": [function_id, "Arn"]},
        "RoleArn": {"Fn::GetAtt": [role_id, "Arn"]},
        "Input": "{}",
        "RetryPolicy": {"MaximumRetryAttempts": 0},
    }
    assert "GroupName" not in schedule
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Condition": {"StringEquals": {"aws:SourceAccount": ACCOUNT}},
            "Effect": "Allow",
            "Principal": {"Service": "scheduler.amazonaws.com"},
        },
    ]
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeDispatcher"]
    assert role["Policies"][0]["PolicyDocument"]["Statement"] == [
        {
            "Action": "lambda:InvokeFunction",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [function_id, "Arn"]},
        },
    ]


def test_without_an_account_the_trust_names_cloudformations_account(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """CI synthesizes with no account; the schedule role's condition then uses the pseudo one."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    _, role = _role(_template(), DISPATCHER_SCHEDULE_ROLE)
    condition = role["AssumeRolePolicyDocument"]["Statement"][0]["Condition"]
    assert condition == {"StringEquals": {"aws:SourceAccount": {"Ref": "AWS::AccountId"}}}


def test_every_name_the_days_checks_set_has_the_project_prefix() -> None:
    """The functions, log groups, queues, schedule and roles start with `itinerarywatch-`."""
    names = [
        FUNCTION,
        LOG_GROUP.removeprefix("/aws/lambda/"),
        QUEUE,
        DEAD_LETTER_QUEUE,
        DISPATCHER,
        DISPATCHER_LOG_GROUP.removeprefix("/aws/lambda/"),
        DISPATCHER_SCHEDULE,
        EXECUTION_ROLE,
        DISPATCHER_ROLE,
        DISPATCHER_SCHEDULE_ROLE,
    ]
    template = _template()
    _queue(template, QUEUE)
    _queue(template, DEAD_LETTER_QUEUE)
    _schedule(template, DISPATCHER_SCHEDULE)
    assert all(name.startswith("itinerarywatch-") for name in names)


def test_the_crates_history_page_is_the_one_the_history_timeout_is_sized_from() -> None:
    """`history-lambda`'s page of 10 searches is the figure the stack sizes its timeout from."""
    page = r"pub const PAGE_SIZE: usize = (\d+);"
    assert _crate_constant("history-lambda/src/lib.rs", page) == HISTORY_PAGE_SIZE


# The context.


@pytest.mark.parametrize(
    ("time", "expression"),
    [
        ("06:30", "cron(30 6 * * ? *)"),
        ("00:00", "cron(0 0 * * ? *)"),
        ("11:45", "cron(45 11 * * ? *)"),
    ],
)
def test_the_dispatchers_time_comes_from_context(time: str, expression: str) -> None:
    """`checkerScheduleTime` sets the dispatcher's UTC time of day, as `HH:MM`."""
    schedule = _schedule(_template({"checkerScheduleTime": time}), DISPATCHER_SCHEDULE)
    assert schedule["ScheduleExpression"] == expression


def test_the_backstop_leaves_the_checks_one_checkers_timeout() -> None:
    """12:00 UTC, and the latest dispatch is 11:45: a check's 900 s before the backstop."""
    assert NOTIFIER_BACKSTOP_MINUTES == 12 * 60
    assert CHECKS_BEFORE_BACKSTOP_MINUTES * 60 == CHECKER_TIMEOUT_SECONDS


@pytest.mark.parametrize("time", ["11:46", "12:00", "23:59", "13:00"])
def test_synthesis_refuses_a_time_too_close_to_or_after_the_backstop(time: str) -> None:
    """Every check and the notifier's run MUST fall in one UTC day, checks first (D101, D104)."""
    with pytest.raises(
        ValueError, match=r"checkerScheduleTime is not valid: .* MUST be 11:45 or earlier"
    ):
        build({"aws:cdk:bundling-stacks": [], "checkerScheduleTime": time})


@pytest.mark.parametrize(
    ("context", "words"),
    [
        ({"checkerScheduleTime": "10"}, "is not HH:MM"),
        ({"checkerScheduleTime": "24:00"}, "is not HH:MM"),
        ({"checkerScheduleTime": "9:00"}, "is not HH:MM"),
        ({"checkerScheduleTime": 1000}, "MUST be a string"),
    ],
)
def test_synthesis_refuses_a_bad_checker_context(context: dict[str, object], words: str) -> None:
    """A malformed time stops synthesis, naming what is wrong."""
    with pytest.raises((ValueError, TypeError), match=words):
        build({"aws:cdk:bundling-stacks": [], **context})


def test_a_checker_searches_context_is_ignored() -> None:
    """`checkerSearches` is no setting any more: the searches are the watches' (D104)."""
    template = _template({"checkerSearches": ["not a URL"]})
    _, function = _function(template)
    assert "ITINERARYWATCH_SEARCHES" not in function["Environment"]["Variables"]
