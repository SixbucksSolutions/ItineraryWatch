"""The application stack: the tables (E0.4-T01-S03) and the probe and its invoker (E0.2-T04-S01)."""

from pathlib import Path
from typing import TYPE_CHECKING

from aws_cdk import Duration, Environment, IStackSynthesizer, RemovalPolicy, Stack
from aws_cdk import aws_dynamodb as dynamodb
from aws_cdk import aws_iam as iam
from aws_cdk import aws_lambda as lambda_
from aws_cdk import aws_logs as logs
from cargo_lambda_cdk import BundlingOptions, RustFunction

from itinerarywatch_infra.config import (
    DATA_TABLE_NAME,
    GITHUB_OIDC_AUDIENCE,
    GITHUB_OIDC_HOST,
    PROBE_EXECUTION_ROLE_NAME,
    PROBE_FUNCTION_NAME,
    PROBE_INVOKER_ROLE_NAME,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
    REHEARSAL_TABLE_NAME,
    TABLE_PARTITION_KEY,
    TABLE_SORT_KEY,
)

if TYPE_CHECKING:
    from constructs import Construct

# The probe crate's manifest, in the Cargo workspace beside this folder. cargo-lambda-cdk builds
# it with `cargo lambda build --release --arm64 --bin probe --locked` (D35, D38).
PROBE_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "probe" / "Cargo.toml"

# The probe's timeout is sized so that Lambda never cuts off a read before its own adapter or reader
# gives up (E0.4-T01-S02). Each transport sets reqwest's blocking `timeout` of 15 seconds
# (`celebrity` and `norwegian`, `src/transport.rs`), but reqwest 0.13.5 gives that window once to
# connect, send and read the headers, and again, fresh, to read the body (`bytes()`), so one
# request MAY take 2 x 15 s = 30 s. The two lines are read at once, each on its own blocking thread
# (D50), so the slower line sets the time, not their sum:
#   Celebrity: at most 5 pages in turn (D57, `celebrity::MAX_PAGES`)   5 x 30 s = 150 s
#   Norwegian: 1 search and at most 3 sailings requests in turn (D23)  4 x 30 s = 120 s
#   The probe's reads: the slower of the two                                      150 s
# One more window, 15 s, is left for the client's start, the runtime and the answer: 165 s. The
# crates' limits are pinned against these numbers in `tests/test_probe.py`.
READER_REQUEST_TIMEOUT_SECONDS = 15
# The windows one request MAY use: the headers' and then the body's.
REQUEST_WINDOWS = 2
CELEBRITY_MAX_REQUESTS = 5
NORWEGIAN_MAX_REQUESTS = 4
PROBE_READS_SECONDS = (
    max(CELEBRITY_MAX_REQUESTS, NORWEGIAN_MAX_REQUESTS)
    * REQUEST_WINDOWS
    * READER_REQUEST_TIMEOUT_SECONDS
)
PROBE_HEADROOM_SECONDS = 15
PROBE_TIMEOUT = Duration.seconds(PROBE_READS_SECONDS + PROBE_HEADROOM_SECONDS)
PROBE_MEMORY_MIB = 256
PROBE_LOG_RETENTION = logs.RetentionDays.ONE_MONTH


