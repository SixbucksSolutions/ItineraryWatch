"""Tests of the checker and its schedules in the application stack (E0.4-T03-S01, E0.5-T03-S01)."""

import itertools
import json
import re
import tomllib
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import Stack
from aws_cdk.assertions import Template

from app import build
from itinerarywatch_infra import checker_searches
from itinerarywatch_infra.app_stack import (
    CELEBRITY_MAX_REQUESTS,
    CELEBRITY_READ_SECONDS,
    CHECKER_HEADROOM_SECONDS,
    CHECKER_MANIFEST,
    CHECKER_MAX_SEARCHES,
    CHECKER_READ_SECONDS,
    CHECKER_RESERVED_CONCURRENCY,
    CHECKER_SEARCH_LIMITS,
    CHECKER_STORE_SECONDS_PER_SEARCH,
    CHECKER_TABLE_ACTIONS,
    CHECKER_TIMEOUT_SECONDS,
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    GITHUB_MATRIX_MAX_JOBS,
    HISTORY_HEADROOM_SECONDS,
    HISTORY_READ_SECONDS_PER_SEARCH,
    HISTORY_TIMEOUT_SECONDS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    NORWEGIAN_READ_DEADLINE_SECONDS,
    READER_REQUEST_TIMEOUT_SECONDS,
    REQUEST_WINDOWS,
    check_search_count,
)
from itinerarywatch_infra.config import (
    CHECKER_SCHEDULE_SPACING_MINUTES,
    DEFAULT_CHECKER_SEARCHES,
    MINUTES_A_DAY,
)

if TYPE_CHECKING:
    from collections.abc import Mapping
    from pathlib import Path

CRATES = CHECKER_MANIFEST.parent.parent
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-checker"
EXECUTION_ROLE = "itinerarywatch-checker-execution"
SCHEDULE_PREFIX = "itinerarywatch-checker-daily-"
SCHEDULE_ROLE = "itinerarywatch-checker-schedule"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
DATA_TABLE = "itinerarywatch-data"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)
# Terry's Norwegian search for the same trip (docs/epics/v0.5.md).
NORWEGIAN_TERRY = (
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028"
    "&durations=15,9-14&sort=duration_desc"
)
# The checker's timeout: Lambda's longest, whatever the searches configured.
TIMEOUT_SECONDS = 900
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


def _schedule(template: Template, index: int = 0) -> dict[str, Any]:
    return _named(template, "AWS::Scheduler::Schedule", "Name", f"{SCHEDULE_PREFIX}{index}")[1]


def _schedules(template: Template) -> list[dict[str, Any]]:
    """Every checker schedule, by the index its name ends with; the notifier's is not one."""
    found = [
        resource["Properties"]
        for resource in template.find_resources("AWS::Scheduler::Schedule").values()
        if resource["Properties"]["Name"].startswith(SCHEDULE_PREFIX)
    ]
    return sorted(found, key=lambda schedule: int(schedule["Name"].removeprefix(SCHEDULE_PREFIX)))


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


# The most searches.


def test_each_limit_on_the_searches_is_what_it_says() -> None:
    """96 schedules 15 minutes apart in a day, 29 history reads in 900 s, 256 matrix jobs."""
    assert list(CHECKER_SEARCH_LIMITS.values()) == [96, 29, 256]
    schedules, history, matrix = CHECKER_SEARCH_LIMITS.values()
    assert schedules == MINUTES_A_DAY // CHECKER_SCHEDULE_SPACING_MINUTES
    assert history == (
        (LAMBDA_MAX_TIMEOUT_SECONDS - HISTORY_HEADROOM_SECONDS) // HISTORY_READ_SECONDS_PER_SEARCH
    )
    assert matrix == GITHUB_MATRIX_MAX_JOBS
    # The history function's timeout covers the most, within Lambda's longest.
    assert history * HISTORY_READ_SECONDS_PER_SEARCH + HISTORY_HEADROOM_SECONDS <= (
        LAMBDA_MAX_TIMEOUT_SECONDS
    )
    assert (history + 1) * HISTORY_READ_SECONDS_PER_SEARCH + HISTORY_HEADROOM_SECONDS > (
        LAMBDA_MAX_TIMEOUT_SECONDS
    )


