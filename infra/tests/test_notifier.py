"""Tests of the notifier, its schedule and SES's identity in the application stack (E0.6-T03-S01).

They also pin `summary-run.yml`'s own rules, beside the ones `test_rehearsal_and_history.py` holds
every workflow that assumes the history role to.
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
    CHECKER_MAX_SEARCHES,
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    NOTIFIER_ALERT_CALLS_PER_SEARCH,
    NOTIFIER_CLAIM_CALLS,
    NOTIFIER_HEADROOM_SECONDS,
    NOTIFIER_MANIFEST,
    NOTIFIER_OWNER_CALLS,
    NOTIFIER_OWNER_DAY_CALLS,
    NOTIFIER_READS_PER_WATCH_SEARCH,
    NOTIFIER_RESERVED_CONCURRENCY,
    NOTIFIER_RESULT_CALLS,
    NOTIFIER_SEARCHES_PER_WATCH,
    NOTIFIER_TABLE_ACTIONS,
    NOTIFIER_TIMEOUT_SECONDS,
    NOTIFIER_WATCHES_CALLS,
    check_environment_size,
)
from itinerarywatch_infra.config import (
    CHECKER_SCHEDULE_SPACING_MINUTES,
    DEFAULT_EMAIL_DOMAIN,
    DEFAULT_EMAIL_SENDER,
    MINUTES_A_DAY,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

CRATES = NOTIFIER_MANIFEST.parent.parent
WORKFLOWS = CRATES.parent / ".github" / "workflows"
ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/itinerarywatch-boundary"
FUNCTION = "itinerarywatch-notifier"
EXECUTION_ROLE = "itinerarywatch-notifier-execution"
SCHEDULE = "itinerarywatch-notifier-daily"
SCHEDULE_ROLE = "itinerarywatch-notifier-schedule"
LOG_GROUP = f"/aws/lambda/{FUNCTION}"
DATA_TABLE = "itinerarywatch-data"
REHEARSAL_TABLE = "itinerarywatch-rehearsal"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
TERRY = (
    "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~"
    "2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD"
)
NORWEGIAN_TERRY = (
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028"
    "&durations=15,9-14&sort=duration_desc"
)
TIMEOUT_SECONDS = 900
MEMORY_MIB = 256
RETENTION_DAYS = 30
DKIM_RECORDS = 3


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


def _function(template: Template, name: str = FUNCTION) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::Lambda::Function", "FunctionName", name)


def _role(template: Template, name: str) -> tuple[str, dict[str, Any]]:
    return _named(template, "AWS::IAM::Role", "RoleName", name)


def _schedule(template: Template) -> dict[str, Any]:
    return _named(template, "AWS::Scheduler::Schedule", "Name", SCHEDULE)[1]


def _identity(template: Template) -> tuple[str, dict[str, Any]]:
    identities = template.find_resources("AWS::SES::EmailIdentity")
    assert len(identities) == 1
    ((logical_id, resource),) = identities.items()
    return logical_id, resource["Properties"]


def _table_id(template: Template, name: str) -> str:
    return _named(template, "AWS::DynamoDB::Table", "TableName", name)[0]


def _resolved(value: object) -> str:
    # An ARN is a join of pseudo parameters, the account and, for the identity's, its `Ref`; this
    # renders it as CloudFormation resolves it, with the identity's `Ref` as its name.
    if isinstance(value, str):
        return value
    assert isinstance(value, dict)
    if "Ref" in value:
        pseudo = {"AWS::Partition": "aws", "AWS::AccountId": ACCOUNT}
        return pseudo.get(value["Ref"], f"<{value['Ref']}>")
    separator, parts = value["Fn::Join"]
    return str(separator).join(_resolved(part) for part in parts)


def _crate_constant(crate_file: str, pattern: str) -> int:
    match = re.search(pattern, (CRATES / crate_file).read_text(encoding="utf-8"))
    assert match is not None, f"{crate_file} no longer matches {pattern}"
    return int(match.group(1))


def _minutes(expression: str) -> int:
    match = re.fullmatch(r"cron\((\d+) (\d+) \* \* \? \*\)", expression)
    assert match is not None, expression
    return int(match.group(2)) * 60 + int(match.group(1))


# The crate.


def test_the_notifier_crate_is_a_workspace_member_with_its_binary() -> None:
    """The function is built from `crates/notifier-lambda`, whose binary is `notifier-lambda`."""
    assert NOTIFIER_MANIFEST.is_file()
    workspace = tomllib.loads((CRATES / "Cargo.toml").read_text(encoding="utf-8"))
    assert "notifier-lambda" in workspace["workspace"]["members"]
    manifest = tomllib.loads(NOTIFIER_MANIFEST.read_text(encoding="utf-8"))
    assert manifest["package"]["name"] == "notifier-lambda"
    assert manifest["lints"] == {"workspace": True}
    assert (NOTIFIER_MANIFEST.parent / "src" / "main.rs").is_file()


def test_the_crate_reads_the_variables_the_stack_sets() -> None:
    """The sender's variable is the notifier's; the table's is the checker's.

    Since E0.7-T02-S02 the notifier reads the day's searches from the watches, not the searches'
    variable, which the stack still sets for the checker (D110).
    """
    notifier = (CRATES / "notifier-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert 'pub const SENDER_VARIABLE: &str = "ITINERARYWATCH_SENDER";' in notifier
    main = (CRATES / "notifier-lambda" / "src" / "main.rs").read_text(encoding="utf-8")
    assert "table_config(variable)" in main
    checker = (CRATES / "checker-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert 'pub const SEARCHES_VARIABLE: &str = "ITINERARYWATCH_SEARCHES";' in checker
    assert 'pub const TABLE_VARIABLE: &str = "ITINERARYWATCH_TABLE";' in checker


def test_the_notifier_calls_only_the_actions_its_role_allows() -> None:
    """GetItem, Query and PutItem: no path the notifier runs deletes or scans an item.

    The notifier reads the history (`check`, `changes`, `version`) and uses `WatchStore`'s methods.
    `store::DynamoStore`'s `WatchStore` implementation and its `claim` and `record` call only
    `get_item`, `query_all` and `put_item`; the history's reads call `get_item` and `query_all`.
    """
    source = (CRATES / "store" / "src" / "lib.rs").read_text(encoding="utf-8")
    watch_store = source.split("impl WatchStore for DynamoStore {")[1].split("\n}\n")[0]
    claim_and_record = source.split("    fn claim<T: DayItem>")[1].split("    /// Runs one of")[0]
    for part in (watch_store, claim_and_record):
        assert "self.get_item(" in part or "self.put_item(" in part
        for call in ("delete_item", "scan()", "delete_every_item", "update_item"):
            assert call not in part, call
    calls = re.findall(r"self\s*\.\s*(get_item|query_all|put_item|delete_item)\(", watch_store)
    assert set(calls) == {"get_item", "query_all", "put_item"}
    for path in (CRATES / "notifier-lambda" / "src").glob("*.rs"):
        text = path.read_text(encoding="utf-8")
        for call in ("delete_every_item", "put_check_if_absent", ".put(&", "record_check(&mut"):
            if path.name != "tests.rs":
                assert call not in text, (path.name, call)
    assert NOTIFIER_TABLE_ACTIONS == ("dynamodb:GetItem", "dynamodb:PutItem", "dynamodb:Query")
    query = "    fn query_all(&self"
    assert ".query()" in source.split(query)[1].split("    fn put_item(")[0]


# The timeout.


def test_the_calls_are_bounded_by_the_checkers_constants() -> None:
    """Each DynamoDB and SES call is bounded at 15 s with its retries, the checker's constant."""
    call = r"pub const DYNAMODB_CALL_TIMEOUT: Duration = Duration::from_secs\((\d+)\);"
    assert _crate_constant("checker-lambda/src/lib.rs", call) == DYNAMODB_CALL_TIMEOUT_SECONDS
    ses = (CRATES / "notifier-lambda" / "src" / "ses.rs").read_text(encoding="utf-8")
    assert ".operation_timeout(DYNAMODB_CALL_TIMEOUT)" in ses
    assert "with_max_attempts(DYNAMODB_MAX_ATTEMPTS)" in ses


