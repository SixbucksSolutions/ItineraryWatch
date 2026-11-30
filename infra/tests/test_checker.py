"""Tests of the checker and its schedule in the application stack (E0.4-T03-S01)."""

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
    CHECKER_HEADROOM_SECONDS,
    CHECKER_MANIFEST,
    CHECKER_MAX_SEARCHES,
    CHECKER_READS_SECONDS_PER_SEARCH,
    CHECKER_SECONDS_PER_SEARCH,
    CHECKER_STORE_SECONDS_PER_SEARCH,
    CHECKER_TABLE_ACTIONS,
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    READER_REQUEST_TIMEOUT_SECONDS,
    REQUEST_WINDOWS,
    checker_timeout_seconds,
)
from itinerarywatch_infra.config import DEFAULT_CHECKER_SEARCHES

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = CHECKER_MANIFEST.parent.parent
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-checker"
EXECUTION_ROLE = "itinerarywatch-checker-execution"
SCHEDULE = "itinerarywatch-checker-daily"
SCHEDULE_ROLE = "itinerarywatch-checker-schedule"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
DATA_TABLE = "itinerarywatch-data"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)
# The checker's timeout for one search: Celebrity's 150 s, the store's 60 s and 30 s once.
ONE_SEARCH_TIMEOUT_SECONDS = 240
MEMORY_MIB = 256
RETENTION_DAYS = 30


def _search(number: int) -> str:
    """A Celebrity search of its own, which the adapter accepts."""
    return f"https://www.celebritycruises.com/cruises?search=nights:{number}|visiting:CARI"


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


def _schedule(template: Template) -> dict[str, Any]:
    return _named(template, "AWS::Scheduler::Schedule", "Name", SCHEDULE)[1]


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
    assert 'pub const SEARCHES_VARIABLE: &str = "ITINERARYWATCH_SEARCHES";' in source
    assert 'pub const TABLE_VARIABLE: &str = "ITINERARYWATCH_TABLE";' in source


# The timeout.


def test_the_crates_limits_are_the_ones_the_timeout_is_sized_from() -> None:
    """The timeout's arithmetic holds the crates' own limits: a change to one fails here."""
    transport = r"const TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("celebrity/src/transport.rs", transport) == (
        READER_REQUEST_TIMEOUT_SECONDS
    )
    max_pages = _crate_constant("celebrity/src/lib.rs", r"pub const MAX_PAGES: u32 = (\d+);")
    assert max_pages == CELEBRITY_MAX_REQUESTS
    call = r"pub const DYNAMODB_CALL_TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("checker-lambda/src/lib.rs", call) == DYNAMODB_CALL_TIMEOUT_SECONDS


def test_one_search_is_celebritys_read_and_the_stores_calls() -> None:
    """A search is 5 pages of two 15 s windows, 150 s, and 60 s for the store: 210 s."""
    assert CHECKER_READS_SECONDS_PER_SEARCH == (
        CELEBRITY_MAX_REQUESTS * REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS
    )
    assert CHECKER_READS_SECONDS_PER_SEARCH == 150  # noqa: PLR2004 - 5 x 2 x 15 s.
    # The store's budget holds four of its calls at their full timeout, retries included.
    assert CHECKER_STORE_SECONDS_PER_SEARCH >= 4 * DYNAMODB_CALL_TIMEOUT_SECONDS
    assert CHECKER_SECONDS_PER_SEARCH == 210  # noqa: PLR2004 - 150 s and 60 s.
    assert CHECKER_HEADROOM_SECONDS >= 2 * READER_REQUEST_TIMEOUT_SECONDS


@pytest.mark.parametrize(
    ("searches", "seconds"),
    [(1, ONE_SEARCH_TIMEOUT_SECONDS), (2, 450), (3, 660), (4, 870)],
)
def test_the_timeout_grows_with_the_searches_checked_in_turn(searches: int, seconds: int) -> None:
    """The searches run one after another, so each adds its whole 210 s."""
    assert checker_timeout_seconds(searches) == seconds
    assert seconds <= LAMBDA_MAX_TIMEOUT_SECONDS


def test_no_more_searches_than_fit_in_lambdas_longest_timeout() -> None:
    """Four searches fit in 900 s, and a fifth does not."""
    assert CHECKER_MAX_SEARCHES == 4  # noqa: PLR2004 - (900 - 30) // 210.
    with pytest.raises(ValueError, match="at most 4 MAY be listed"):
        checker_timeout_seconds(CHECKER_MAX_SEARCHES + 1)