def test_the_most_searches_is_the_smallest_limit_the_history_functions() -> None:
    """29: the history function's reads bind first."""
    assert CHECKER_MAX_SEARCHES == min(CHECKER_SEARCH_LIMITS.values()) == 29  # noqa: PLR2004
    assert HISTORY_TIMEOUT_SECONDS == 900  # noqa: PLR2004 - 29 x 30 s + 30 s.
    check_search_count(CHECKER_MAX_SEARCHES)
    with pytest.raises(ValueError, match="at most 29 MAY be listed"):
        check_search_count(CHECKER_MAX_SEARCHES + 1)


@pytest.mark.parametrize(("what", "most"), list(CHECKER_SEARCH_LIMITS.items()))
def test_each_limit_refuses_one_search_more(what: str, most: int) -> None:
    """Each limit, on its own, refuses one search past it and names itself."""
    check_search_count(most, {what: most})
    with pytest.raises(ValueError, match=f"more than {re.escape(what)} allow; at most {most} MAY"):
        check_search_count(most + 1, {what: most})


# The function.


def test_the_function_is_a_rust_function_on_arm64_with_one_invocation_at_a_time() -> None:
    """The checker runs on `provided.al2023` on arm64, by its fixed name, one at a time (D66)."""
    _, function = _function(_template())
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert function["ReservedConcurrentExecutions"] == 1
    assert CHECKER_RESERVED_CONCURRENCY == 1
    assert PROJECT_TAG in function["Tags"]


def test_the_function_is_told_the_searches_and_the_table_and_nothing_else() -> None:
    """Its environment holds the searches as a JSON list and the data table's name, and no more."""
    _, function = _function(_template())
    variables = function["Environment"]["Variables"]
    assert sorted(variables) == ["ITINERARYWATCH_SEARCHES", "ITINERARYWATCH_TABLE"]
    assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == [TERRY, NORWEGIAN_TERRY]
    # Terry's Celebrity search keeps index 0, and his Norwegian search follows it.
    assert list(DEFAULT_CHECKER_SEARCHES) == [TERRY, NORWEGIAN_TERRY]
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


# The schedules.


def test_each_search_has_its_schedule_fifteen_minutes_after_the_one_before() -> None:
    """Terry's two searches: 10:00 and 10:15 UTC, each with its index as its whole input."""
    template = _template()
    function_id, _ = _function(template)
    role_id, _ = _role(template, SCHEDULE_ROLE)
    schedules = _schedules(template)
    assert [schedule["Name"] for schedule in schedules] == [
        "itinerarywatch-checker-daily-0",
        "itinerarywatch-checker-daily-1",
    ]
    assert [schedule["ScheduleExpression"] for schedule in schedules] == [
        "cron(0 10 * * ? *)",
        "cron(15 10 * * ? *)",
    ]
    for index, schedule in enumerate(schedules):
        assert schedule["ScheduleExpressionTimezone"] == "UTC"
        assert schedule["FlexibleTimeWindow"] == {"Mode": "OFF"}
        assert schedule["State"] == "ENABLED"
        assert schedule["Target"] == {
            "Arn": {"Fn::GetAtt": [function_id, "Arn"]},
            "RoleArn": {"Fn::GetAtt": [role_id, "Arn"]},
            "Input": f'{{"search":{index}}}',
            "RetryPolicy": {"MaximumRetryAttempts": 0},
        }
        assert json.loads(schedule["Target"]["Input"]) == {"search": index}
        assert "GroupName" not in schedule