def test_the_timeout_is_lambdas_longest_and_holds_terrys_instances_fixed_calls() -> None:
    """900 s; Terry's 23 calls before sends and version reads take 375 s at their bound, or less."""
    assert NOTIFIER_TIMEOUT_SECONDS == LAMBDA_MAX_TIMEOUT_SECONDS == TIMEOUT_SECONDS
    searches, watches = 2, 1
    fixed = (
        NOTIFIER_OWNER_CALLS
        + NOTIFIER_WATCHES_CALLS
        + searches * NOTIFIER_ALERT_CALLS_PER_SEARCH
        + NOTIFIER_OWNER_DAY_CALLS
        + watches
        * (
            NOTIFIER_SEARCHES_PER_WATCH * NOTIFIER_READS_PER_WATCH_SEARCH
            + NOTIFIER_CLAIM_CALLS
            + NOTIFIER_RESULT_CALLS
        )
    )
    assert fixed == 23  # noqa: PLR2004 - The sum the comment states.
    used = fixed * DYNAMODB_CALL_TIMEOUT_SECONDS + NOTIFIER_HEADROOM_SECONDS
    assert used == 375  # noqa: PLR2004 - The sum the comment states.
    assert (NOTIFIER_TIMEOUT_SECONDS - used) // DYNAMODB_CALL_TIMEOUT_SECONDS == 35  # noqa: PLR2004
    # A watch holds at most one search a line, and there are two lines (D2).
    lines = (CRATES / "report" / "src" / "lib.rs").read_text(encoding="utf-8")
    enum = lines.split("pub enum CruiseLine {")[1].split("}")[0]
    variants = [line for line in enum.splitlines() if re.match(r"\s+[A-Z]\w*,", line)]
    assert len(variants) == NOTIFIER_SEARCHES_PER_WATCH


