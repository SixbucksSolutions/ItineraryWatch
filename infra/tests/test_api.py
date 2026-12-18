"""Tests of the API in the application stack (E0.7-T04-S02; D104, D106, D111, D113, D114, D115)."""

import json
import re
import tomllib
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk.assertions import Template

from itinerarywatch_infra.api import (
    API_ANSWER_SECONDS,
    API_INTEGRATION_TIMEOUT_SECONDS,
    API_MANIFEST,
    API_REQUEST_DEADLINE_SECONDS,
    API_START_SECONDS,
    API_TABLE_ACTIONS,
    API_THROTTLE_BURST,
    API_THROTTLE_RATE,
    API_TIMEOUT_SECONDS,
    API_WARMING_EXPRESSION,
    API_WARMING_INPUT,
    HTTP_API_MAX_INTEGRATION_TIMEOUT_SECONDS,
    LAMBDA_ENVIRONMENT_LIMIT_BYTES,
    environment_size,
)
from itinerarywatch_infra.app_stack import (
    DYNAMODB_CALL_TIMEOUT_SECONDS,
)
from itinerarywatch_infra.config import (
    API_WARMING_SCHEDULE_NAME,
    API_WARMING_SCHEDULE_ROLE_NAME,
    KEY_API_CERTIFICATE_ID,
)
from tests.instance import (
    API_DOMAIN,
    CLERK_ISSUER,
    CLERK_PUBLIC_KEY,
    EXAMPLE_PATH,
    REGION,
    WEB_ORIGIN,
    build_with,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = API_MANIFEST.parent.parent
ROOT = CRATES.parent
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-api"
EXECUTION_ROLE = "itinerarywatch-api-execution"
WARMING_SCHEDULE = "itinerarywatch-api-warming"
WARMING_ROLE = "itinerarywatch-api-warming-schedule"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
DATA_TABLE = "itinerarywatch-data"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
PROJECT_TAG_MAP = {"project": "itinerarywatch"}
# A placeholder certificate id, never a real one, and the example's `null`, which means no domain.
CERTIFICATE_ID = "0b7c4a7e-1f2d-4c3b-9a8e-123456789abc"
WITH_DOMAIN = {KEY_API_CERTIFICATE_ID: CERTIFICATE_ID}
NO_DOMAIN = {KEY_API_CERTIFICATE_ID: None}
QUEUE_NAME = "itinerarywatch-checks.fifo"
CDK_JSON = Path(__file__).resolve().parents[1] / "cdk.json"
# Another instance's web app and API, for the tests that show a value is followed.
OTHER_DOMAIN = "watch.example.org"
OTHER_WEB = {"domain": OTHER_DOMAIN, "webOrigin": f"https://{OTHER_DOMAIN}"}


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _template(settings: Mapping[str, object] | None = None) -> Template:
    # No asset is bundled, so that the tests build no Rust; `cdk synth` in CI builds it. The
    # instance is `instance.example.json`, with the instance's values `settings` changes.
    app = build_with(settings)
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


def _only(template: Template, kind: str) -> tuple[str, dict[str, Any]]:
    found = template.find_resources(kind)
    assert len(found) == 1, kind
    ((logical_id, resource),) = found.items()
    return logical_id, resource["Properties"]


def _checks_queue(template: Template) -> str:
    # The logical id of the checks queue E0.7-T04-S01 makes, which the API sends to.
    (logical_id,) = template.find_resources(
        "AWS::SQS::Queue", {"Properties": {"QueueName": QUEUE_NAME}}
    )
    return str(logical_id)


def _resolved(value: object) -> str:
    # A join of pseudo parameters and literals, rendered as CloudFormation resolves it.
    if isinstance(value, str):
        return value
    assert isinstance(value, dict)
    if "Ref" in value:
        pseudo = {"AWS::Partition": "aws", "AWS::AccountId": "<account>"}
        return pseudo.get(value["Ref"], f"<{value['Ref']}>")
    separator, parts = value["Fn::Join"]
    return str(separator).join(_resolved(part) for part in parts)


def _crate_text(path: str) -> str:
    return (CRATES / path).read_text(encoding="utf-8")


# The crate.


def test_the_api_crate_is_a_workspace_member_with_its_binary() -> None:
    """The function is built from `crates/api-lambda`, whose binary is `api-lambda`."""
    workspace = tomllib.loads(_crate_text("Cargo.toml"))
    assert "api-lambda" in workspace["workspace"]["members"]
    manifest = tomllib.loads(API_MANIFEST.read_text(encoding="utf-8"))
    assert manifest["package"]["name"] == "api-lambda"
    assert (API_MANIFEST.parent / "src" / "main.rs").is_file()


def test_the_crate_reads_the_variables_the_stack_sets() -> None:
    """Each variable the stack sets is one `crates/api-lambda/src/config.rs` reads."""
    config = _crate_text("api-lambda/src/config.rs")
    variables = dict(re.findall(r'pub const (\w+_VARIABLE): &str = "(\w+)";', config))
    assert variables == {
        "TABLE_VARIABLE": "ITINERARYWATCH_TABLE",
        "ISSUER_VARIABLE": "ITINERARYWATCH_CLERK_ISSUER",
        "PUBLIC_KEY_VARIABLE": "ITINERARYWATCH_CLERK_PUBLIC_KEY",
        "AUTHORIZED_PARTIES_VARIABLE": "ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES",
    }
    assert "pub use dispatcher_lambda::QUEUE_VARIABLE;" in config
    dispatcher = _crate_text("dispatcher-lambda/src/lib.rs")
    assert 'pub const QUEUE_VARIABLE: &str = "ITINERARYWATCH_QUEUE_URL";' in dispatcher
    environment = _function(_template())[1]["Environment"]["Variables"]
    assert sorted(environment) == sorted([*variables.values(), "ITINERARYWATCH_QUEUE_URL"])


def test_the_api_calls_only_the_actions_its_role_allows() -> None:
    """GetItem, Query, PutItem and DeleteItem, and nothing else of DynamoDB.

    The store's `AccountStore`, `OwnedWatchStore`, `WatchStore` and history `Store` call nothing
    else, and the API's crate never calls the one `Scan`.
    """
    accounts = _crate_text("store/src/accounts.rs")
    writes = _crate_text("store/src/watch_writes.rs")
    lib = _crate_text("store/src/lib.rs")
    watch_store = lib.split("impl WatchStore for DynamoStore {")[1].split("\n}\n")[0]
    history_store = lib.split("impl Store for DynamoStore {")[1].split("\n}\n")[0]
    calls = set(
        re.findall(r"self\s*\.\s*(get_item|query_all|put_item|delete_item)\(", accounts)
        + re.findall(r"self\s*\.\s*(get_item|query_all|put_item|delete_item)\(", watch_store)
        + re.findall(r"self\s*\.\s*(get_item|put_item|delete_item_if_owner)\(", writes)
    )
    assert calls == {"get_item", "query_all", "put_item", "delete_item", "delete_item_if_owner"}
    assert ".delete_item()" in writes
    # The sailings' routes read the history (E0.8-T01-S02): its reads are `GetItem` and `Query`,
    # a search's latest check and a sailing's latest version a `Query` newest first, limit 1
    # (`query_newest`), and its writes, which the API never makes, `PutItem` and `DeleteItem`.
    history_calls = set(
        re.findall(
            r"self\s*\.\s*(get_item|query_all|query_newest|put_item|delete_item|put_version)\(",
            history_store,
        )
    )
    assert history_calls == {
        "get_item",
        "query_all",
        "query_newest",
        "put_item",
        "delete_item",
        "put_version",
    }
    assert ".client" not in history_store
    newest = lib.split("fn query_newest(")[1].split("\n    }\n")[0]
    assert re.findall(r"\.client\s*\.\s*(\w+)\(\)", newest) == ["query"]
    assert ".limit(1)" in newest
    assert ".scan_index_forward(false)" in newest
    for part in (accounts, writes, watch_store, history_store):
        for call in ("scan()", "update_item", "delete_every_item", "batch_"):
            assert call not in part, call
    for path in (CRATES / "api-lambda" / "src").glob("*.rs"):
        for call in ("delete_every_item", "scan()", "update_item"):
            assert call not in path.read_text(encoding="utf-8"), (path.name, call)
    assert API_TABLE_ACTIONS == (
        "dynamodb:DeleteItem",
        "dynamodb:GetItem",
        "dynamodb:PutItem",
        "dynamodb:Query",
    )
    assert "send_message_batch()" in _crate_text("dispatcher-lambda/src/sqs.rs")


# The timeouts.


def test_the_deadline_the_answer_and_the_start_fit_api_gateways_29_seconds() -> None:
    """20 s of calls, 5 s to answer, 25 s in all, and 4 s more inside the integration's 29 s."""
    deadline = re.search(
        r"pub const REQUEST_DEADLINE: Duration = Duration::from_secs\((\d+)\);",
        _crate_text("api-lambda/src/lib.rs"),
    )
    assert deadline is not None
    assert int(deadline.group(1)) == API_REQUEST_DEADLINE_SECONDS == 20  # noqa: PLR2004
    assert API_TIMEOUT_SECONDS == API_REQUEST_DEADLINE_SECONDS + API_ANSWER_SECONDS == 25  # noqa: PLR2004
    assert API_START_SECONDS == API_INTEGRATION_TIMEOUT_SECONDS - API_TIMEOUT_SECONDS == 4  # noqa: PLR2004
    assert API_INTEGRATION_TIMEOUT_SECONDS == 29  # noqa: PLR2004
    assert API_INTEGRATION_TIMEOUT_SECONDS <= HTTP_API_MAX_INTEGRATION_TIMEOUT_SECONDS
    # No sum of the calls' own bounds fits: six calls at 15 s are 90 s, a write's with a new
    # search now that it reads the settings (E0.9-T02-S03, D152). The deadline does.
    assert 6 * DYNAMODB_CALL_TIMEOUT_SECONDS > API_INTEGRATION_TIMEOUT_SECONDS
    # The binary gives the deadline to every store and the queue.
    main = _crate_text("api-lambda/src/main.rs")
    assert "let deadline = Instant::now() + REQUEST_DEADLINE;" in main
    assert main.count(".with_deadline(deadline)") == 5  # noqa: PLR2004 - Four stores, a queue.
    template = _template()
    assert _function(template)[1]["Timeout"] == API_TIMEOUT_SECONDS
    _, integration = _only(template, "AWS::ApiGatewayV2::Integration")
    assert integration["TimeoutInMillis"] == API_INTEGRATION_TIMEOUT_SECONDS * 1000


# The function, its log group and its role.


def test_the_function_is_built_from_the_crate_on_arm64() -> None:
    """`itinerarywatch-api`: provided.al2023 on arm64, 256 MB, its own role and log group."""
    template = _template()
    _, function = _function(template)
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["MemorySize"] == 256  # noqa: PLR2004
    assert PROJECT_TAG in function["Tags"]
    role_id, _ = _named(template, "AWS::IAM::Role", "RoleName", EXECUTION_ROLE)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    log_id, log_group = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_id}}
    assert log_group["RetentionInDays"] == 30  # noqa: PLR2004
    assert PROJECT_TAG in log_group["Tags"]


