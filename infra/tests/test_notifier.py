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

from itinerarywatch_infra.app_stack import (
    DYNAMODB_CALL_TIMEOUT_SECONDS,
    LAMBDA_MAX_TIMEOUT_SECONDS,
    NOTIFIER_ADMINS_CALLS,
    NOTIFIER_ADMINS_DAY_CALLS,
    NOTIFIER_ALERT_CALLS_PER_SEARCH,
    NOTIFIER_CLAIM_CALLS,
    NOTIFIER_HEADROOM_SECONDS,
    NOTIFIER_MANIFEST,
    NOTIFIER_READS_PER_WATCH_SEARCH,
    NOTIFIER_RESERVED_CONCURRENCY,
    NOTIFIER_RESULT_CALLS,
    NOTIFIER_SEARCHES_PER_WATCH,
    NOTIFIER_SETTINGS_CALLS,
    NOTIFIER_TABLE_ACTIONS,
    NOTIFIER_TIMEOUT_SECONDS,
    NOTIFIER_WATCHES_CALLS,
)
from itinerarywatch_infra.config import (
    CHECKS_BEFORE_BACKSTOP_MINUTES,
    KEY_WEB_ORIGIN,
    MINUTES_A_DAY,
    NOTIFIER_BACKSTOP_MINUTES,
    NOTIFIER_WEB_ORIGIN_VARIABLE,
)
from tests.instance import EMAIL_DOMAIN, EMAIL_SENDER, REGION, WEB_ORIGIN, build_with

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
TIMEOUT_SECONDS = 900
MEMORY_MIB = 256
RETENTION_DAYS = 30
DKIM_RECORDS = 3


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _template(settings: Mapping[str, object] | None = None) -> Template:
    # No asset is bundled, so that the tests build no Rust; `cdk synth` in CI builds it.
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

    Since E0.7-T02-S02 the notifier reads the day's searches from the watches, and since
    E0.7-T04-S01 no function is told the searches (D110).
    """
    notifier = (CRATES / "notifier-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert 'pub const SENDER_VARIABLE: &str = "ITINERARYWATCH_SENDER";' in notifier
    main = (CRATES / "notifier-lambda" / "src" / "main.rs").read_text(encoding="utf-8")
    assert "table_config(variable)" in main
    checker = (CRATES / "checker-lambda" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert "SEARCHES_VARIABLE" not in checker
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
    """900 s; Terry's 26 calls before sends and version reads take 420 s at their bound, or less.

    The watches are listed twice (D112): once for the day's searches, once to decide each watch.
    """
    assert NOTIFIER_TIMEOUT_SECONDS == LAMBDA_MAX_TIMEOUT_SECONDS == TIMEOUT_SECONDS
    searches, watches = 2, 1
    fixed = (
        NOTIFIER_SETTINGS_CALLS
        + NOTIFIER_ADMINS_CALLS
        + NOTIFIER_WATCHES_CALLS
        + searches * NOTIFIER_ALERT_CALLS_PER_SEARCH
        + NOTIFIER_ADMINS_DAY_CALLS
        + watches
        * (
            NOTIFIER_SEARCHES_PER_WATCH * NOTIFIER_READS_PER_WATCH_SEARCH
            + NOTIFIER_CLAIM_CALLS
            + NOTIFIER_RESULT_CALLS
        )
    )
    assert NOTIFIER_WATCHES_CALLS == 2  # noqa: PLR2004 - Listed twice, a page each (D112).
    assert NOTIFIER_SETTINGS_CALLS == 1  # One Query on `SETTINGS` (E0.9-T02-S03, D152).
    assert NOTIFIER_ADMINS_CALLS == 2  # noqa: PLR2004 - One Query, one admin's user (E0.9-T02-S02).
    assert fixed == 26  # noqa: PLR2004 - The sum the comment states.
    used = fixed * DYNAMODB_CALL_TIMEOUT_SECONDS + NOTIFIER_HEADROOM_SECONDS
    assert used == 420  # noqa: PLR2004 - The sum the comment states.
    assert (NOTIFIER_TIMEOUT_SECONDS - used) // DYNAMODB_CALL_TIMEOUT_SECONDS == 32  # noqa: PLR2004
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


def test_the_function_is_told_the_table_the_sender_and_the_web_origin() -> None:
    """Its environment is the checker's table, the sender and the web origin: no searches (D110).

    The web origin turns on the summaries' sailing links (E0.8-T03-S02, D124).
    """
    template = _template()
    _, function = _function(template)
    _, checker = _function(template, "itinerarywatch-checker")
    variables = function["Environment"]["Variables"]
    assert sorted(variables) == [
        "ITINERARYWATCH_SENDER",
        "ITINERARYWATCH_TABLE",
        "ITINERARYWATCH_WEB_ORIGIN",
    ]
    assert variables["ITINERARYWATCH_WEB_ORIGIN"] == WEB_ORIGIN
    assert (
        variables["ITINERARYWATCH_TABLE"]
        == checker["Environment"]["Variables"]["ITINERARYWATCH_TABLE"]
    )
    assert variables["ITINERARYWATCH_TABLE"] == DATA_TABLE
    assert variables["ITINERARYWATCH_SENDER"] == EMAIL_SENDER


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
        "StringEquals": {"ses:FromAddress": EMAIL_SENDER},
    }
    assert [_resolved(resource) for resource in send["Resource"]] == [
        f"arn:aws:ses:{REGION}:{ACCOUNT}:identity/<{identity_id}>",
        f"arn:aws:ses:{REGION}:{ACCOUNT}:identity/*@*",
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


# The schedule.


def test_the_schedule_runs_the_notifier_as_the_days_backstop_with_no_retry() -> None:
    """12:00 UTC, `{}`, no retry, no flexible window, default group (E0.7-T04-S01)."""
    template = _template()
    function_id, _ = _function(template)
    role_id, _ = _role(template, SCHEDULE_ROLE)
    schedule = _schedule(template)
    assert schedule["ScheduleExpression"] == "cron(0 12 * * ? *)"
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


@pytest.mark.parametrize("time", ["00:00", "06:30", "10:00", "11:45"])
def test_the_backstop_is_fixed_whatever_the_dispatchers_time(time: str) -> None:
    """12:00 UTC, after every dispatch time synthesis accepts, and a checker's timeout after it."""
    template = _template({"checkerScheduleTime": time})
    assert _schedule(template)["ScheduleExpression"] == "cron(0 12 * * ? *)"
    dispatcher = _named(
        template, "AWS::Scheduler::Schedule", "Name", "itinerarywatch-dispatcher-daily"
    )[1]
    hour, minute = (int(part) for part in time.split(":"))
    assert _minutes(dispatcher["ScheduleExpression"]) == hour * 60 + minute
    backstop = _minutes(_schedule(template)["ScheduleExpression"])
    assert backstop == NOTIFIER_BACKSTOP_MINUTES < MINUTES_A_DAY
    assert backstop - (hour * 60 + minute) >= CHECKS_BEFORE_BACKSTOP_MINUTES