# The function.


def test_the_function_is_a_rust_function_on_arm64_with_one_invocation_at_a_time() -> None:
    """The notifier runs on `provided.al2023` on arm64, by its fixed name, one at a time."""
    _, function = _function(_template())
    assert function["Runtime"] == "provided.al2023"
    assert function["Architectures"] == ["arm64"]
    assert function["Handler"] == "bootstrap"
    assert function["Timeout"] == TIMEOUT_SECONDS
    assert function["MemorySize"] == MEMORY_MIB
    assert function["ReservedConcurrentExecutions"] == 1
    assert NOTIFIER_RESERVED_CONCURRENCY == 1
    assert PROJECT_TAG in function["Tags"]


def test_the_function_is_told_the_checkers_searches_and_table_and_the_sender() -> None:
    """Its environment is the checker's two variables, exactly, and the sender: nothing else."""
    template = _template()
    _, function = _function(template)
    _, checker = _function(template, "itinerarywatch-checker")
    variables = function["Environment"]["Variables"]
    assert sorted(variables) == [
        "ITINERARYWATCH_SEARCHES",
        "ITINERARYWATCH_SENDER",
        "ITINERARYWATCH_TABLE",
    ]
    for name, value in checker["Environment"]["Variables"].items():
        assert variables[name] == value
    assert json.loads(variables["ITINERARYWATCH_SEARCHES"]) == [TERRY, NORWEGIAN_TERRY]
    assert variables["ITINERARYWATCH_TABLE"] == DATA_TABLE
    assert variables["ITINERARYWATCH_SENDER"] == "summaries@itinerarywatch.com"
    assert DEFAULT_EMAIL_SENDER == "summaries@itinerarywatch.com"


def test_an_asynchronous_invocation_is_never_retried() -> None:
    """The schedule invokes asynchronously; Lambda's own two retries are turned off."""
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
    """Its role is the notifier's execution role, and its log group the one made beside it."""
    template = _template()
    _, function = _function(template)
    role_id, _ = _role(template, EXECUTION_ROLE)
    log_group_id, log_group = _named(template, "AWS::Logs::LogGroup", "LogGroupName", LOG_GROUP)
    assert function["Role"] == {"Fn::GetAtt": [role_id, "Arn"]}
    assert function["LoggingConfig"] == {"LogGroup": {"Ref": log_group_id}}
    assert log_group["RetentionInDays"] == RETENTION_DAYS
    assert PROJECT_TAG in log_group["Tags"]


