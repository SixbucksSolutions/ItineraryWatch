"""The API in the application stack (E0.7-T04-S02; D104, D106, D111, D113, D114, D115).

RFC 2119 keywords; the capitals are load-bearing.

An API Gateway HTTP API, payload format 2.0, whose one `$default` route sends every path and
method to the function `itinerarywatch-api`, which answers 404, 405 and the CORS preflight's 204
itself (D127) and verifies Clerk's session token itself (D106), so it has no authorizer. Its
`$default` stage is throttled, as the guard on cost (D105). **Its default `execute-api` endpoint is
off**, and there is no CDN (D104): the API is reached at its custom domain only, which is added once
the owner's certificate's id is configured (`apiCertificateId`, D115); with none, the API is
deployed and unreachable.

**CORS is API Gateway's own** (E0.8-T01-S01): the HTTP API's CORS configuration allows the web app's
origin alone (`webOrigin`), and API Gateway puts the headers on each answer from the function, which
sets none. **A preflight reaches the function through `$default`**, which catches `OPTIONS` too,
and the function answers it 204 (D127); an `OPTIONS /{proxy+}` route with no integration did not
keep `OPTIONS` from it, and was removed.

**The function is kept warm** (E0.8-T02-S03, D129, #74): an EventBridge Scheduler schedule,
`itinerarywatch-api-warming`, invokes it directly every 3 minutes, not through API Gateway, with
the constant input `{"warm":true}`, which `crates/api-lambda` answers at once and does not log as
a request (`WARMING_PING`). Its role MAY invoke the API function and nothing else, and only
EventBridge Scheduler in this account MAY assume it. **The schedule invokes asynchronously, so the
function's asynchronous retries are turned off**: a ping that failed is not sent again, and the
next one comes 3 minutes later.
"""

import json
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

from aws_cdk import Aws, CfnOutput, Duration, RemovalPolicy, Stack
from aws_cdk import aws_apigatewayv2 as apigateway
from aws_cdk import aws_apigatewayv2_integrations as integrations
from aws_cdk import aws_certificatemanager as acm
from aws_cdk import aws_iam as iam
from aws_cdk import aws_lambda as lambda_
from aws_cdk import aws_logs as logs
from aws_cdk import aws_scheduler as scheduler
from aws_cdk import aws_sqs as sqs
from cargo_lambda_cdk import BundlingOptions, RustFunction