def test_the_spacing_is_no_shorter_than_the_checkers_timeout() -> None:
    """With one invocation at a time, a schedule MUST NOT start while the one before can run."""
    assert CHECKER_SCHEDULE_SPACING_MINUTES * 60 >= CHECKER_TIMEOUT_SECONDS
    assert CHECKER_SCHEDULE_SPACING_MINUTES == 15  # noqa: PLR2004 - 900 s.


def _minutes(expression: str) -> int:
    match = re.fullmatch(r"cron\((\d+) (\d+) \* \* \? \*\)", expression)
    assert match is not None, expression
    return int(match.group(2)) * 60 + int(match.group(1))


# The latest first time with the most searches: their 29 slots and the notifier's after them end
# before 24:00 UTC (D101).
LATEST_WITH_MOST = MINUTES_A_DAY - 1 - CHECKER_MAX_SEARCHES * CHECKER_SCHEDULE_SPACING_MINUTES


@pytest.mark.parametrize("time", ["10:00", "00:00", "16:44"])
def test_the_most_searches_are_each_fifteen_minutes_apart_in_one_day(time: str) -> None:
    """29 schedules, each 15 minutes after the one before, all in one UTC day, none twice."""
    assert divmod(LATEST_WITH_MOST, 60) == (16, 44)
    searches = [_search(n) for n in range(1, CHECKER_MAX_SEARCHES + 1)]
    template = _template({"checkerSearches": searches, "checkerScheduleTime": time})
    schedules = _schedules(template)
    assert len(schedules) == CHECKER_MAX_SEARCHES
    minutes = [_minutes(schedule["ScheduleExpression"]) for schedule in schedules]
    hour, minute = (int(part) for part in time.split(":"))
    assert minutes[0] == hour * 60 + minute
    for before, after in itertools.pairwise(minutes):
        assert after - before == CHECKER_SCHEDULE_SPACING_MINUTES
        assert 0 <= after < MINUTES_A_DAY
    assert len(set(minutes)) == len(minutes)
    inputs = [json.loads(schedule["Target"]["Input"]) for schedule in schedules]
    assert inputs == [{"search": index} for index in range(CHECKER_MAX_SEARCHES)]


@pytest.mark.parametrize(
    ("time", "searches"),
    [
        ("16:45", CHECKER_MAX_SEARCHES),
        ("23:30", 2),
        ("23:59", 2),
        ("23:45", 1),
        ("23:31", 3),
    ],
)
def test_synthesis_refuses_a_time_whose_slots_reach_the_next_day(time: str, searches: int) -> None:
    """No search's schedule or the notifier's MAY wrap past midnight into the next day (D101)."""
    urls = [_search(n) for n in range(1, searches + 1)]
    context = {"checkerSearches": urls, "checkerScheduleTime": time}
    with pytest.raises(ValueError, match=r"checkerScheduleTime is not valid: .* past 24:00 UTC"):
        build({"aws:cdk:bundling-stacks": [], **context})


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
    """The function, the log group, each schedule and both roles start with `itinerarywatch-`."""
    template = _template()
    names = [
        _function(template)[1]["FunctionName"],
        LOG_GROUP.removeprefix("/aws/lambda/"),
        *[schedule["Name"] for schedule in _schedules(template)],
        _role(template, EXECUTION_ROLE)[1]["RoleName"],
        _role(template, SCHEDULE_ROLE)[1]["RoleName"],
    ]
    assert len(names) == 6  # noqa: PLR2004 - Two schedules, for Terry's two searches.
    assert all(name.startswith("itinerarywatch-") for name in names)


def test_one_schedule_role_serves_every_schedule() -> None:
    """The schedules share one role, which carries the boundary, as every role does (D47)."""
    template = _template()
    role_id, role = _role(template, SCHEDULE_ROLE)
    roles = {json.dumps(schedule["Target"]["RoleArn"]) for schedule in _schedules(template)}
    assert roles == {json.dumps({"Fn::GetAtt": [role_id, "Arn"]})}
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    for resource in template.find_resources("AWS::IAM::Role").values():
        assert _resolved(resource["Properties"]["PermissionsBoundary"]) == BOUNDARY_ARN