def test_the_execution_role_holds_exactly_the_tables_calls_the_send_and_its_logs() -> None:
    """Three inline policies: three calls on both tables, SendEmail from the sender, its logs."""
    template = _template()
    _, role = _role(template, EXECUTION_ROLE)
    identity_id, _ = _identity(template)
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
    assert sorted(policies) == ["ReadWriteWatches", "SendFromTheSender", "WriteOwnLogs"]
    assert policies["ReadWriteWatches"]["Statement"] == [
        {
            "Action": ["dynamodb:GetItem", "dynamodb:PutItem", "dynamodb:Query"],
            "Effect": "Allow",
            "Resource": [
                {"Fn::GetAtt": [_table_id(template, DATA_TABLE), "Arn"]},
                {"Fn::GetAtt": [_table_id(template, REHEARSAL_TABLE), "Arn"]},
            ],
        },
    ]
    (send,) = policies["SendFromTheSender"]["Statement"]
    assert sorted(send) == ["Action", "Condition", "Effect", "Resource"]
    assert (send["Action"], send["Effect"]) == ("ses:SendEmail", "Allow")
    assert send["Condition"] == {
        "StringEquals": {"ses:FromAddress": "summaries@itinerarywatch.com"},
    }
    assert [_resolved(resource) for resource in send["Resource"]] == [
        f"arn:aws:ses:us-east-2:{ACCOUNT}:identity/<{identity_id}>",
        f"arn:aws:ses:us-east-2:{ACCOUNT}:identity/*@*",
    ]
    assert policies["WriteOwnLogs"]["Statement"] == [
        {
            "Action": ["logs:CreateLogStream", "logs:PutLogEvents"],
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [log_group_id, "Arn"]},
        },
    ]
    template.resource_count_is("AWS::IAM::Policy", 0)


@pytest.mark.parametrize("name", [EXECUTION_ROLE, SCHEDULE_ROLE])
def test_both_roles_carry_the_boundary_and_the_tag(name: str) -> None:
    """Each role the notifier adds carries `itinerarywatch-boundary` (D47) and the tag (D46)."""
    _, role = _role(_template(), name)
    assert _resolved(role["PermissionsBoundary"]) == BOUNDARY_ARN
    assert PROJECT_TAG in role["Tags"]


def test_every_name_the_notifier_sets_has_the_project_prefix() -> None:
    """The function, its log group, its schedule and both roles start with `itinerarywatch-`."""
    template = _template()
    names = [
        _function(template)[1]["FunctionName"],
        LOG_GROUP.removeprefix("/aws/lambda/"),
        _schedule(template)["Name"],
        _role(template, EXECUTION_ROLE)[1]["RoleName"],
        _role(template, SCHEDULE_ROLE)[1]["RoleName"],
    ]
    assert all(name.startswith("itinerarywatch-") for name in names)


def test_the_notifiers_environment_is_checked_with_the_sender() -> None:
    """Searches that fit the checker's 4 KB of variables but not the notifier's stop synthesis."""

    def checker_size(url: str) -> int:
        searches = json.dumps([url], separators=(",", ":"))
        return (
            len("ITINERARYWATCH_SEARCHES")
            + len(searches)
            + len("ITINERARYWATCH_TABLE")
            + len(DATA_TABLE)
        )

    base = _search(7) + "|ship:"
    url = base + "A" * (4096 - checker_size(base))
    assert checker_size(url) == 4096  # noqa: PLR2004 - Lambda's limit, exactly.
    # The checker's own variables fit, exactly.
    check_environment_size(
        {
            "ITINERARYWATCH_SEARCHES": json.dumps([url], separators=(",", ":")),
            "ITINERARYWATCH_TABLE": DATA_TABLE,
        },
    )
    with pytest.raises(ValueError, match="past Lambda's 4096"):
        build({"aws:cdk:bundling-stacks": [], "checkerSearches": [url]})