from itinerarywatch_infra.config import (
    API_AUTHORIZED_PARTIES_VARIABLE,
    API_EXECUTION_ROLE_NAME,
    API_FUNCTION_NAME,
    API_ISSUER_VARIABLE,
    API_NAME,
    API_PUBLIC_KEY_VARIABLE,
    API_QUEUE_VARIABLE,
    API_WARMING_SCHEDULE_NAME,
    API_WARMING_SCHEDULE_ROLE_NAME,
    CHECKER_TABLE_VARIABLE,
    CHECKS_QUEUE_NAME,
    DATA_TABLE_NAME,
    INSTANCE_VARIABLE,
    KEY_CLERK_PUBLIC_KEY,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

    from aws_cdk import aws_dynamodb as dynamodb

    from itinerarywatch_infra.config import ApiConfig

# The API function's crate (E0.7-T02-S01), built as the checker is, with `--bin api-lambda`.
API_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "api-lambda" / "Cargo.toml"
API_BINARY = "api-lambda"

# The API's time (D111, D113). API Gateway waits for the function at most its integration's
# timeout, set here to 29 s explicitly (an HTTP API allows 30 s at most). A returning user's login
# makes four DynamoDB calls and a first login as an admin seven, more after a lost race or a failed
# condition (E0.9-T01-S03: the admin flag's read and write and the admins' item's put or delete),
# and a watch's POST or PATCH about four (the caller's identity and user read, the whole `WATCHES`
# query, every page, and the put), with a new search one more, the settings' `Query` (E0.9-T02-S03,
# D152), and one SQS `SendMessageBatch`. Each call is bounded by the checker's constants
# (`DYNAMODB_CALL_TIMEOUT`: 3 s to connect, 5 s an attempt, at most 3 attempts, 15 s a call), so
# six calls at their bound take 90 s, which no timeout under 29 s holds. **What
# fits them is a deadline**: every store and queue call of a request MUST end by `REQUEST_DEADLINE`
# in `crates/api-lambda`, 20 s after the invocation starts, and one still running then is cut off
# (`DynamoStore::with_deadline`, `SqsQueue::with_deadline`):
#   The request's calls, ended or cut off by the deadline                                    20 s
#   The answer after it: the route's 500 or answer, the log line and the runtime's post        5 s
#   The function's timeout                                                                   25 s
#   A cold start's init and API Gateway's own hops, before the integration's timeout           4 s
#   API Gateway's integration timeout                                                        29 s
# A call within the region takes tens of milliseconds, so a request takes well under a second.
# `tests/test_api.py` pins the sum against the crate's constant.
API_REQUEST_DEADLINE_SECONDS = 20
API_ANSWER_SECONDS = 5
API_TIMEOUT_SECONDS = API_REQUEST_DEADLINE_SECONDS + API_ANSWER_SECONDS
API_INTEGRATION_TIMEOUT_SECONDS = 29
# An HTTP API's longest integration timeout, in seconds.
HTTP_API_MAX_INTEGRATION_TIMEOUT_SECONDS = 30
API_START_SECONDS = API_INTEGRATION_TIMEOUT_SECONDS - API_TIMEOUT_SECONDS
API_MEMORY_MIB = 256
API_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The `$default` stage's throttle, the guard on cost (D105): 10 requests a second, bursts of 20,
# for two users who call it a few times a month. API Gateway answers 429 past it.
API_THROTTLE_RATE = 10
API_THROTTLE_BURST = 20
# The DynamoDB actions the API's stores call (`store::DynamoStore` as `AccountStore`,
# `OwnedWatchStore` and `WatchStore`, and as the history's `Store`, which the sailings' routes
# only read, E0.8-T01-S02), and no other: `GetItem` and `Query` to read (the users' `USERS` items
# among them, E0.12-T02-S05), `PutItem` to make or change a user, its identity, a watch, an admin's
# `ADMINS` item and a user's `USERS` item (E0.12-T02-S05, D252), and `DeleteItem` to delete a
# watch, an `ADMINS` item (E0.9-T01-S03), or the user item of a login that lost its race (D108).
# It scans nothing. `tests/test_api.py` reads the crates' source.
API_TABLE_ACTIONS = (
    "dynamodb:DeleteItem",
    "dynamodb:GetItem",
    "dynamodb:PutItem",
    "dynamodb:Query",
)
# `SendMessageBatch`, the one call `dispatcher_lambda::SqsQueue` makes, is authorized as
# `sqs:SendMessage` for each message.
API_QUEUE_ACTIONS = ("sqs:SendMessage",)

# API Gateway's CORS for the web app (E0.8-T01-S01, v0.8's design calls): the one origin,
# `webOrigin`; the methods the API's routes take; the three headers the web app sends, its Bearer
# token, its JSON body's type, and `X-Act-As`, the user an admin acts as (E0.12-T02-S05, D252); no
# credentials, since the token is a header and never a cookie (D106); and a preflight cached a day.
API_CORS_METHODS = (
    apigateway.CorsHttpMethod.GET,
    apigateway.CorsHttpMethod.POST,
    apigateway.CorsHttpMethod.PATCH,
    apigateway.CorsHttpMethod.DELETE,
)
API_CORS_HEADERS = ("Authorization", "Content-Type", "X-Act-As")
API_CORS_MAX_AGE = Duration.days(1)

# The warming schedule (E0.8-T02-S03, D129): every 3 minutes, which leaves two minutes of margin
# under the 5 minutes of quiet an environment was seen kept for (docs/research/cold-start.md), with
# the ping `crates/api-lambda` recognises exactly (`WARMING_PING` in `src/event.rs`, which
# `tests/test_api.py` checks this against).
API_WARMING_EXPRESSION = "rate(3 minutes)"
API_WARMING_INPUT = '{"warm":true}'

# Lambda's limit on a function's environment variables, names and values together, in bytes.
LAMBDA_ENVIRONMENT_LIMIT_BYTES = 4096


@dataclass(frozen=True)
class ApiResources:
    """What `add_api` made: the function, the HTTP API, its stage and its custom domain, if any."""

    function: lambda_.IFunction
    http_api: apigateway.HttpApi
    stage: apigateway.HttpStage
    domain: apigateway.DomainName | None


def queue_url_size_sample(region: str) -> str:
    """Return the longest queue URL the environment holds in `region`.

    SQS's in the region, a 12-digit account id and the queue's name. The stack's value is a token
    until deploy, so its size is checked as this one's.
    """
    return f"https://sqs.{region}.amazonaws.com/{'0' * 12}/{CHECKS_QUEUE_NAME}"


def environment_size(environment: Mapping[str, str], region: str) -> int:
    """Return the bytes of `environment`'s names and values, the queue's URL at its longest."""
    sized = {**environment, API_QUEUE_VARIABLE: queue_url_size_sample(region)}
    return sum(len(name.encode()) + len(value.encode()) for name, value in sized.items())


def check_api_environment_size(environment: Mapping[str, str], region: str) -> None:
    """Refuse the API function's environment past Lambda's 4,096 bytes.

    Clerk's public key is most of it, so the refusal names its key in the instance's values.
    """
    size = environment_size(environment, region)
    if size > LAMBDA_ENVIRONMENT_LIMIT_BYTES:
        message = (
            f"{INSTANCE_VARIABLE}'s {KEY_CLERK_PUBLIC_KEY} is not valid: the API function's"
            f" environment takes {size} bytes, past Lambda's {LAMBDA_ENVIRONMENT_LIMIT_BYTES}."
        )
        raise ValueError(message)


def api_environment(config: ApiConfig, queue: sqs.IQueue) -> dict[str, str]:
    """Return the API function's variables, as `crates/api-lambda/src/config.rs` reads them.

    The public key is the configured PEM text itself, with its newlines (D111).
    """
    environment = {
        CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME,
        API_ISSUER_VARIABLE: config.issuer,
        API_PUBLIC_KEY_VARIABLE: config.public_key,
        API_AUTHORIZED_PARTIES_VARIABLE: json.dumps(
            list(config.authorized_parties), separators=(",", ":")
        ),
        API_QUEUE_VARIABLE: queue.queue_url,
    }
    check_api_environment_size(environment, Stack.of(queue).region)
    return environment


def add_api(
    stack: Stack,
    *,
    table: dynamodb.ITable,
    queue: sqs.IQueue,
    config: ApiConfig,
) -> ApiResources:
    """Add the API to `stack`: its function, log group, role, HTTP API, stage and domain.

    And the function's warming schedule and that schedule's role (D129).

    The custom domain, its mapping and its output are added only when `config` names a
    certificate. `queue` is the checks queue, to which a search no watch held before is sent (D113).
    """
    function = _function(stack, table, queue, config)
    _warming_schedule(stack, function)
    integration = integrations.HttpLambdaIntegration(
        "ApiIntegration",
        function,
        payload_format_version=apigateway.PayloadFormatVersion.VERSION_2_0,
        timeout=Duration.seconds(API_INTEGRATION_TIMEOUT_SECONDS),
    )
    # One `$default` route to the function, and no authorizer: the function verifies the token
    # (D106). The default endpoint is off, so the API is reached at its custom domain only. CORS
    # allows the web app's origin alone (E0.8-T01-S01).
    http_api = apigateway.HttpApi(
        stack,
        "HttpApi",
        api_name=API_NAME,
        description="ItineraryWatch's API: every route to itinerarywatch-api (E0.7-T04-S02).",
        default_integration=integration,
        create_default_stage=False,
        disable_execute_api_endpoint=True,
        cors_preflight=apigateway.CorsPreflightOptions(
            allow_origins=[config.web_origin],
            allow_methods=list(API_CORS_METHODS),
            allow_headers=list(API_CORS_HEADERS),
            allow_credentials=False,
            max_age=API_CORS_MAX_AGE,
        ),
    )
    domain = _domain(stack, config)
    stage = apigateway.HttpStage(
        stack,
        "HttpApiStage",
        http_api=http_api,
        stage_name="$default",
        auto_deploy=True,
        throttle=apigateway.ThrottleSettings(
            rate_limit=API_THROTTLE_RATE,
            burst_limit=API_THROTTLE_BURST,
        ),
    )
    if domain is not None:
        # The domain's one mapping, its root to the `$default` stage, with no path.
        apigateway.ApiMapping(stack, "ApiMapping", api=http_api, domain_name=domain, stage=stage)
    return ApiResources(function=function, http_api=http_api, stage=stage, domain=domain)


def _domain(stack: Stack, config: ApiConfig) -> apigateway.DomainName | None:
    if config.certificate_id is None:
        return None
    # The owner's certificate, made outside CloudFormation and imported by its id (D115). The ARN
    # is built from the stack's own account, a pseudo parameter, so that no account id is written,
    # and its region, the instance's.
    certificate = acm.Certificate.from_certificate_arn(
        stack,
        "ApiCertificate",
        f"arn:aws:acm:{stack.region}:{Aws.ACCOUNT_ID}:certificate/{config.certificate_id}",
    )
    domain = apigateway.DomainName(
        stack,
        "ApiDomain",
        domain_name=config.domain,
        certificate=certificate,
        endpoint_type=apigateway.EndpointType.REGIONAL,
        security_policy=apigateway.SecurityPolicy.TLS_1_2,
    )
    # The CNAME's name and the target it points at, DNS only, which `deploy.yml` reads to write it
    # (D115, D116): the domain, and its regional name, which holds no account id.
    CfnOutput(
        stack,
        "ApiDomainName",
        description="The API's custom domain, the CNAME's name.",
        value=config.domain,
    )
    CfnOutput(
        stack,
        "ApiDomainTarget",
        description=f"The regional target the CNAME {config.domain} points at, DNS only.",
        value=domain.regional_domain_name,
    )
    return domain


def _function(
    stack: Stack,
    table: dynamodb.ITable,
    queue: sqs.IQueue,
    config: ApiConfig,
) -> lambda_.IFunction:
    # Made here, as the checker's is, so that it has a retention and the role needs no right to
    # create one.
    log_group = logs.LogGroup(
        stack,
        "ApiLogGroup",
        log_group_name=f"/aws/lambda/{API_FUNCTION_NAME}",
        retention=API_LOG_RETENTION,
        removal_policy=RemovalPolicy.DESTROY,
    )
    # Its own role, with no AWS managed policy: it MAY read and write the data table's items with
    # the four calls its stores make, send to the checks queue, write its own log group, and
    # nothing else.
    role = iam.Role(
        stack,
        "ApiExecutionRole",
        role_name=API_EXECUTION_ROLE_NAME,
        description=(
            "The API function's execution role: the data table's items, the checks queue's"
            " sends, and its own logs."
        ),
        assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
        inline_policies={
            "ReadWriteUsersAndWatches": iam.PolicyDocument(
                statements=[
                    iam.PolicyStatement(
                        actions=list(API_TABLE_ACTIONS),
                        resources=[table.table_arn],
                    ),
                ],
            ),
            "SendToTheChecksQueue": iam.PolicyDocument(
                statements=[
                    iam.PolicyStatement(
                        actions=list(API_QUEUE_ACTIONS),
                        resources=[queue.queue_arn],
                    ),
                ],
            ),
            "WriteOwnLogs": iam.PolicyDocument(
                statements=[
                    iam.PolicyStatement(
                        actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                        resources=[log_group.log_group_arn],
                    ),
                ],
            ),
        },
    )
    # No reserved concurrency: the stage's throttle is the guard on cost, and a reservation would
    # take from the account's unreserved pool, which agentspace shares (D46), to turn requests the
    # throttle lets through into 500s. API Gateway invokes it synchronously, so Lambda's
    # asynchronous retries never apply to a request; the warming schedule invokes it
    # asynchronously (D129), and Lambda's two retries of a failed ping are turned off, as the
    # dispatcher's and the notifier's are, since the next ping comes 3 minutes later.
    return RustFunction(
        stack,
        "Api",
        manifest_path=str(API_MANIFEST),
        binary_name=API_BINARY,
        function_name=API_FUNCTION_NAME,
        description="Answers the HTTP API's routes behind Clerk's session token (E0.7-T04-S02).",
        runtime="provided.al2023",
        architecture=lambda_.Architecture.ARM_64,
        bundling=BundlingOptions(
            architecture=lambda_.Architecture.ARM_64,
            cargo_lambda_flags=["--locked"],
        ),
        memory_size=API_MEMORY_MIB,
        timeout=Duration.seconds(API_TIMEOUT_SECONDS),
        retry_attempts=0,
        environment=api_environment(config, queue),
        role=role,
        log_group=log_group,
    )


def _warming_schedule(stack: Stack, function: lambda_.IFunction) -> None:
    # Its own role, as the dispatcher's and the notifier's schedules have: it MAY invoke the API
    # function and nothing else, and only EventBridge Scheduler in this account MAY assume it.
    role = iam.Role(
        stack,
        "ApiWarmingScheduleRole",
        role_name=API_WARMING_SCHEDULE_ROLE_NAME,
        description="Assumed by the API's warming schedule to invoke the API function (D129).",
        assumed_by=iam.ServicePrincipal(
            "scheduler.amazonaws.com",
            conditions={"StringEquals": {"aws:SourceAccount": stack.account}},
        ),
        inline_policies={
            "InvokeApi": iam.PolicyDocument(
                statements=[
                    iam.PolicyStatement(
                        actions=["lambda:InvokeFunction"],
                        resources=[function.function_arn],
                    ),
                ],
            ),
        },
    )
    # Every 3 minutes, with no retry and no flexible window, in the default group, as the other
    # schedules are. A rate has no time of day, so it is given no time zone. Its input is the
    # constant ping, which the function answers at once (D129).
    scheduler.CfnSchedule(
        stack,
        "ApiWarmingSchedule",
        name=API_WARMING_SCHEDULE_NAME,
        description="Keeps the API function warm with a ping every 3 minutes (D129, #74).",
        schedule_expression=API_WARMING_EXPRESSION,
        flexible_time_window=scheduler.CfnSchedule.FlexibleTimeWindowProperty(mode="OFF"),
        state="ENABLED",
        target=scheduler.CfnSchedule.TargetProperty(
            arn=function.function_arn,
            role_arn=role.role_arn,
            input=API_WARMING_INPUT,
            retry_policy=scheduler.CfnSchedule.RetryPolicyProperty(maximum_retry_attempts=0),
        ),
    )