def test_the_function_has_no_reserved_concurrency_and_never_retries_a_ping() -> None:
    """The stage's throttle is the cost guard; the warming schedule's invocation is not retried.

    API Gateway invokes the function synchronously, so Lambda's asynchronous retries never apply
    to a request; the schedule invokes it asynchronously (D129), and its two retries are off.
    """
    template = _template()
    function_id, function = _function(template)
    assert "ReservedConcurrentExecutions" not in function
    configs = template.find_resources("AWS::Lambda::EventInvokeConfig")
    assert [
        config["Properties"]
        for config in configs.values()
        if config["Properties"]["FunctionName"] == {"Ref": function_id}
    ] == [
        {"FunctionName": {"Ref": function_id}, "MaximumRetryAttempts": 0, "Qualifier": "$LATEST"},
    ]


# The warming schedule (E0.8-T02-S03, D129, #74).


def test_the_warming_schedule_pings_the_function_every_3_minutes_with_no_retry() -> None:
    """`rate(3 minutes)`, the ping, no flexible window or retry, the default group, its own role."""
    template = _template()
    function_id, _ = _function(template)
    role_id, _ = _named(template, "AWS::IAM::Role", "RoleName", WARMING_ROLE)
    _, schedule = _named(template, "AWS::Scheduler::Schedule", "Name", WARMING_SCHEDULE)
    assert schedule["ScheduleExpression"] == "rate(3 minutes)"
    assert "ScheduleExpressionTimezone" not in schedule
    assert schedule["FlexibleTimeWindow"] == {"Mode": "OFF"}
    assert schedule["State"] == "ENABLED"
    assert schedule["Target"] == {
        "Arn": {"Fn::GetAtt": [function_id, "Arn"]},
        "RoleArn": {"Fn::GetAtt": [role_id, "Arn"]},
        "Input": '{"warm":true}',
        "RetryPolicy": {"MaximumRetryAttempts": 0},
    }
    assert "GroupName" not in schedule
    assert "StartDate" not in schedule
    assert "EndDate" not in schedule