# The function.


def test_the_function_is_a_rust_function_on_arm64_with_one_invocation_at_a_time() -> None:
    """The checker runs on `provided.al2023` on arm64, by its fixed name, one at a time (D66)."""
    _, function = _function(_template())
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == ONE_SEARCH_TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert function["ReservedConcurrentExecutions"] == 1
    assert PROJECT_TAG in function["Tags"]


def test_the_function_is_told_the_searches_and_the_table_and_nothing_else() -> None:
    """Its environment holds the searches as a JSON list and the data table's name, and no more."""
    _, function = _function(_template())
    variables = function["Environment"]["Variables"]
    assert sorted(variables) == ["ITINERARYWATCH_SEARCHES", "ITINERARYWATCH_TABLE"]
    assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == [TERRY]
    assert list(DEFAULT_CHECKER_SEARCHES) == [TERRY]
    assert variables["ITINERARYWATCH_TABLE"] == DATA_TABLE


def test_an_asynchronous_invocation_is_never_retried() -> None:
    """The schedule invokes asynchronously; Lambda's own two retries are turned off (D57, D66)."""
    template = _template()
    function_id, _ = _function(template)
    configs = template.find_resources("AWS::Lambda::EventInvokeConfig")
    # The rehearsal has one too (E0.4-T03-S02), which `test_rehearsal_and_history.py` checks.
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