@pytest.mark.parametrize("time", ["11:46", "12:00", "23:59"])
def test_a_dispatch_too_close_to_the_backstop_is_refused(time: str) -> None:
    """A dispatch later than 11:45 would leave a check running past the backstop (D101)."""
    with pytest.raises(ValueError, match=r"checkerScheduleTime is not valid: .*MUST be"):
        _template({"checkerScheduleTime": time})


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
    """The instance's domain, RSA 2048 Easy DKIM, the project tag on it, no MAIL FROM, no set."""
    template = _template()
    _, identity = _identity(template)
    assert identity == {
        "EmailIdentity": EMAIL_DOMAIN,
        "DkimSigningAttributes": {"NextSigningKeyLength": "RSA_2048_BIT"},
        "Tags": [PROJECT_TAG],
    }
    template.resource_count_is("AWS::SES::ConfigurationSet", 0)
    template.resource_count_is("AWS::SES::EmailIdentity", 1)


def test_the_three_dkim_records_are_the_stacks_outputs() -> None:
    """Six outputs, each record's name and value, from the identity's attributes, and no other.

    The API's domain, here with no certificate, adds its own two otherwise (`test_api.py`).
    """
    template = _template({"apiCertificateId": None})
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
        assert EMAIL_DOMAIN in outputs[output]["Description"]


def test_an_instances_domain_and_sender_reach_the_identity_the_role_and_the_function() -> None:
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
        ({"emailSender": "summaries@example.org"}, "emailSender .* is not at example.com"),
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
        ({"emailDomain": 7}, "emailDomain is not valid: 7 is not a string"),
    ],
)
def test_synthesis_refuses_a_bad_domain_or_a_sender_not_at_it(
    context: dict[str, object],
    words: str,
) -> None:
    """A malformed domain or address, or a sender at another domain, stops synthesis."""
    with pytest.raises(ValueError, match=words):
        build_with(context)


# The web origin (E0.8-T03-S02, D124): the summaries' sailing links.


def test_the_crate_reads_the_web_origins_variable_the_stack_sets() -> None:
    """The variable's name is the notifier's own, `WEB_ORIGIN_VARIABLE`."""
    crate = (CRATES / "notifier-lambda" / "src" / "web_origin.rs").read_text(encoding="utf-8")
    assert f'pub const WEB_ORIGIN_VARIABLE: &str = "{NOTIFIER_WEB_ORIGIN_VARIABLE}";' in crate
    assert NOTIFIER_WEB_ORIGIN_VARIABLE == "ITINERARYWATCH_WEB_ORIGIN"


def test_the_instances_web_origin_is_the_one_set_on_the_notifier() -> None:
    """The instance's `webOrigin` is the notifier's, exactly as written."""
    _, function = _function(_template())
    assert function["Environment"]["Variables"][NOTIFIER_WEB_ORIGIN_VARIABLE] == WEB_ORIGIN