def test_the_warming_input_is_the_ping_the_crate_recognises_exactly() -> None:
    """The schedule's input is the crate's `WARMING_PING`, byte for byte, and parses to it."""
    ping = re.search(
        r'pub const WARMING_PING: &str = r#"(.*)"#;', _crate_text("api-lambda/src/event.rs")
    )
    assert ping is not None
    assert ping.group(1) == API_WARMING_INPUT == '{"warm":true}'
    assert json.loads(API_WARMING_INPUT) == {"warm": True}
    _, schedule = _named(_template(), "AWS::Scheduler::Schedule", "Name", WARMING_SCHEDULE)
    assert schedule["Target"]["Input"] == ping.group(1)
    # The binary answers it, and a near miss is still the 400 it was (D129).
    main = _crate_text("api-lambda/src/main.rs")
    assert "Payload::WarmingPing =>" in main
    assert 'tracing::info!("Request other other: status {}", response.status);' in main


def test_the_warming_schedules_role_may_invoke_the_api_function_and_nothing_else() -> None:
    """Only EventBridge Scheduler in this account assumes it; one permission, the boundary, tag."""
    template = _template()
    function_id, _ = _function(template)
    _, role = _named(template, "AWS::IAM::Role", "RoleName", WARMING_ROLE)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Condition": {"StringEquals": {"aws:SourceAccount": ACCOUNT}},
            "Effect": "Allow",
            "Principal": {"Service": "scheduler.amazonaws.com"},
        },
    ]
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeApi"]
    assert role["Policies"][0]["PolicyDocument"]["Statement"] == [
        {
            "Action": "lambda:InvokeFunction",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [function_id, "Arn"]},
        },
    ]
    assert "ManagedPolicyArns" not in role
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


