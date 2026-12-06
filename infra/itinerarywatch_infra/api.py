"""The API in the application stack (E0.7-T04-S02; D104, D106, D111, D113, D114, D115).

RFC 2119 keywords; the capitals are load-bearing.

An API Gateway HTTP API, payload format 2.0, whose one `$default` route sends every path and
method to the function `itinerarywatch-api`, which answers 404 and 405 itself and verifies Clerk's
session token itself (D106), so it has no authorizer. Its `$default` stage is throttled, as the
guard on cost (D105). **Its default `execute-api` endpoint is off**, and there is no CDN (D104): the
API is reached at its custom domain only, which is added once the owner's certificate's id is
configured (`apiCertificateId`, D115); with none, the API is deployed and unreachable.

**CORS is API Gateway's own** (E0.8-T01-S01): the HTTP API's CORS configuration allows the web app's
origin alone (`webOrigin`), and API Gateway puts the headers on each answer from the function, which
sets none. **A preflight goes to an `OPTIONS /{proxy+}` route with no integration** (D127):
`$default` catches `OPTIONS` too, and after S01's deploy it sent a preflight to the function, which
answered 405. The function MUST NOT answer `OPTIONS`. That API Gateway answers a route with no
integration from its CORS configuration is not documented, and the preflight after the deploy is
what proves it.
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
from aws_cdk import aws_sqs as sqs
from cargo_lambda_cdk import BundlingOptions, RustFunction

from itinerarywatch_infra.config import (
    API_AUTHORIZED_PARTIES_VARIABLE,
    API_EXECUTION_ROLE_NAME,
    API_FUNCTION_NAME,
    API_ISSUER_VARIABLE,
    API_NAME,
    API_PUBLIC_KEY_VARIABLE,
    API_PUBLISHABLE_KEY_VARIABLE,
    API_QUEUE_VARIABLE,
    CHECKER_TABLE_VARIABLE,
    CHECKS_QUEUE_NAME,
    CONTEXT_CLERK_PUBLIC_KEY,
    DATA_TABLE_NAME,
    REGION,
)

if TYPE_CHECKING:
    from collections.abc import Mapping

    from aws_cdk import aws_dynamodb as dynamodb

    from itinerarywatch_infra.config import ApiConfig

# The API function's crate (E0.7-T02-S01), built as the checker is, with `--bin api-lambda`.
API_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "api-lambda" / "Cargo.toml"
API_BINARY = "api-lambda"

# The API's time (D111, D113). API Gateway waits for the function at most its integration's
# timeout, set here to 29 s explicitly (an HTTP API allows 30 s at most). A first login makes about
# five DynamoDB calls, and a watch's POST or PATCH about four (the caller's identity and user read,
# the whole `WATCHES` query, every page, and the put) and one SQS `SendMessageBatch`. Each call is
# bounded by the checker's constants (`DYNAMODB_CALL_TIMEOUT`: 3 s to connect, 5 s an attempt, at
# most 3 attempts, 15 s a call), so five calls at their bound take 75 s, which no timeout under 29 s
# holds. **What fits them is a deadline**: every store and queue call of a request MUST end by
# `REQUEST_DEADLINE` in `crates/api-lambda`, 20 s after the invocation starts, and one still running
# then is cut off (`DynamoStore::with_deadline`, `SqsQueue::with_deadline`):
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
# only read, E0.8-T01-S02), and no other: `GetItem` and `Query` to read, `PutItem` to make a user,
# its identity and a watch, and `DeleteItem` to delete a watch, or the user item of a login that
# lost its race (D108). It scans nothing. `tests/test_api.py` reads the crates' source.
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
# `webOrigin`; the methods the API's routes take; the two headers the web app sends, its Bearer
# token and its JSON body's type; no credentials, since the token is a header and never a cookie
# (D106); and a preflight cached a day.
API_CORS_METHODS = (
    apigateway.CorsHttpMethod.GET,
    apigateway.CorsHttpMethod.POST,
    apigateway.CorsHttpMethod.PATCH,
    apigateway.CorsHttpMethod.DELETE,
)
API_CORS_HEADERS = ("Authorization", "Content-Type")
API_CORS_MAX_AGE = Duration.days(1)
# The preflight's route (D127). `$default` catches every method, `OPTIONS` included, so without a
# more specific route API Gateway forwards a preflight to the function. AWS's documented remedy is
# an `OPTIONS /{proxy+}` route with no authorization and an integration attached
# (https://docs.aws.amazon.com/apigateway/latest/developerguide/http-api-cors.html). This one
# deliberately has no integration, so that the function never sees `OPTIONS` on it. That API
# Gateway answers such a route from the CORS configuration above is not documented: the preflight
# from the host after the deploy is what proves it.
API_PREFLIGHT_ROUTE_KEY = "OPTIONS /{proxy+}"

# The longest queue URL the environment holds: SQS's in `us-east-2`, a 12-digit account id and the
# queue's name. The stack's value is a token until deploy, so its size is checked as this one's.
QUEUE_URL_SIZE_SAMPLE = f"https://sqs.{REGION}.amazonaws.com/{'0' * 12}/{CHECKS_QUEUE_NAME}"
# Lambda's limit on a function's environment variables, names and values together, in bytes.
LAMBDA_ENVIRONMENT_LIMIT_BYTES = 4096


@dataclass(frozen=True)
class ApiResources:
    """What `add_api` made: the function, the HTTP API, its stage and its custom domain, if any."""

    function: lambda_.IFunction
    http_api: apigateway.HttpApi
    stage: apigateway.HttpStage
    domain: apigateway.DomainName | None


def environment_size(environment: Mapping[str, str]) -> int:
    """Return the bytes of `environment`'s names and values, the queue's URL at its longest."""
    sized = {**environment, API_QUEUE_VARIABLE: QUEUE_URL_SIZE_SAMPLE}
    return sum(len(name.encode()) + len(value.encode()) for name, value in sized.items())


def check_api_environment_size(environment: Mapping[str, str]) -> None:
    """Refuse the API function's environment past Lambda's 4,096 bytes.

    Clerk's public key is most of it, so the refusal names its context key.
    """
    size = environment_size(environment)
    if size > LAMBDA_ENVIRONMENT_LIMIT_BYTES:
        message = (
            f"Context value {CONTEXT_CLERK_PUBLIC_KEY} is not valid: the API function's"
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
        API_PUBLISHABLE_KEY_VARIABLE: config.publishable_key,
        API_QUEUE_VARIABLE: queue.queue_url,
    }
    check_api_environment_size(environment)
    return environment


def add_api(
    stack: Stack,
    *,
    table: dynamodb.ITable,
    queue: sqs.IQueue,
    config: ApiConfig,
) -> ApiResources:
    """Add the API to `stack`: its function, log group, role, HTTP API, stage and domain.

    The custom domain, its mapping and its output are added only when `config` names a
    certificate. `queue` is the checks queue, to which a search no watch held before is sent (D113).
    """
    function = _function(stack, table, queue, config)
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
    # Every preflight goes to this route, never to the function (D127): one `OPTIONS` route with no
    # target and no authorizer. CDK's `HttpRoute` requires an integration, so it is the L1 route. A
    # route takes no tags.
    apigateway.CfnRoute(
        http_api,
        "PreflightRoute",
        api_id=http_api.api_id,
        route_key=API_PREFLIGHT_ROUTE_KEY,
        authorization_type="NONE",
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
    # is built from the stack's own account, a pseudo parameter, so that no account id is written.
    certificate = acm.Certificate.from_certificate_arn(
        stack,
        "ApiCertificate",
        f"arn:aws:acm:{REGION}:{Aws.ACCOUNT_ID}:certificate/{config.certificate_id}",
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
    # asynchronous retries never apply, and none is configured.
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
        environment=api_environment(config, queue),
        role=role,
        log_group=log_group,
    )