# The schedule.


def test_the_schedule_runs_the_notifier_after_the_last_search_with_no_retry() -> None:
    """10:30 UTC with Terry's two searches, `{}`, no retry, no flexible window, default group."""
    template = _template()
    function_id, _ = _function(template)
    role_id, _ = _role(template, SCHEDULE_ROLE)
    schedule = _schedule(template)
    assert schedule["ScheduleExpression"] == "cron(30 10 * * ? *)"
    assert schedule["ScheduleExpressionTimezone"] == "UTC"
    assert schedule["FlexibleTimeWindow"] == {"Mode": "OFF"}
    assert schedule["State"] == "ENABLED"
    assert schedule["Target"] == {
        "Arn": {"Fn::GetAtt": [function_id, "Arn"]},
        "RoleArn": {"Fn::GetAtt": [role_id, "Arn"]},
        "Input": "{}",
        "RetryPolicy": {"MaximumRetryAttempts": 0},
    }
    assert json.loads(schedule["Target"]["Input"]) == {}
    assert "GroupName" not in schedule


@pytest.mark.parametrize(
    ("time", "searches", "expression"),
    [
        ("10:00", 1, "cron(15 10 * * ? *)"),
        ("10:00", 3, "cron(45 10 * * ? *)"),
        ("06:30", 2, "cron(0 7 * * ? *)"),
        ("23:14", 2, "cron(44 23 * * ? *)"),
        ("23:29", 2, "cron(59 23 * * ? *)"),
        ("23:44", 1, "cron(59 23 * * ? *)"),
        ("00:00", CHECKER_MAX_SEARCHES, "cron(15 7 * * ? *)"),
    ],
)
def test_the_schedule_follows_the_checkers_time_and_searches(
    time: str,
    searches: int,
    expression: str,
) -> None:
    """The checker's time plus 15 minutes a search, in the same UTC day as every search's."""
    urls = [_search(n) for n in range(1, searches + 1)]
    template = _template({"checkerSearches": urls, "checkerScheduleTime": time})
    schedule = _schedule(template)
    assert schedule["ScheduleExpression"] == expression
    # It is one spacing after the last checker schedule, and none of theirs.
    checker = [
        _minutes(resource["Properties"]["ScheduleExpression"])
        for resource in template.find_resources("AWS::Scheduler::Schedule").values()
        if resource["Properties"]["Name"] != SCHEDULE
    ]
    assert len(checker) == searches
    hour, minute = (int(part) for part in time.split(":"))
    last = hour * 60 + minute + (searches - 1) * CHECKER_SCHEDULE_SPACING_MINUTES
    notifier = _minutes(expression)
    assert last in checker
    assert notifier - last == CHECKER_SCHEDULE_SPACING_MINUTES
    assert notifier < MINUTES_A_DAY
    assert notifier not in checker


@pytest.mark.parametrize(
    ("time", "searches"),
    [("23:30", 2), ("23:45", 1), ("23:59", 1), ("16:45", CHECKER_MAX_SEARCHES)],
)
def test_a_notifier_slot_past_midnight_is_refused(time: str, searches: int) -> None:
    """At 24:00 UTC or later the notifier would decide the next day before its checks (D101)."""
    urls = [_search(n) for n in range(1, searches + 1)]
    with pytest.raises(ValueError, match=r"checkerScheduleTime is not valid: .*MUST be"):
        _template({"checkerSearches": urls, "checkerScheduleTime": time})


def test_the_schedule_role_may_only_invoke_the_notifier() -> None:
    """Only EventBridge Scheduler in this account assumes it; it MAY invoke the notifier only."""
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
    assert [policy["PolicyName"] for policy in role["Policies"]] == ["InvokeNotifier"]
    assert role["Policies"][0]["PolicyDocument"]["Statement"] == [
        {
            "Action": "lambda:InvokeFunction",
            "Effect": "Allow",
            "Resource": {"Fn::GetAtt": [function_id, "Arn"]},
        },
    ]