def test_the_warming_schedule_and_its_role_have_the_project_prefix() -> None:
    """Both names start with `itinerarywatch-`, as the execution policy's statements need (D47)."""
    assert WARMING_SCHEDULE == API_WARMING_SCHEDULE_NAME == "itinerarywatch-api-warming"
    assert WARMING_ROLE == API_WARMING_SCHEDULE_ROLE_NAME == "itinerarywatch-api-warming-schedule"
    assert API_WARMING_EXPRESSION == "rate(3 minutes)"


def test_the_execution_role_holds_the_tables_calls_the_queues_send_and_its_logs() -> None:
    """Three inline policies, the boundary, and no managed policy."""
    template = _template()
    _, role = _named(template, "AWS::IAM::Role", "RoleName", EXECUTION_ROLE)
    table_id, _ = _named(template, "AWS::DynamoDB::Table", "TableName", DATA_TABLE)
    log_id, _ = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
    assert sorted(policies) == ["ReadWriteUsersAndWatches", "SendToTheChecksQueue", "WriteOwnLogs"]
    assert policies["ReadWriteUsersAndWatches"]["Statement"] == [
        {
            "Action": list(API_TABLE_ACTIONS),
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [table_id, "Arn"]},
        },
    ]
    (send,) = policies["SendToTheChecksQueue"]["Statement"]
    assert (send["Action"], send["Effect"]) == ("sqs:SendMessage", "Allow")
    assert send["Resource"] == {"Fn::GetAtt": [_checks_queue(template), "Arn"]}
    assert policies["WriteOwnLogs"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_id, "Arn"]},
        },
    ]


def test_the_github_workflows_role_gets_nothing_new() -> None:
    """`itinerarywatch-github-history` MAY NOT invoke the API: it is reached over HTTPS only."""
    template = _template()
    function_id, _ = _function(template)
    _, role = _named(template, "AWS::IAM::Role", "RoleName", "itinerarywatch-github-history")
    assert function_id not in json.dumps(role)


# The environment.


def test_the_public_key_reaches_the_function_byte_for_byte_with_its_newlines() -> None:
    """D111: the PEM is the variable's value exactly, the instance's key with its newlines."""
    environment = _function(_template())[1]["Environment"]["Variables"]
    pem = environment["ITINERARYWATCH_CLERK_PUBLIC_KEY"]
    example = json.loads(EXAMPLE_PATH.read_text(encoding="utf-8"))["clerkPublicKey"]
    assert pem == example == CLERK_PUBLIC_KEY
    assert pem.count("\n") == 9  # noqa: PLR2004 - Two labels and seven lines of base64.
    assert pem.startswith("-----BEGIN PUBLIC KEY-----\nMIIBIjAN")
    assert pem.endswith("\n-----END PUBLIC KEY-----\n")