class AppStack(Stack):
    """ItineraryWatch's application stack.

    It holds the tables (E0.4-T01-S03): `itinerarywatch-data`, which keeps the history and is
    retained (D10, D37), and `itinerarywatch-rehearsal`, in the same layout, which goes with the
    stack. It holds the probe (E0.2-T04-S01) too: a Rust Lambda function that reads one fixed
    Celebrity search and one fixed Norwegian search, its log group, and the role `probe-run.yml`
    assumes to invoke it (D51). Later stories add the checker, the scheduler and the rest of the
    backend (D34).

    `data_table` and `rehearsal_table` are the two tables, for the functions that later stories
    grant access to them.
    """

    data_table: dynamodb.Table
    rehearsal_table: dynamodb.Table

    def __init__(
        self,
        scope: Construct,
        construct_id: str,
        *,
        env: Environment,
        synthesizer: IStackSynthesizer,
        github_subject: str,
    ) -> None:
        """Create the stack in `env`, with the probe role trusting `github_subject` only."""
        super().__init__(
            scope,
            construct_id,
            env=env,
            synthesizer=synthesizer,
            tags={PROJECT_TAG_KEY: PROJECT_TAG_VALUE},
        )
        self.data_table = self._data_table()
        self.rehearsal_table = self._rehearsal_table()
        probe = self._probe()
        self._probe_invoker(probe, github_subject)

    def _data_table(self) -> dynamodb.Table:
        # The history MUST NOT be discarded (D10): the table is kept when the stack is deleted or
        # the resource replaced, DynamoDB refuses to delete it while deletion protection is on, and
        # point-in-time recovery restores it to any second of the last 35 days. `Table` makes an
        # `AWS::DynamoDB::Table`, which the execution policy covers; `TableV2` makes an
        # `AWS::DynamoDB::GlobalTable`, whose handlers also call Application Auto Scaling and
        # CloudWatch, which it does not (infra/README.md, "The tables").
        return dynamodb.Table(
            self,
            "DataTable",
            table_name=DATA_TABLE_NAME,
            partition_key=dynamodb.Attribute(
                name=TABLE_PARTITION_KEY,
                type=dynamodb.AttributeType.STRING,
            ),
            sort_key=dynamodb.Attribute(name=TABLE_SORT_KEY, type=dynamodb.AttributeType.STRING),
            billing_mode=dynamodb.BillingMode.PAY_PER_REQUEST,
            removal_policy=RemovalPolicy.RETAIN,
            deletion_protection=True,
            point_in_time_recovery_specification=dynamodb.PointInTimeRecoverySpecification(
                point_in_time_recovery_enabled=True,
            ),
        )

    def _rehearsal_table(self) -> dynamodb.Table:
        # The rehearsal's sailings, derived from real ones, MUST NOT mix with the history, so they
        # have a table of their own in the same layout. Its step 1 empties it, so it holds nothing
        # worth keeping, and it goes with the stack.
        return dynamodb.Table(
            self,
            "RehearsalTable",
            table_name=REHEARSAL_TABLE_NAME,
            partition_key=dynamodb.Attribute(
                name=TABLE_PARTITION_KEY,
                type=dynamodb.AttributeType.STRING,
            ),
            sort_key=dynamodb.Attribute(name=TABLE_SORT_KEY, type=dynamodb.AttributeType.STRING),
            billing_mode=dynamodb.BillingMode.PAY_PER_REQUEST,
            removal_policy=RemovalPolicy.DESTROY,
            deletion_protection=False,
        )

    def _probe(self) -> lambda_.IFunction:
        # The log group is made here, named as Lambda names it, so that it has a retention and the
        # function's role needs no right to create one. It goes with the stack: a probe's log is
        # not kept past the probe.
        log_group = logs.LogGroup(
            self,
            "ProbeLogGroup",
            log_group_name=f"/aws/lambda/{PROBE_FUNCTION_NAME}",
            retention=PROBE_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # The role is made here rather than by the function, so that it gets no AWS managed policy:
        # it MAY write to its own log group and do nothing else.
        role = iam.Role(
            self,
            "ProbeExecutionRole",
            role_name=PROBE_EXECUTION_ROLE_NAME,
            description="The probe function's execution role: it writes to its own log group.",
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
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
        return RustFunction(
            self,
            "Probe",
            manifest_path=str(PROBE_MANIFEST),
            binary_name="probe",
            function_name=PROBE_FUNCTION_NAME,
            description="Reads one Celebrity and one Norwegian US search once (E0.2-T04-S01).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=PROBE_MEMORY_MIB,
            timeout=PROBE_TIMEOUT,
            role=role,
            log_group=log_group,
        )

    def _probe_invoker(self, probe: lambda_.IFunction, github_subject: str) -> None:
        # GitHub's OIDC provider is the deploy-role stack's (D43, D48): it is referenced by its
        # ARN, which its URL fixes, and MUST NOT be created here (D51).
        provider = iam.OpenIdConnectProvider.from_open_id_connect_provider_arn(
            self,
            "GitHubOidcProvider",
            f"arn:aws:iam::{self.account}:oidc-provider/{GITHUB_OIDC_HOST}",
        )
        iam.Role(
            self,
            "GitHubProbeRole",
            role_name=PROBE_INVOKER_ROLE_NAME,
            description="Assumed by probe-run.yml on main through OIDC to invoke the probe (D51).",
            max_session_duration=Duration.hours(1),
            assumed_by=iam.OpenIdConnectPrincipal(
                provider,
                conditions={
                    "StringEquals": {
                        f"{GITHUB_OIDC_HOST}:aud": GITHUB_OIDC_AUDIENCE,
                        f"{GITHUB_OIDC_HOST}:sub": github_subject,
                    },
                },
            ),
            inline_policies={
                "InvokeProbe": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[probe.function_arn],
                        ),
                    ],
                ),
            },
        )