def test_an_instances_web_origin_reaches_the_notifier_and_cors_alike() -> None:
    """One `webOrigin` names the summaries' links and the one origin CORS allows."""
    template = _template(_web("https://watch.example.com"))
    _, function = _function(template)
    assert function["Environment"]["Variables"][NOTIFIER_WEB_ORIGIN_VARIABLE] == (
        "https://watch.example.com"
    )
    (api,) = template.find_resources("AWS::ApiGatewayV2::Api").values()
    assert api["Properties"]["CorsConfiguration"]["AllowOrigins"] == ["https://watch.example.com"]


@pytest.mark.parametrize(
    "origin",
    [
        "https://example.com",
        "https://watch.example.com",
        "https://xn--bcher-kva.example",
        "https://a-b.example.com",
        "https://example.co9",
    ],
)
def test_a_web_origin_of_a_lowercase_domain_name_synthesizes(origin: str) -> None:
    """`https://` and a lowercase domain name of two or more labels is the one shape accepted."""
    _, function = _function(_template(_web(origin)))
    assert function["Environment"]["Variables"][NOTIFIER_WEB_ORIGIN_VARIABLE] == origin


@pytest.mark.parametrize(
    "origin",
    [
        # Each shape the notifier's own tests refuse (`crates/notifier-lambda`, `web_origin.rs`).
        "http://example.com",
        "https://example.com/app",
        "https://example.com/?x=1",
        "https://example.com?x=1",
        "https://example.com#zz-top",
        "https://zz-user@example.com",
        "https://example.com//",
        "example.com",
        " ",
        "https://",
        # D124, 2 and 3: the scheme in lowercase only.
        "HTTPS://example.com",
        "Https://example.com",
        # A host that is not a name: an IP address, IPv4 or IPv6.
        "https://127.0.0.1",
        "https://10.0.0.1",
        "https://[::1]",
        "https://[2001:db8::1]",
        # A host that is not a lowercase ASCII domain name of two or more labels.
        "https://localhost",
        "https://Example.com",
        "https://EXAMPLE.COM",
        "https://exämple.com",
        "https://example.cöm",
        "https://例え.jp",
        # A fullwidth `c`, which looks like the ASCII one.
        "https://example." + chr(0xFF43) + "om",
        "https://example..com",
        "https://.example.com",
        "https://example.com.",
        "https://-example.com",
        "https://example-.com",
        "https://exa_mple.com",
        "https://example.123",
        "https://" + "a" * 64 + ".com",
        "https://" + ("a" * 60 + ".") * 5 + "com",
        # Whitespace, anywhere.
        "",
        "\t",
        " https://example.com",
        "https://example.com ",
        "https://example.com\n",
        "https://exa mple.com",
        # A port, a path, a query, a fragment or a trailing slash.
        "https://example.com:443",
        "https://example.com:8443",
        "https://example.com/",
        "https://example.com/sailings",
        "https://example.com?",
        "https://example.com#",
        # Not an origin at all.
        "*",
        "null",
    ],
)
def test_synthesis_refuses_a_web_origin_the_notifier_could_refuse(origin: str) -> None:
    """A bad `webOrigin` stops synthesis, so it never reaches a deploy (D124, 2 and 3).

    The stack's check is stricter than `summary::WebOrigin::parse`: it refuses every shape the
    notifier refuses, so that no value synthesizes that would fail the notifier's every run.
    """
    with pytest.raises(ValueError, match=KEY_WEB_ORIGIN):
        build_with({KEY_WEB_ORIGIN: origin})


def _web(origin: str) -> dict[str, object]:
    # The web app's origin and its domain, which the instance's values MUST keep alike.
    return {"domain": origin.removeprefix("https://"), KEY_WEB_ORIGIN: origin}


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
    """A watch, search or admins' error, or any failed send, fails the job, after the summary.

    No admin is warned of and does not fail it (E0.9-T02-S02).
    """
    text = _summary_run()
    verdict = text.index(
        'select(.outcome == "error" or .error != null or any(.sends[]; .ok == false))'
    )
    assert text.index('cat "$RUNNER_TEMP/summary.md" >> "$GITHUB_STEP_SUMMARY"') < verdict
    assert 'select(.decision == "error" or .error != null)' in text
    assert '.admins.outcome == "error" or .admins.outcome == "send_failed"' in text
    assert ".admins.error != null" in text
    assert "any(.admins.sends[]; .ok == false)" in text
    assert "no_admin" not in text[verdict : text.index("Part of the run failed", verdict)]
    assert 'if jq -e \'.admins.outcome == "no_admin"\' "$response" > /dev/null; then' in text
    assert "::warning::No admin is stored" in text
    assert ".owner." not in text
    assert "expected='.mode == \"day\" and .step == null'" in text
    assert 'expected=".mode == \\"rehearsal\\" and .step == $RUN"' in text