# The context.


@pytest.mark.parametrize(
    ("time", "expression"),
    [
        ("06:30", "cron(30 6 * * ? *)"),
        ("00:00", "cron(0 0 * * ? *)"),
        ("23:29", "cron(29 23 * * ? *)"),
    ],
)
def test_the_schedule_time_comes_from_context(time: str, expression: str) -> None:
    """`checkerScheduleTime` sets the first search's UTC time of day, as `HH:MM`."""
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
    """`checkerSearches` lists the searches, in order; the timeout does not change with them."""
    template = _template({"checkerSearches": searches})
    _, function = _function(template)
    variables = function["Environment"]["Variables"]
    assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == [_search(7), TERRY]
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert len(_schedules(template)) == 2  # noqa: PLR2004 - One a search.


def test_a_norwegian_search_is_accepted_alone_or_first() -> None:
    """A Norwegian search the adapter accepts is configured, in any place in the list."""
    for searches in ([NORWEGIAN_TERRY], [NORWEGIAN_TERRY, TERRY]):
        _, function = _function(_template({"checkerSearches": searches}))
        variables = function["Environment"]["Variables"]
        assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == searches


def test_the_most_searches_fit() -> None:
    """29 searches synthesize, each with its schedule, and the timeout stays 900 s."""
    template = _template(
        {"checkerSearches": [_search(n) for n in range(1, CHECKER_MAX_SEARCHES + 1)]}
    )
    _, function = _function(template)
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert len(_schedules(template)) == CHECKER_MAX_SEARCHES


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
            {"checkerSearches": [TERRY, NORWEGIAN_TERRY, NORWEGIAN_TERRY + "&utm_source=mail"]},
            "search 3 is the same search as search 2",
        ),
        (
            {"checkerSearches": [TERRY, NORWEGIAN_TERRY.replace("15,9-14", "10")]},
            "search 2: .*duration",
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
        (
            {"checkerSearches": [_search(n) for n in range(1, CHECKER_MAX_SEARCHES + 2)]},
            "30 searches are more than the history function's reads .* at most 29 MAY be listed",
        ),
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
    assert len(long) <= CHECKER_MAX_SEARCHES
    with pytest.raises(ValueError, match="past Lambda's 4096"):
        build({"aws:cdk:bundling-stacks": [], "checkerSearches": long})


# The searches check-run.yml invokes the checker for.


def test_check_run_reads_the_searches_synthesis_reads() -> None:
    """With cdk.json as committed, the searches are the defaults, Terry's two, in order."""
    assert checker_searches.configured_searches() == DEFAULT_CHECKER_SEARCHES
    settings = json.loads(checker_searches.CDK_JSON.read_text(encoding="utf-8"))
    assert "checkerSearches" not in settings["context"], "cdk.json overrides no search"


def test_check_run_reads_cdk_jsons_override_and_refuses_what_synthesis_refuses(
    tmp_path: Path,
) -> None:
    """A `checkerSearches` in cdk.json's context is read, and too many are refused."""
    cdk_json = tmp_path / "cdk.json"
    cdk_json.write_text(json.dumps({"context": {"checkerSearches": [_search(7), TERRY]}}))
    assert checker_searches.configured_searches(cdk_json) == (_search(7), TERRY)
    too_many = [_search(n) for n in range(1, CHECKER_MAX_SEARCHES + 2)]
    cdk_json.write_text(json.dumps({"context": {"checkerSearches": too_many}}))
    with pytest.raises(ValueError, match="at most 29 MAY be listed"):
        checker_searches.configured_searches(cdk_json)


def test_check_run_prints_the_indexes_as_json(capsys: pytest.CaptureFixture[str]) -> None:
    """The module prints `[0, 1]` for Terry's two searches, and exits 0."""
    assert checker_searches.main() == 0
    assert json.loads(capsys.readouterr().out) == [0, 1]