# SES's identity.


def test_the_identity_is_the_domain_with_easy_dkim_and_the_tag() -> None:
    """`itinerarywatch.com`, RSA 2048 Easy DKIM, the project tag on it, no MAIL FROM, no set."""
    template = _template()
    _, identity = _identity(template)
    assert identity == {
        "EmailIdentity": "itinerarywatch.com",
        "DkimSigningAttributes": {"NextSigningKeyLength": "RSA_2048_BIT"},
        "Tags": [PROJECT_TAG],
    }
    assert DEFAULT_EMAIL_DOMAIN == "itinerarywatch.com"
    template.resource_count_is("AWS::SES::ConfigurationSet", 0)
    template.resource_count_is("AWS::SES::EmailIdentity", 1)


def test_the_three_dkim_records_are_the_stacks_outputs() -> None:
    """Six outputs, each record's name and value, from the identity's attributes, and no other."""
    template = _template()
    identity_id, _ = _identity(template)
    outputs = template.to_json()["Outputs"]
    expected = {}
    for number in range(1, DKIM_RECORDS + 1):
        expected[f"DkimRecord{number}Name"] = f"DkimDNSTokenName{number}"
        expected[f"DkimRecord{number}Value"] = f"DkimDNSTokenValue{number}"
    assert sorted(outputs) == sorted(expected)
    for output, attribute in expected.items():
        assert outputs[output]["Value"] == {"Fn::GetAtt": [identity_id, attribute]}
        assert outputs[output]["Description"].startswith("The ")
        assert "itinerarywatch.com" in outputs[output]["Description"]


def test_a_self_hosters_domain_and_sender_reach_the_identity_the_role_and_the_function() -> None:
    """`emailDomain` and `emailSender` set the identity, the From condition and the variable."""
    template = _template(
        {"emailDomain": "mail.example.com", "emailSender": "news@mail.example.com"}
    )
    _, identity = _identity(template)
    assert identity["EmailIdentity"] == "mail.example.com"
    _, role = _role(template, EXECUTION_ROLE)
    policies = {policy["PolicyName"]: policy["PolicyDocument"] for policy in role["Policies"]}
    condition = policies["SendFromTheSender"]["Statement"][0]["Condition"]
    assert condition == {"StringEquals": {"ses:FromAddress": "news@mail.example.com"}}
    _, function = _function(template)
    assert function["Environment"]["Variables"]["ITINERARYWATCH_SENDER"] == (
        "news@mail.example.com"
    )


@pytest.mark.parametrize(
    ("context", "words"),
    [
        ({"emailSender": "summaries@example.com"}, "emailSender .* is not at itinerarywatch.com"),
        (
            {"emailDomain": "example.com", "emailSender": "summaries@sub.example.com"},
            "emailSender .* is not at",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "summaries@EXAMPLE.COM"},
            "emailSender .* is not at",
        ),
        ({"emailSender": "summaries"}, "emailSender .* not a plain lowercase email address"),
        (
            {"emailDomain": "example.com", "emailSender": "@example.com"},
            "emailSender .* not a plain lowercase",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "a b@example.com"},
            "emailSender .* not a plain lowercase",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "a..b@example.com"},
            "emailSender .* not a plain lowercase",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "Summaries@example.com"},
            "emailSender .* not a plain lowercase",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "a@b@example.com"},
            "emailSender .* not a plain lowercase",
        ),
        (
            {"emailDomain": "example.com", "emailSender": "x" * 65 + "@example.com"},
            "emailSender .* not a plain",
        ),
        ({"emailDomain": "com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "Example.com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "example..com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "-example.com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "example.com."}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "example.123"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "exa mple.com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": "a" * 64 + ".com"}, "emailDomain .* not a lowercase domain name"),
        ({"emailDomain": ("a" * 60 + ".") * 5 + "com"}, "emailDomain .* not a lowercase domain"),
        ({"emailDomain": "mail.example.com"}, "emailSender .* is not at mail.example.com"),
        ({"emailDomain": 7}, "MUST be a string"),
    ],
)
def test_synthesis_refuses_a_bad_domain_or_a_sender_not_at_it(
    context: dict[str, object],
    words: str,
) -> None:
    """A malformed domain or address, or a sender at another domain, stops synthesis."""
    with pytest.raises((ValueError, TypeError), match=words):
        build({"aws:cdk:bundling-stacks": [], **context})