def test_the_environment_holds_the_instances_clerk_settings_the_table_and_the_queue() -> None:
    """The instance's issuer, the authorized party, and the queue's URL, and no publishable key.

    The one party is the web app's origin: the API serves no page since E0.8-T04-S01 removed v0.7's
    demo page, so its own origin is none (D106, D120 9, D139).
    """
    template = _template()
    environment = _function(template)[1]["Environment"]["Variables"]
    assert environment["ITINERARYWATCH_TABLE"] == DATA_TABLE
    assert environment["ITINERARYWATCH_CLERK_ISSUER"] == CLERK_ISSUER
    assert environment["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == json.dumps([WEB_ORIGIN])
    # Only v0.7's demo page read the publishable key, and the web app keeps its own (D139).
    assert "ITINERARYWATCH_CLERK_PUBLISHABLE_KEY" not in environment
    assert not any("PUBLISHABLE" in name for name in environment)
    assert environment["ITINERARYWATCH_QUEUE_URL"] == {"Ref": _checks_queue(template)}


def test_the_publishable_key_changes_nothing_in_the_function() -> None:
    """The function holds no publishable key (D139): another instance's key changes nothing."""
    other = {
        "clerkPublishableKey": "pk_live_Y2xlcmsuZXhhbXBsZS5vcmck",
        "clerkFrontendApiOrigin": "https://clerk.example.org",
    }
    variables = _function(_template(other))[1]["Environment"]["Variables"]
    assert variables == _function(_template())[1]["Environment"]["Variables"]


def test_the_function_reads_the_example_as_crates_api_lambda_tests_it() -> None:
    """`crates/api-lambda`'s test reads `instance.example.json` for the stack's Clerk settings.

    So the function's configuration is checked against the settings the stack sets from the same
    file: its issuer, its key and its web origin, the one authorized party.
    """
    environment = _function(_template())[1]["Environment"]["Variables"]
    example = json.loads(EXAMPLE_PATH.read_text(encoding="utf-8"))
    assert environment["ITINERARYWATCH_CLERK_ISSUER"] == example["clerkIssuer"]
    assert json.loads(environment["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"]) == [
        example["webOrigin"]
    ]
    assert environment["ITINERARYWATCH_CLERK_PUBLIC_KEY"] == example["clerkPublicKey"]
    deadline = (CRATES / "api-lambda" / "tests" / "sign_in" / "deadline.rs").read_text(
        encoding="utf-8"
    )
    assert '.join("../../instance.example.json")' in deadline


def test_the_environment_fits_lambdas_4_kb() -> None:
    """Names and values, with the queue's URL at its longest, inside 4,096 bytes."""
    assert LAMBDA_ENVIRONMENT_LIMIT_BYTES == 4096  # noqa: PLR2004
    environment = _function(_template())[1]["Environment"]["Variables"]
    size = environment_size(environment, REGION)
    assert 600 < size < LAMBDA_ENVIRONMENT_LIMIT_BYTES  # noqa: PLR2004 - The key is most of it.


def test_a_public_key_past_lambdas_4_kb_fails_synthesis() -> None:
    """A key so long that the environment passes 4 KB is refused, naming its key."""
    line = "A" * 64 + "\n"
    huge = "-----BEGIN PUBLIC KEY-----\n" + line * 60 + "-----END PUBLIC KEY-----\n"
    with pytest.raises(ValueError, match="clerkPublicKey"):
        _template({"clerkPublicKey": huge})


# A host of four 63-character labels and `.com`: 259 characters, 6 over the function's 253.
LONG_HOST = ".".join(["a" * 63] * 4 + ["com"])
# The longest host the function accepts: 253 characters, three labels of 63, one of 57, `.com`.
LONGEST_HOST = ".".join(["a" * 63] * 3 + ["a" * 57, "com"])


@pytest.mark.parametrize(
    ("key", "value"),
    [
        ("clerkPublicKey", CLERK_PUBLIC_KEY.replace("\n", "")),
        ("clerkPublicKey", CLERK_PUBLIC_KEY.rstrip("\n")),
        ("clerkPublicKey", CLERK_PUBLIC_KEY.replace("\n", "\\n")),
        ("clerkPublicKey", CLERK_PUBLIC_KEY.replace("PUBLIC", "PRIVATE")),
        ("clerkIssuer", "http://clerk.example.com"),
        ("clerkIssuer", "https://clerk.example.com/"),
        ("clerkIssuer", "https://Clerk.example.com"),
        ("clerkAuthorizedParties", "[]"),
        ("clerkAuthorizedParties", '["https://example.com/"]'),
        ("clerkAuthorizedParties", "https://example.com"),
        ("clerkAuthorizedParties", '["*"]'),
        ("clerkAuthorizedParties", "null"),
        ("clerkAuthorizedParties", '{"https://example.com": true}'),
        ("clerkAuthorizedParties", "[1]"),
        ("clerkAuthorizedParties", '["https://Example.com"]'),
        ("clerkAuthorizedParties", '["http://example.com"]'),
        ("clerkAuthorizedParties", f'["https://{LONG_HOST}"]'),
        ("clerkAuthorizedParties", f'["https://example.com","https://{LONG_HOST}"]'),
        ("clerkIssuer", f"https://{LONG_HOST}"),
        ("apiDomainName", "API.example.com"),
        ("apiDomainName", "localhost"),
        ("webOrigin", "http://example.com"),
        ("webOrigin", "https://example.com/"),
        ("webOrigin", "https://example.com:8443"),
        ("webOrigin", "https://Example.com"),
        ("webOrigin", "*"),
        ("webOrigin", ""),
        ("webOrigin", "https://other.example.com"),
    ],
)
def test_a_clerk_setting_or_domain_the_function_would_refuse_fails_synthesis(
    key: str, value: str
) -> None:
    """Synthesis refuses what `crates/api-lambda` would, so no deploy carries it."""
    with pytest.raises(ValueError, match=key):
        _template({key: value})


@pytest.mark.parametrize("value", [[], "[]", [1], "null", "not json"])
def test_authorized_parties_given_empty_or_not_a_list_of_origins_fail_synthesis(
    value: object,
) -> None:
    """A real list in `cdk.json` is checked as `-c`'s string is: the function refuses the same."""
    with pytest.raises(ValueError, match="clerkAuthorizedParties"):
        _template({"clerkAuthorizedParties": value})


def test_a_host_of_the_longest_length_the_function_accepts_passes_synthesis() -> None:
    """The cap is 253 characters, as `is_origin` in the crate has it, and not one fewer."""
    assert len(LONG_HOST) == 259  # noqa: PLR2004 - The host the cases above are over the cap by.
    assert len(LONGEST_HOST) == 253  # noqa: PLR2004 - The function's cap.
    origin = f"https://{LONGEST_HOST}"
    template = _template({"clerkAuthorizedParties": [origin], "clerkIssuer": origin})
    variables = _function(template)[1]["Environment"]["Variables"]
    assert variables["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == json.dumps(
        [origin], separators=(",", ":")
    )
    assert variables["ITINERARYWATCH_CLERK_ISSUER"] == origin


def test_the_authorized_parties_default_to_the_web_origin_alone() -> None:
    """An instance's web origin is the one party, and the API's own domain is none (D139)."""
    environment = _function(_template({"apiDomainName": "api.example.org", **OTHER_WEB}))[1][
        "Environment"
    ]
    assert environment["Variables"]["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == (
        f'["https://{OTHER_DOMAIN}"]'
    )
    # The API's domain, with a certificate or not, never adds its own origin.
    for settings in ({}, WITH_DOMAIN, NO_DOMAIN, {"apiDomainName": "api.example.org"}):
        variables = _function(_template(settings))[1]["Environment"]["Variables"]
        assert variables["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == json.dumps([WEB_ORIGIN])


def test_given_authorized_parties_win_over_the_default() -> None:
    """`clerkAuthorizedParties` is used as given, as a string or as a list, in its order."""
    given = '["https://api.example.org","https://example.org"]'
    for value in (given, json.loads(given)):
        environment = _function(
            _template({"apiDomainName": "api.example.org", "clerkAuthorizedParties": value})
        )[1]["Environment"]
        assert environment["Variables"]["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == given
    alone = _function(
        _template(
            {
                **OTHER_WEB,
                "clerkAuthorizedParties": '["https://a.example.com"]',
            }
        )
    )[1]["Environment"]
    assert (
        alone["Variables"]["ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"] == '["https://a.example.com"]'
    )


# The HTTP API.


def test_the_http_api_has_no_default_endpoint_and_carries_the_tag() -> None:
    """Its default `execute-api` endpoint is off, it is named and tagged, and has no CDN."""
    template = _template()
    _, api = _only(template, "AWS::ApiGatewayV2::Api")
    assert api["Name"] == "itinerarywatch-api"
    assert api["ProtocolType"] == "HTTP"
    assert api["DisableExecuteApiEndpoint"] is True
    assert api["Tags"] == PROJECT_TAG_MAP
    assert not template.find_resources("AWS::CloudFront::Distribution")


def test_every_path_and_method_goes_to_the_function_with_no_authorizer() -> None:
    """One `$default` route, one AWS_PROXY integration of payload 2.0, and no authorizer."""
    template = _template()
    api_id, _ = _only(template, "AWS::ApiGatewayV2::Api")
    function_id, _ = _function(template)
    integration_id, integration = _only(template, "AWS::ApiGatewayV2::Integration")
    assert integration["ApiId"] == {"Ref": api_id}
    assert integration["IntegrationType"] == "AWS_PROXY"
    assert integration["PayloadFormatVersion"] == "2.0"
    assert integration["IntegrationUri"] == {"Fn::GetAtt": [function_id, "Arn"]}
    assert "CredentialsArn" not in integration
    _, route = _named(template, "AWS::ApiGatewayV2::Route", "RouteKey", "$default")
    assert route == {
        "ApiId": {"Ref": api_id},
        "RouteKey": "$default",
        "AuthorizationType": "NONE",
        "Target": route["Target"],
    }
    assert _resolved(route["Target"]) == f"integrations/<{integration_id}>"
    assert not template.find_resources("AWS::ApiGatewayV2::Authorizer")
    _, permission = _only(template, "AWS::Lambda::Permission")
    assert permission["Principal"] == "apigateway.amazonaws.com"
    assert permission["Action"] == "lambda:InvokeFunction"
    assert permission["FunctionName"] == {"Fn::GetAtt": [function_id, "Arn"]}
    assert _resolved(permission["SourceArn"]).endswith(f"<{api_id}>/*/*")


def test_the_default_stage_is_throttled_and_deploys_itself() -> None:
    """`$default`, auto-deployed, 10 requests a second with bursts of 20, and tagged."""
    _, stage = _only(_template(), "AWS::ApiGatewayV2::Stage")
    assert stage["StageName"] == "$default"
    assert stage["AutoDeploy"] is True
    assert stage["DefaultRouteSettings"] == {
        "ThrottlingRateLimit": API_THROTTLE_RATE,
        "ThrottlingBurstLimit": API_THROTTLE_BURST,
    }
    assert (API_THROTTLE_RATE, API_THROTTLE_BURST) == (10, 20)
    assert stage["Tags"] == PROJECT_TAG_MAP


# CORS (E0.8-T01-S01).


def test_cors_allows_the_web_origin_alone_with_the_apis_methods_and_headers() -> None:
    """API Gateway's own CORS: one origin, four methods, three headers, no credentials, a day.

    `X-Act-As` is the user an admin acts as (E0.12-T02-S05, D252), which the web app sends.
    """
    _, api = _only(_template(), "AWS::ApiGatewayV2::Api")
    assert api["CorsConfiguration"] == {
        "AllowOrigins": [WEB_ORIGIN],
        "AllowMethods": ["GET", "POST", "PATCH", "DELETE"],
        "AllowHeaders": ["Authorization", "Content-Type", "X-Act-As"],
        "AllowCredentials": False,
        "MaxAge": 86400,
    }
    assert "ExposeHeaders" not in api["CorsConfiguration"]


@pytest.mark.parametrize("settings", [{}, WITH_DOMAIN, NO_DOMAIN, OTHER_WEB])
def test_every_preflight_goes_to_the_function_through_default(
    settings: Mapping[str, object],
) -> None:
    """`$default` is the only route, so a preflight reaches the function, which answers 204 (D127).

    PR #84's `OPTIONS /{proxy+}` route with no integration did not keep `OPTIONS` from the function:
    after its deploy, a preflight at 9:53:10pm EST on 2026-12-05 was still the function's 405. The
    route is removed, and API Gateway adds the CORS configuration's headers to the function's 204.
    """
    template = _template(settings)
    routes = template.find_resources("AWS::ApiGatewayV2::Route")
    assert [route["Properties"]["RouteKey"] for route in routes.values()] == ["$default"]
    _, api = _only(template, "AWS::ApiGatewayV2::Api")
    assert api["CorsConfiguration"]["AllowOrigins"]


def test_cors_follows_an_instances_web_origin() -> None:
    """`webOrigin` is the one origin CORS allows, whatever the authorized parties are."""
    given = '["https://api.example.com"]'
    template = _template({**OTHER_WEB, "clerkAuthorizedParties": given})
    _, api = _only(template, "AWS::ApiGatewayV2::Api")
    assert api["CorsConfiguration"]["AllowOrigins"] == [f"https://{OTHER_DOMAIN}"]


def test_the_function_sets_no_cors_header_of_its_own() -> None:
    """API Gateway ignores an integration's CORS headers once CORS is configured, so none is set."""
    for path in (CRATES / "api-lambda" / "src").rglob("*.rs"):
        assert "access-control-" not in path.read_text(encoding="utf-8").lower(), path


def test_cdk_json_holds_no_instances_value() -> None:
    """D147, 6: every instance's value is in `ITINERARYWATCH_INSTANCE`, none in `cdk.json`."""
    settings = json.loads(CDK_JSON.read_text(encoding="utf-8"))
    for key in ("webOrigin", "apiCertificateId", "apiDomainName", "clerkIssuer", "emailSender"):
        assert key not in settings["context"], key
    assert "@aws-cdk/core:bootstrapQualifier" not in settings["context"]
    assert "toolkitStackName" not in settings


# The custom domain (D115).


def test_with_no_certificate_id_the_api_has_no_domain_mapping_or_output() -> None:
    """Deployed and unreachable: no domain name, no mapping and no output."""
    template = _template(NO_DOMAIN)
    assert not template.find_resources("AWS::ApiGatewayV2::DomainName")
    assert not template.find_resources("AWS::ApiGatewayV2::ApiMapping")
    outputs = template.to_json().get("Outputs", {})
    assert "ApiDomainTarget" not in outputs
    assert "ApiDomainName" not in outputs
    assert template.find_resources("AWS::ApiGatewayV2::Api")


def test_with_a_certificate_id_the_domain_imports_it_from_the_stacks_own_account() -> None:
    """The ARN is built from the pseudo account and the region, and the domain is regional."""
    template = _template(WITH_DOMAIN)
    _, domain = _only(template, "AWS::ApiGatewayV2::DomainName")
    assert domain["DomainName"] == API_DOMAIN
    (configuration,) = domain["DomainNameConfigurations"]
    assert _resolved(configuration["CertificateArn"]) == (
        f"arn:aws:acm:{REGION}:<account>:certificate/{CERTIFICATE_ID}"
    )
    assert configuration["EndpointType"] == "REGIONAL"
    assert configuration["SecurityPolicy"] == "TLS_1_2"
    assert domain["Tags"] == PROJECT_TAG_MAP
    assert ACCOUNT not in json.dumps(domain)
    assert not template.find_resources("AWS::CertificateManager::Certificate")


def test_with_a_certificate_id_the_domains_root_maps_to_the_default_stage() -> None:
    """One mapping, no key, to `$default`."""
    template = _template(WITH_DOMAIN)
    api_id, _ = _only(template, "AWS::ApiGatewayV2::Api")
    domain_id, _ = _only(template, "AWS::ApiGatewayV2::DomainName")
    _, mapping = _only(template, "AWS::ApiGatewayV2::ApiMapping")
    assert mapping["ApiId"] == {"Ref": api_id}
    assert mapping["DomainName"] == {"Ref": domain_id}
    assert mapping["Stage"] == "$default"
    assert "ApiMappingKey" not in mapping


def test_with_a_certificate_id_the_mapping_is_made_after_the_stage() -> None:
    """The mapping names its stage as the literal `$default`, not a reference to it.

    So only `DependsOn` keeps CloudFormation from making the mapping before the stage exists, which
    API Gateway refuses on the first deploy.
    """
    template = _template(WITH_DOMAIN)
    stage_id, _ = _only(template, "AWS::ApiGatewayV2::Stage")
    mapping_id, _ = _only(template, "AWS::ApiGatewayV2::ApiMapping")
    depends_on = template.to_json()["Resources"][mapping_id].get("DependsOn", [])
    assert stage_id in ([depends_on] if isinstance(depends_on, str) else depends_on)


def test_with_a_certificate_id_the_output_names_the_regional_target_alone() -> None:
    """`ApiDomainTarget` is the domain's regional name, which holds no account id."""
    template = _template(WITH_DOMAIN)
    domain_id, _ = _only(template, "AWS::ApiGatewayV2::DomainName")
    outputs = template.to_json()["Outputs"]
    output = outputs["ApiDomainTarget"]
    assert output["Value"] == {"Fn::GetAtt": [domain_id, "RegionalDomainName"]}
    assert outputs["ApiDomainName"]["Value"] == API_DOMAIN
    for name in ("ApiDomainTarget", "ApiDomainName"):
        assert ACCOUNT not in json.dumps(outputs[name])
        assert "AWS::AccountId" not in json.dumps(outputs[name])


@pytest.mark.parametrize(
    "value",
    [
        "",
        "0B7C4A7E-1F2D-4C3B-9A8E-123456789ABC",
        f"arn:aws:acm:{REGION}:{ACCOUNT}:certificate/{CERTIFICATE_ID}",
        f"certificate/{CERTIFICATE_ID}",
        f"{{{CERTIFICATE_ID}}}",
        CERTIFICATE_ID[:-1],
        f"{CERTIFICATE_ID} ",
        "0b7c4a7e1f2d4c3b9a8e123456789abc",
        42,
    ],
)
def test_a_malformed_certificate_id_fails_synthesis(value: object) -> None:
    """Only the lowercase UUID MAY be given, never the ARN, which holds the account id (D92)."""
    with pytest.raises(ValueError, match="apiCertificateId"):
        _template({KEY_API_CERTIFICATE_ID: value})


def test_the_examples_certificate_id_is_a_lowercase_uuid_alone() -> None:
    """The committed example's id is the UUID alone: never an ARN or an account id."""
    value = json.loads(EXAMPLE_PATH.read_text(encoding="utf-8"))[KEY_API_CERTIFICATE_ID]
    assert re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", value)
    assert _template().find_resources("AWS::ApiGatewayV2::DomainName")