def test_the_execution_role_may_only_use_the_data_table_and_write_its_own_logs() -> None:
    """Lambda's role, with two inline policies: the store's four calls on the data table, logs."""
    template = _template()
    _, role = _role(template, EXECUTION_ROLE)
    log_group_id, _ = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Effect": "Allow",
            "Principal": {"Service": "lambda.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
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
    assert policies["WriteOwnLogs"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]
    assert sorted(policies) == ["ReadWriteHistory", "WriteOwnLogs"]
    template.resource_count_is("AWS::IAM::Policy", 0)


@pytest.mark.parametrize("name", [EXECUTION_ROLE, SCHEDULE_ROLE])
def test_both_roles_carry_the_boundary_and_the_tag(name: str) -> None:
    """Each role the checker adds carries `itinerarywatch-boundary` (D47) and the tag (D46)."""
    _, role = _role(_template(), name)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


# The schedule.


def test_the_schedule_runs_the_checker_once_a_day_at_ten_utc() -> None:
    """Daily at 10:00 UTC by default, with no flexible window, no retry and a constant input."""
    template = _template()
    function_id, _ = _function(template)
    role_id, _ = _role(template, SCHEDULE_ROLE)
    schedule = _schedule(template)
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


def test_the_schedule_role_may_only_invoke_the_checker() -> None:
    """Only EventBridge Scheduler in this account assumes it, and it MAY invoke the checker only."""
    template = _template()
    function_id, _ = _function(template)
    _, role = _role(template, SCHEDULE_ROLE)
    assert role["AssumeRolePolicyDocument"]["Statement"] == [
        {
            "Action": "sts:AssumeRole",
            "Condition": {"StringEquals": {"aws:SourceAccount": ACCOUNT}},
            "Effect": "Allow",
            "Principal": {"Service": "scheduler.amazonaws.com"},
        },
    ]
    assert "ManagedPolicyArns" not in role
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeChecker"]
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
    _, role = _role(_template(), SCHEDULE_ROLE)
    condition = role["AssumeRolePolicyDocument"]["Statement"][0]["Condition"]
    assert condition == {"StringEquals": {"aws:SourceAccount": {"Ref": "AWS::AccountId"}}}


def test_every_name_the_checker_sets_has_the_project_prefix() -> None:
    """The function, the log group, the schedule and both roles start with `itinerarywatch-`."""
    template = _template()
    names = [
        _function(template)[1]["FunctionName"],
        LOG_GROUP.removeprefix("/aws/lambda/"),
        _schedule(template)["Name"],
        _role(template, EXECUTION_ROLE)[1]["RoleName"],
        _role(template, SCHEDULE_ROLE)[1]["RoleName"],
    ]
    assert all(name.startswith("itinerarywatch-") for name in names)


# The context.


@pytest.mark.parametrize(
    ("time", "expression"),
    [
        ("06:30", "cron(30 6 * * ? *)"),
        ("00:00", "cron(0 0 * * ? *)"),
        ("23:59", "cron(59 23 * * ? *)"),
    ],
)
def test_the_schedule_time_comes_from_context(time: str, expression: str) -> None:
    """`checkerScheduleTime` sets the UTC time of day, as `HH:MM`."""
    schedule = _schedule(_template({"checkerScheduleTime": time}))
    assert schedule["ScheduleExpression"] == expression
    assert schedule["ScheduleExpressionTimezone"] == "UTC"


@pytest.mark.parametrize(
    "searches",
    [
        [_search(7), TERRY],
        json.dumps([_search(7), TERRY]),
    ],
    ids=["a list, as cdk.json gives it", "a JSON string, as -c gives it"],
)
def test_the_searches_come_from_context(searches: object) -> None:
    """`checkerSearches` lists the searches, in order, and sets the timeout from their number."""
    _, function = _function(_template({"checkerSearches": searches}))
    variables = function["Environment"]["Variables"]
    assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == [_search(7), TERRY]
    assert function["Timeout"] == checker_timeout_seconds(2)


def test_four_searches_are_the_most_and_fit() -> None:
    """Four searches get 870 s, inside Lambda's 900 s."""
    _, function = _function(_template({"checkerSearches": [_search(n) for n in range(1, 5)]}))
    assert function["Timeout"] == 870  # noqa: PLR2004 - 4 x 210 s + 30 s.


# Terry's Norwegian search for the same trip (docs/epics/v0.5.md).
NORWEGIAN_TERRY = (
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028"
    "&durations=15,9-14&sort=duration_desc"
)


@pytest.mark.parametrize(
    ("context", "words"),
    [
        ({"checkerSearches": []}, "lists no search"),
        ({"checkerSearches": "[]"}, "lists no search"),
        ({"checkerSearches": "not json"}, "not a JSON list"),
        ({"checkerSearches": {"url": TERRY}}, "list of search URLs"),
        ({"checkerSearches": [1]}, "list of search URLs"),
        (
            {"checkerSearches": ["https://www.ncl.com/vacations?destinations=CARIBBEAN"]},
            "has no `dates`",
        ),
        (
            {
                "checkerSearches": [
                    TERRY,
                    NORWEGIAN_TERRY,
                ]
            },
            "search 2 is Norwegian's, and the checker reads Norwegian only from E0.5-T03-S01",
        ),
        (
            {"checkerSearches": [TERRY, "https://www.royalcaribbean.com/cruises?search=nights:7"]},
            "search 2: .* only Celebrity's",
        ),
        ({"checkerSearches": [TERRY.replace("country=USA", "country=GBR")]}, "country"),
        ({"checkerSearches": [_search(7) + "&sort=NIGHTS"]}, "sort"),
        ({"checkerSearches": [_search(7) + "|nights:8"]}, "more than once"),
        (
            {"checkerSearches": [TERRY, TERRY + "&utm_source=mail"]},
            "search 2 is the same search as search 1",
        ),
        ({"checkerSearches": [_search(n) for n in range(1, 6)]}, "at most 4 MAY be listed"),
        ({"checkerScheduleTime": "10"}, "not HH:MM"),
        ({"checkerScheduleTime": "9:00"}, "not HH:MM"),
        ({"checkerScheduleTime": "24:00"}, "not HH:MM"),
        ({"checkerScheduleTime": "10:60"}, "not HH:MM"),
        ({"checkerScheduleTime": "10:00Z"}, "not HH:MM"),
        ({"checkerScheduleTime": ""}, "not HH:MM"),
    ],
)
def test_synthesis_refuses_a_bad_checker_context(context: dict[str, object], words: str) -> None:
    """A URL no adapter reads, an empty list, a duplicate, too many or a bad time stop synth."""
    with pytest.raises(ValueError, match=f"is not valid: .*{words}"):
        build({"aws:cdk:bundling-stacks": [], **context})


def test_synthesis_refuses_searches_past_lambdas_environment_limit() -> None:
    """Searches whose JSON passes Lambda's 4 KB of variables stop synth before a deploy fails."""
    long = [_search(n) + "|ship:" + "A" * 1100 for n in range(1, 5)]
    with pytest.raises(ValueError, match="past Lambda's 4096"):
        build({"aws:cdk:bundling-stacks": [], "checkerSearches": long})