# The GitHub role.


def test_the_history_role_may_invoke_the_notifier() -> None:
    """`itinerarywatch-github-history` MAY invoke the notifier, for `summary-run.yml`."""
    template = _template()
    function_id, _ = _function(template)
    _, role = _role(template, "itinerarywatch-github-history")
    resources = role["Policies"][0]["PolicyDocument"]["Statement"][0]["Resource"]
    assert {"Fn::GetAtt": [function_id, "Arn"]} in resources


# summary-run.yml.


def _summary_run() -> str:
    return (WORKFLOWS / "summary-run.yml").read_text(encoding="utf-8")


def test_summary_run_offers_the_day_or_a_step_and_sends_exactly_those_payloads() -> None:
    """Its one input is a choice of `day` or 1 to 4, sent as `{}` or `{"rehearsal": n}`."""
    text = _summary_run()
    assert re.search(
        r"      run:\n(?:        .*\n)*?        type: choice\n        options:\n"
        r"          - day\n          - \"1\"\n          - \"2\"\n          - \"3\"\n"
        r"          - \"4\"\n",
        text,
    )
    assert "    inputs:\n      run:\n" in text
    assert "payload='{}'" in text
    assert 'payload="{\\"rehearsal\\": $RUN}"' in text
    assert '[[ "$RUN" =~ ^[1-4]$ ]]' in text
    assert '--payload "file://$RUNNER_TEMP/notifier-payload.json"' in text
    assert "NOTIFIER_FUNCTION: itinerarywatch-notifier\n" in text
    # The run is checked before any AWS step.
    assert text.index("Check the run") < text.index("aws-actions/configure-aws-credentials")


def test_summary_run_prints_no_answer_no_raw_json_and_no_errors_text() -> None:
    """No raw JSON block, no answer in the log, no function error's answer, no `error` text."""
    text = _summary_run()
    steps = text.split("\n    steps:\n")[1]
    assert "<details>" not in steps
    assert "The raw JSON" not in steps
    assert "stop-commands" not in steps
    assert "printf 'Notifier response" not in steps
    # The answer's file is read by the renderer and by `jq -e` alone, whose output is discarded.
    for line in steps.splitlines():
        if "notifier-response.json" in line or '"$response"' in line:
            assert (
                "aws lambda invoke" in line
                or line.strip().startswith('"$RUNNER_TEMP/notifier-response.json" >')
                or line.strip().startswith('response="$RUNNER_TEMP/notifier-response.json"')
                or "history_summary.py summary" in line
                or ("jq -e" in line and "> /dev/null" in line)
                or line.strip().startswith('\' "$response" > /dev/null')
            ), line
    assert 'cat "$response"' not in steps
    assert 'jq . "$response"' not in steps
    assert ".error |" not in steps
    assert "python3 -I scripts/history_summary.py summary " in text
    assert 'case "$function_error" in' in text
    assert "Handled|Unhandled) kind=" in text


def test_summary_run_fails_on_any_part_that_failed_after_writing_the_summary() -> None:
    """A watch, search or owner error, or a failed send, fails the job, after the summary."""
    text = _summary_run()
    verdict = text.index(
        'select(.outcome == "error" or .error != null or any(.sends[]; .ok == false))'
    )
    assert text.index('cat "$RUNNER_TEMP/summary.md" >> "$GITHUB_STEP_SUMMARY"') < verdict
    assert 'select(.decision == "error" or .error != null)' in text
    assert '.owner.outcome == "error" or .owner.outcome == "send_failed"' in text
    assert ".owner.error != null" in text
    assert "expected='.mode == \"day\" and .step == null'" in text
    assert 'expected=".mode == \\"rehearsal\\" and .step == $RUN"' in text
