"""The `aws` stage (E0.10-T02-S01, D157, D160, D168, D179).

RFC 2119 keywords; the capitals are load-bearing. No test reaches AWS, GitHub or the CDK CLI:
every AWS client is `tests/setup_fakes.py`'s, a botocore `Stubber` that answers only what a test
queued, in the order queued, one queue for each service; the CDK CLI and `gh` are its runner's.

**The order of each client's calls is part of the spec** (the story's spec file), and each helper
below queues one step's calls, so that a test reads in the order `check` and `run` make them.
Each answer is written from the AWS API reference page cited beside it, and is checked against
botocore's own model of the operation by the `Stubber`. Every id is plainly false:
`111122223333` is the account AWS's own documentation uses, and every name is `example.com`'s.
"""

import io
import json
import re
from dataclasses import dataclass, replace
from datetime import UTC, datetime
from pathlib import Path
from typing import TYPE_CHECKING
from urllib.parse import quote

import pytest
from botocore.exceptions import (
    EndpointConnectionError,
    NoCredentialsError,
    ProfileNotFound,
    SSOTokenLoadError,
    TokenRetrievalError,
)

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    DATA_TABLE_NAME,
    PERMISSIONS_BOUNDARY_NAME,
)
from itinerarywatch_setup.derive import PLACEHOLDER_DERIVED, derive_instance
from itinerarywatch_setup.errors import (
    CheckRefused,
    CommandError,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.policies import POLICY_NAMES, policies_directory
from itinerarywatch_setup.providers import (
    CDK_CLI_VERSION,
    Aws,
    Cdk,
    Clerk,
    CommandResult,
    Gh,
    Providers,
)
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_aws import STAGE, _document
from itinerarywatch_setup.stages import Context, StageState
from tests.setup_fakes import (
    DnsWrite,
    FakeAws,
    FakeClock,
    FakeDnsWriter,
    FakeGh,
    FakeRunner,
    RecordedCall,
)
from tests.setup_rig import assert_lines_capitalized, owner_values

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from botocore.stub import Stubber

INFRA = Path(__file__).resolve().parents[1]
ACCOUNT = "111122223333"
OTHER_ACCOUNT = "444455556666"
REGION = "eu-west-1"
QUALIFIER = "iwatch"
PROFILE = "example-profile"
API_DOMAIN = "api.example.com"
TOOLKIT_STACK = f"CDKToolkit-{QUALIFIER}"
DEPLOY_ROLE_STACK = "itinerarywatch-deploy-role"
APP_STACK = "itinerarywatch-app"
PROJECT_TAG = {"Key": "project", "Value": "itinerarywatch"}
SERVICE_LINKED_ROLE = "AWSServiceRoleForAPIGateway"
OIDC_HOST = "token.actions.githubusercontent.com"
QUOTA_COMMAND = (
    "aws service-quotas request-service-quota-increase --service-code lambda"
    f" --quota-code L-B99A9384 --desired-value 1000 --region {REGION}"
)
STACK_UUID = "00000000-0000-4000-8000-000000000000"
CERTIFICATE_ID = "11111111-2222-4333-8444-555555555555"
CERTIFICATE_ARN = f"arn:aws:acm:{REGION}:{ACCOUNT}:certificate/{CERTIFICATE_ID}"
OTHER_CERTIFICATE_ARN = (
    f"arn:aws:acm:{REGION}:{ACCOUNT}:certificate/66666666-7777-4888-8999-000000000000"
)
DEPLOY_ROLE_ARN = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-deploy-role-example"
# What ACM's DescribeCertificate documents for a DNS validation record, with made-up values; each
# of its name and value ends with a dot, as ACM writes them
# (https://docs.aws.amazon.com/acm/latest/APIReference/API_ResourceRecord.html).
VALIDATION_NAME = "_a79865eb4cd1a6ab990a45779b4e0b96.api.example.com."
VALIDATION_VALUE = "_424c7224e9b0146f9a8aab62e1b6c4e0.mhbtsbpdnt.acm-validations.aws."
# GitHub's "Get a repository" answer (https://docs.github.com/en/rest/repos/repos#get-a-repository),
# in a case that differs from `origin`'s, so that the key's case shows.
FORK_PATH = "repos/fork-owner/itinerarywatch"
FORK_FULL_NAME = "Fork-Owner/ItineraryWatch"
FORK_OWNER_ID = 4242
FORK_REPOSITORY_ID = 8484
WHEN = datetime(2026, 1, 1, tzinfo=UTC)
CDK = ["npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}"]
LAMBDA_NEEDED = 108
# `sha256(b"api.example.com").hexdigest()[:32]`, written out so that the derivation is pinned.
IDEMPOTENCY_TOKEN = "d0c43d3885064d9aeb470214a914a43b"  # noqa: S105 - A hash, no secret.
# A replacement's: `sha256(b"api.example.com " + OTHER_CERTIFICATE_ARN).hexdigest()[:32]`, the
# forgotten certificate's ARN taken in, so that ACM does not answer with the forgotten one for an
# hour (https://docs.aws.amazon.com/acm/latest/APIReference/API_RequestCertificate.html).
REPLACEMENT_TOKEN = "dfa6c0aacb20c981369ff52a2fecef3a"  # noqa: S105 - A hash, no secret.


def policy_arn(name: str, account: str = ACCOUNT) -> str:
    """Return the ARN of the customer-managed policy `name`."""
    return f"arn:aws:iam::{account}:policy/{name}"


BOUNDARY_ARN = policy_arn(PERMISSIONS_BOUNDARY_NAME)
EXEC_ARN = policy_arn(CFN_EXEC_POLICY_NAME)
EXEC_2_ARN = policy_arn(CFN_EXEC_2_POLICY_NAME)
EXEC_POLICIES = f"{EXEC_ARN},{EXEC_2_ARN}"


def expected_document(name: str) -> dict[str, object]:
    """Return the policy `name` as the test's owner's values render it, from the file itself.

    Written here with `re.sub` and not with `policies.py`, so that the stage's calls are checked
    against a second reading of the files.
    """
    text = (policies_directory() / f"{name}.json").read_text(encoding="utf-8")
    rendered = re.sub(
        "us-east-2|itinwatch", lambda m: REGION if m.group() == "us-east-2" else QUALIFIER, text
    )
    document = json.loads(rendered)
    assert isinstance(document, dict)
    return document


class SameJson:
    """Equal to a string of JSON that parses to `document`, whatever its spacing.

    So that a call's `PolicyDocument` is pinned by its meaning, not by how the stage spaces it.
    """

    def __init__(self, document: object) -> None:
        """Hold the document the JSON MUST parse to."""
        self.document = document

    def __eq__(self, other: object) -> bool:
        """Say whether `other` is JSON text for the document."""
        try:
            return isinstance(other, str) and json.loads(other) == self.document
        except ValueError:
            return False

    def __hash__(self) -> int:
        """Hash by nothing but the type, since equality is by parsing."""
        return 0

    def __repr__(self) -> str:
        """Show the document."""
        return f"SameJson({self.document!r})"


@dataclass
class Rig:
    """A context with every provider faked, and what a test looks at after a run."""

    context: Context
    fake: FakeAws
    runner: FakeRunner
    dns: FakeDnsWriter
    clock: FakeClock
    stream: io.StringIO

    def stub(self, service: str) -> Stubber:
        """Return the service's stubber, to queue answers on."""
        return self.fake.stubber(service)

    def lines(self) -> str:
        """Return what the stage said."""
        return self.stream.getvalue()

    def cdk_calls(self) -> list[RecordedCall]:
        """Return each call to the CDK CLI."""
        return self.runner.calls_to(*CDK)

    def record(self) -> dict[str, str | int | bool | None]:
        """Return the stage's record."""
        return self.context.record("aws")

    def saved_on_disk(self) -> SavedState:
        """Return the saved file as it is written, which a test MUST find there."""
        saved = SavedState.load(self.context.saved_path)
        assert saved is not None
        return saved


def _no_cloudflare() -> object:
    message = "The `aws` stage MUST NOT reach Cloudflare."
    raise AssertionError(message)


def make_rig(
    tmp_path: Path,
    *,
    profile: str | None = None,
    account_id: str | None = None,
    record: Mapping[str, str | int | bool | None] | None = None,
    origin: str = "https://github.com/fork-owner/itinerarywatch.git",
) -> Rig:
    """Build a context in `tmp_path`: its fork readable by the fake runner, its AWS stubbed."""
    fake = FakeAws(region=REGION)
    runner = FakeRunner()
    runner.answer(["git", "remote", "get-url", "origin"], stdout=origin + "\n")
    FakeGh(runner).api(
        FORK_PATH,
        {
            "id": FORK_REPOSITORY_ID,
            "full_name": FORK_FULL_NAME,
            "fork": True,
            "owner": {"login": "Fork-Owner", "id": FORK_OWNER_ID},
        },
    )
    runner.answer([*CDK, "bootstrap"])
    runner.answer([*CDK, "deploy"])
    dns = FakeDnsWriter()
    clock = FakeClock()
    stream = io.StringIO()
    saved = SavedState(values={}, account_id=account_id)
    if record is not None:
        saved.stages["aws"] = dict(record)
    providers = Providers(
        aws=Aws(profile, REGION, fake.session_factory),
        gh=Gh(runner),
        clerk=Clerk(runner),
        cdk=Cdk(runner),
        cloudflare=_no_cloudflare,  # type: ignore[arg-type]
    )
    context = Context(
        values=owner_values(aws_profile=profile),
        saved=saved,
        saved_path=tmp_path / "saved" / "example.com.json",
        providers=providers,
        dry_run=False,
        out=Reporter(stream),
        sleep=clock.sleep,
        monotonic=clock.monotonic,
        dns_writer_factory=dns.factory,
    )
    return Rig(context, fake, runner, dns, clock, stream)


@pytest.fixture(autouse=True)
def _in_infra(monkeypatch: pytest.MonkeyPatch) -> None:
    """Run each test from `infra/`, where `cdk.json` and `policies/` are (the CDK CLI's rule)."""
    monkeypatch.chdir(INFRA)


# -- Answers, each from the AWS API reference page cited -----------------------------------------


def client_error(  # noqa: PLR0913, PLR0917 - One answer's parts.
    stubber: Stubber,
    method: str,
    code: str,
    message: str,
    params: Mapping[str, object] | None = None,
    status: int = 400,
) -> None:
    """Queue AWS's refusal: an error `code` and `message` (each operation's "Errors" section)."""
    stubber.add_client_error(
        method,
        service_error_code=code,
        service_message=message,
        http_status_code=status,
        expected_params=dict(params) if params is not None else None,
    )


def identity(rig: Rig, account: str = ACCOUNT) -> None:
    """Queue STS's GetCallerIdentity (https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html)."""
    rig.stub("sts").add_response(
        "get_caller_identity",
        {
            "UserId": "AIDACKCEVSQ6C2EXAMPLE",
            "Account": account,
            "Arn": f"arn:aws:iam::{account}:user/example",
        },
        {},
    )


def policy_summary(name: str, default_version: str = "v1") -> dict[str, object]:
    """Return IAM's Policy structure (https://docs.aws.amazon.com/IAM/latest/APIReference/API_Policy.html)."""
    return {
        "PolicyName": name,
        "PolicyId": "ANPAEXAMPLE0000000001",
        "Arn": policy_arn(name),
        "Path": "/",
        "DefaultVersionId": default_version,
        "AttachmentCount": 0,
        "IsAttachable": True,
        "CreateDate": WHEN,
    }


def policy_exists(rig: Rig, name: str, default_version: str = "v1") -> None:
    """Queue GetPolicy's answer for a policy that exists (https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetPolicy.html)."""
    rig.stub("iam").add_response(
        "get_policy",
        {"Policy": policy_summary(name, default_version)},
        {"PolicyArn": policy_arn(name)},
    )


def policy_absent(rig: Rig, name: str) -> None:
    """Queue GetPolicy's `NoSuchEntity` (https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetPolicy.html)."""
    client_error(
        rig.stub("iam"),
        "get_policy",
        "NoSuchEntity",
        f"Policy {policy_arn(name)} was not found.",
        {"PolicyArn": policy_arn(name)},
        status=404,
    )


def policy_document_is(rig: Rig, name: str, document: object, version: str = "v1") -> None:
    """Queue GetPolicyVersion's answer, the document URL-encoded as IAM sends it.

    https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetPolicyVersion.html says the
    document is URL-encoded. botocore's `json_decode_policies` handler decodes it after the call,
    and runs on a `Stubber`'s answers too, so the stage is given a dict here, as from AWS. The
    stage's reading of a string is tested directly, in
    `test_a_url_encoded_document_string_is_read_as_its_json`.
    """
    rig.stub("iam").add_response(
        "get_policy_version",
        {
            "PolicyVersion": {
                "Document": quote(json.dumps(document)),
                "VersionId": version,
                "IsDefaultVersion": True,
                "CreateDate": WHEN,
            }
        },
        {"PolicyArn": policy_arn(name), "VersionId": version},
    )


def policy_created(rig: Rig, name: str) -> None:
    """Queue CreatePolicy's answer (https://docs.aws.amazon.com/IAM/latest/APIReference/API_CreatePolicy.html)."""
    rig.stub("iam").add_response(
        "create_policy",
        {"Policy": policy_summary(name)},
        {
            "PolicyName": name,
            "PolicyDocument": SameJson(expected_document(name)),
            "Tags": [PROJECT_TAG],
        },
    )


def stack(
    name: str,
    status: str = "CREATE_COMPLETE",
    *,
    parameters: Mapping[str, str] | None = None,
    outputs: Mapping[str, str] | None = None,
) -> dict[str, object]:
    """Return CloudFormation's Stack (https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_Stack.html)."""
    return {
        "StackName": name,
        "StackId": f"arn:aws:cloudformation:{REGION}:{ACCOUNT}:stack/{name}/{STACK_UUID}",
        "CreationTime": WHEN,
        "StackStatus": status,
        "Parameters": [
            {"ParameterKey": key, "ParameterValue": value}
            for key, value in (parameters or {}).items()
        ],
        "Outputs": [
            {"OutputKey": key, "OutputValue": value} for key, value in (outputs or {}).items()
        ],
    }


def stack_is(
    rig: Rig, name: str, status: str = "CREATE_COMPLETE", **details: Mapping[str, str]
) -> None:
    """Queue DescribeStacks' answer for a stack that exists (https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DescribeStacks.html)."""
    rig.stub("cloudformation").add_response(
        "describe_stacks",
        {"Stacks": [stack(name, status, **details)]},
        {"StackName": name},
    )


def stack_absent(rig: Rig, name: str) -> None:
    """Queue DescribeStacks' `ValidationError` for a stack that does not exist.

    CloudFormation answers a stack's name that is not there with `ValidationError` and "Stack
    with id <name> does not exist" (https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DescribeStacks.html
    and its CommonErrors page).
    """
    client_error(
        rig.stub("cloudformation"),
        "describe_stacks",
        "ValidationError",
        f"Stack with id {name} does not exist",
        {"StackName": name},
    )


def table_absent(rig: Rig) -> None:
    """Queue DescribeTable's `ResourceNotFoundException` (https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_DescribeTable.html)."""
    client_error(
        rig.stub("dynamodb"),
        "describe_table",
        "ResourceNotFoundException",
        f"Requested resource not found: Table: {DATA_TABLE_NAME} not found",
        {"TableName": DATA_TABLE_NAME},
    )


def table_exists(rig: Rig) -> None:
    """Queue DescribeTable's answer (https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_DescribeTable.html)."""
    rig.stub("dynamodb").add_response(
        "describe_table",
        {"Table": {"TableName": DATA_TABLE_NAME, "TableStatus": "ACTIVE"}},
        {"TableName": DATA_TABLE_NAME},
    )


def lambda_limit(rig: Rig, concurrent: int = 1000) -> None:
    """Queue GetAccountSettings' answer (https://docs.aws.amazon.com/lambda/latest/api/API_GetAccountSettings.html)."""
    rig.stub("lambda").add_response(
        "get_account_settings",
        {
            "AccountLimit": {
                "TotalCodeSize": 80530636800,
                "CodeSizeUnzipped": 262144000,
                "CodeSizeZipped": 52428800,
                "ConcurrentExecutions": concurrent,
                "UnreservedConcurrentExecutions": concurrent,
            },
            "AccountUsage": {"TotalCodeSize": 0, "FunctionCount": 0},
        },
        {},
    )


def nothing_of_another_instance(rig: Rig) -> None:
    """Queue the other-instance check's reads, each answered "absent", in the spec's order."""
    for name in POLICY_NAMES:
        policy_absent(rig, name)
    stack_absent(rig, DEPLOY_ROLE_STACK)
    stack_absent(rig, APP_STACK)
    table_absent(rig)


def check_passes_on_a_new_account(rig: Rig, limit: int = 1000) -> None:
    """Queue every read of `check` on a first run: the identity, the guard and the Lambda limit."""
    identity(rig)
    nothing_of_another_instance(rig)
    lambda_limit(rig, limit)


def policies_current(rig: Rig) -> None:
    """Queue the three policies, each existing with the document the stage renders."""
    for name in POLICY_NAMES:
        policy_exists(rig, name)
        policy_document_is(rig, name, expected_document(name))


def policies_created(rig: Rig) -> None:
    """Queue the three policies, each absent and then created."""
    for name in POLICY_NAMES:
        policy_absent(rig, name)
        policy_created(rig, name)


def toolkit_current(rig: Rig) -> None:
    """Queue the bootstrap's stack as left alone: complete, with the qualifier and policies."""
    stack_is(
        rig,
        TOOLKIT_STACK,
        "UPDATE_COMPLETE",
        parameters={"Qualifier": QUALIFIER, "CloudFormationExecutionPolicies": EXEC_POLICIES},
    )


def deploy_role_output(rig: Rig) -> None:
    """Queue the deploy-role stack's read for its `DeployRoleArn` output."""
    stack_is(rig, DEPLOY_ROLE_STACK, "CREATE_COMPLETE", outputs={"DeployRoleArn": DEPLOY_ROLE_ARN})


def provider_from_the_list(rig: Rig, *, existed: bool) -> None:
    """Queue the provider decision with no stack: the providers' list names GitHub's, or not.

    https://docs.aws.amazon.com/IAM/latest/APIReference/API_ListOpenIDConnectProviders.html
    """
    stack_absent(rig, DEPLOY_ROLE_STACK)
    arns = [f"arn:aws:iam::{ACCOUNT}:oidc-provider/oidc.example.com"]
    if existed:
        arns.append(f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}")
    rig.stub("iam").add_response(
        "list_open_id_connect_providers",
        {"OpenIDConnectProviderList": [{"Arn": arn} for arn in arns]},
        {},
    )


def role_summary() -> dict[str, object]:
    """Return IAM's Role structure (https://docs.aws.amazon.com/IAM/latest/APIReference/API_Role.html)."""
    return {
        "Path": "/aws-service-role/ops.apigateway.amazonaws.com/",
        "RoleName": SERVICE_LINKED_ROLE,
        "RoleId": "AROAEXAMPLE000000001",
        "Arn": (
            f"arn:aws:iam::{ACCOUNT}:role/aws-service-role/ops.apigateway.amazonaws.com/"
            f"{SERVICE_LINKED_ROLE}"
        ),
        "CreateDate": WHEN,
    }


def service_role_exists(rig: Rig) -> None:
    """Queue GetRole's answer (https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetRole.html)."""
    rig.stub("iam").add_response(
        "get_role", {"Role": role_summary()}, {"RoleName": SERVICE_LINKED_ROLE}
    )


def service_role_absent(rig: Rig) -> None:
    """Queue GetRole's `NoSuchEntity` (https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetRole.html)."""
    client_error(
        rig.stub("iam"),
        "get_role",
        "NoSuchEntity",
        f"The role with name {SERVICE_LINKED_ROLE} cannot be found.",
        {"RoleName": SERVICE_LINKED_ROLE},
        status=404,
    )


def service_role_created(rig: Rig) -> None:
    """Queue CreateServiceLinkedRole's answer (https://docs.aws.amazon.com/IAM/latest/APIReference/API_CreateServiceLinkedRole.html)."""
    rig.stub("iam").add_response(
        "create_service_linked_role",
        {"Role": role_summary()},
        {"AWSServiceName": "ops.apigateway.amazonaws.com"},
    )


def certificate_detail(
    status: str = "PENDING_VALIDATION",
    *,
    record: bool = True,
    reason: str | None = None,
    arn: str = CERTIFICATE_ARN,
) -> dict[str, object]:
    """Return ACM's CertificateDetail (https://docs.aws.amazon.com/acm/latest/APIReference/API_CertificateDetail.html).

    Its `DomainValidationOptions` hold a `ResourceRecord` once ACM has made one
    (https://docs.aws.amazon.com/acm/latest/APIReference/API_DomainValidation.html).
    """
    option: dict[str, object] = {
        "DomainName": API_DOMAIN,
        "ValidationDomain": API_DOMAIN,
        "ValidationStatus": status if status != "ISSUED" else "SUCCESS",
        "ValidationMethod": "DNS",
    }
    if record:
        option["ResourceRecord"] = {
            "Name": VALIDATION_NAME,
            "Type": "CNAME",
            "Value": VALIDATION_VALUE,
        }
    detail: dict[str, object] = {
        "CertificateArn": arn,
        "DomainName": API_DOMAIN,
        "Status": status,
        "DomainValidationOptions": [option],
    }
    if reason is not None:
        detail["FailureReason"] = reason
    return detail


def certificate_described(
    rig: Rig,
    status: str = "PENDING_VALIDATION",
    *,
    record: bool = True,
    reason: str | None = None,
    arn: str = CERTIFICATE_ARN,
) -> None:
    """Queue DescribeCertificate's answer (https://docs.aws.amazon.com/acm/latest/APIReference/API_DescribeCertificate.html)."""
    rig.stub("acm").add_response(
        "describe_certificate",
        {"Certificate": certificate_detail(status, record=record, reason=reason, arn=arn)},
        {"CertificateArn": arn},
    )


def certificate_listed(
    rig: Rig,
    summaries: Sequence[tuple[str, str]],
    *,
    page_in: str | None = None,
    page_out: str | None = None,
) -> None:
    """Queue ListCertificates' answer, each summary an ARN and a domain.

    https://docs.aws.amazon.com/acm/latest/APIReference/API_ListCertificates.html
    """
    params: dict[str, object] = {"CertificateStatuses": ["PENDING_VALIDATION", "ISSUED"]}
    if page_in is not None:
        params["NextToken"] = page_in
    answer: dict[str, object] = {
        "CertificateSummaryList": [
            {"CertificateArn": arn, "DomainName": domain} for arn, domain in summaries
        ]
    }
    if page_out is not None:
        answer["NextToken"] = page_out
    rig.stub("acm").add_response("list_certificates", answer, params)


def certificate_tags(rig: Rig, arn: str, *, project: str | None) -> None:
    """Queue ListTagsForCertificate's answer (https://docs.aws.amazon.com/acm/latest/APIReference/API_ListTagsForCertificate.html)."""
    tags = [{"Key": "owner", "Value": "example"}]
    if project is not None:
        tags.append({"Key": "project", "Value": project})
    rig.stub("acm").add_response(
        "list_tags_for_certificate", {"Tags": tags}, {"CertificateArn": arn}
    )


def certificate_requested(rig: Rig, token: str = IDEMPOTENCY_TOKEN) -> None:
    """Queue RequestCertificate's answer (https://docs.aws.amazon.com/acm/latest/APIReference/API_RequestCertificate.html).

    Its `IdempotencyToken` is pinned: by default a first request's, the first 32 hexadecimal
    characters of the API domain's SHA-256, within the page's limit of 32 word characters.
    """
    rig.stub("acm").add_response(
        "request_certificate",
        {"CertificateArn": CERTIFICATE_ARN},
        {
            "DomainName": API_DOMAIN,
            "ValidationMethod": "DNS",
            "IdempotencyToken": token,
            "Tags": [PROJECT_TAG],
        },
    )


def certificate_new_and_issued(rig: Rig, token: str = IDEMPOTENCY_TOKEN) -> None:
    """Queue a certificate found nowhere, requested with `token`, its record read, then `ISSUED`."""
    certificate_listed(rig, [])
    certificate_requested(rig, token)
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "ISSUED")


def certificate_known_and_issued(rig: Rig) -> None:
    """Queue a certificate found by the record: found, its record read, and `ISSUED`.

    The spec reads each of the three steps (find, validation record, `ISSUED`) as its own
    DescribeCertificate.
    """
    for _ in range(3):
        certificate_described(rig, "ISSUED")


def fork_and_cdk_calls(
    *, provider_existed: bool = False, profile: str | None = None
) -> list[list[str]]:
    """Return the runner's calls of a run that bootstraps and deploys, as argument lists.

    With a profile, both CDK calls end in `--profile <name>`: the CDK CLI ranks exported AWS keys
    above `AWS_PROFILE`, so the flag is what makes it act as the account the guard checked.
    """
    profile_args = ["--profile", profile] if profile is not None else []
    deploy = [
        *CDK,
        "deploy",
        DEPLOY_ROLE_STACK,
        "--exclusively",
        "--toolkit-stack-name",
        TOOLKIT_STACK,
        "--require-approval",
        "never",
    ]
    if provider_existed:
        deploy += ["-c", "githubOidcProviderExists=true"]
    deploy += profile_args
    return [
        ["git", "remote", "get-url", "origin"],
        ["gh", "api", "--method", "GET", FORK_PATH],
        [
            *CDK,
            "bootstrap",
            f"aws://{ACCOUNT}/{REGION}",
            "--qualifier",
            QUALIFIER,
            "--toolkit-stack-name",
            TOOLKIT_STACK,
            "--cloudformation-execution-policies",
            EXEC_ARN,
            "--cloudformation-execution-policies",
            EXEC_2_ARN,
            "--tags",
            "project=itinerarywatch",
            *profile_args,
        ],
        deploy,
    ]


def calls(rig: Rig) -> list[list[str]]:
    """Return every call the runner was given, as argument lists."""
    return [list(call.args) for call in rig.runner.calls]


def expected_instance() -> dict[str, object]:
    """Return `ITINERARYWATCH_INSTANCE` as docs/setup-by-hand.md 2.1 builds it for the role."""
    return derive_instance(
        owner_values(),
        replace(
            PLACEHOLDER_DERIVED,
            github_repository=FORK_FULL_NAME,
            github_owner_id=str(FORK_OWNER_ID),
            github_repository_id=str(FORK_REPOSITORY_ID),
        ),
    )


# -- The stage's frame ---------------------------------------------------------------------------


def test_the_stage_is_named_aws_and_its_words_start_with_a_capital() -> None:
    """The frame finds it as `STAGE`, named `aws`, with a summary and a description."""
    assert STAGE.name == "aws"
    assert STAGE.summary[0].isupper()
    assert STAGE.description[0].isupper()


def test_plan_names_each_step_and_calls_no_provider(tmp_path: Path) -> None:
    """The plan reads nothing: no AWS answer is queued and no command is answered."""
    rig = make_rig(tmp_path)
    lines = STAGE.plan(rig.context)
    text = "\n".join(lines)
    assert len(lines) >= 6  # noqa: PLR2004 - One line for each step of `run`.
    for name in POLICY_NAMES:
        assert name in text
    assert TOOLKIT_STACK in text
    assert QUALIFIER in text
    assert REGION in text
    assert API_DOMAIN in text
    assert_lines_capitalized(text)
    assert rig.runner.calls == []
    assert rig.dns.writes == []
    rig.fake.assert_no_pending()


# -- check ---------------------------------------------------------------------------------------


def test_check_passes_on_a_first_run_and_only_reads(tmp_path: Path) -> None:
    """The spec's order, with no other stage run: every answer is a read, and none is a write."""
    rig = make_rig(tmp_path)
    check_passes_on_a_new_account(rig)
    STAGE.check(rig.context)
    rig.fake.assert_no_pending()
    assert rig.runner.calls == []
    assert rig.dns.writes == []
    assert "service-quotas" not in {service for service, _ in rig.fake.stubbers}
    assert not rig.context.saved_path.exists()
    assert rig.context.saved.account_id is None


def test_check_reads_the_other_instance_check_with_a_stack_deleted_as_absent(
    tmp_path: Path,
) -> None:
    """A stack in `DELETE_COMPLETE` is gone: it is not another instance's."""
    rig = make_rig(tmp_path)
    identity(rig)
    for name in POLICY_NAMES:
        policy_absent(rig, name)
    stack_is(rig, DEPLOY_ROLE_STACK, "DELETE_COMPLETE")
    stack_is(rig, APP_STACK, "DELETE_COMPLETE")
    table_absent(rig)
    lambda_limit(rig)
    STAGE.check(rig.context)
    rig.fake.assert_no_pending()


@pytest.mark.parametrize("missing", ["cdk.json", "policies"])
def test_check_refuses_when_not_run_from_infra_with_exit_3(
    missing: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A directory without `cdk.json` or without `policies/` is refused before any AWS call.

    The CDK CLI reads `cdk.json` from the current directory.
    """
    work = tmp_path / "elsewhere"
    work.mkdir()
    if missing != "cdk.json":
        (work / "cdk.json").write_text("{}", encoding="utf-8")
    if missing != "policies":
        (work / "policies").mkdir()
    monkeypatch.chdir(work)
    rig = make_rig(tmp_path)
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    assert "infra/" in str(refusal.value)
    assert str(refusal.value)[0].isupper()
    rig.fake.assert_no_pending()


def test_check_passes_from_a_directory_holding_cdk_json_and_policies(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """What the CDK CLI needs is `cdk.json` and `policies/` here, not the directory's name."""
    work = tmp_path / "clone-infra"
    work.mkdir()
    (work / "cdk.json").write_text("{}", encoding="utf-8")
    (work / "policies").mkdir()
    monkeypatch.chdir(work)
    rig = make_rig(tmp_path)
    check_passes_on_a_new_account(rig)
    STAGE.check(rig.context)
    rig.fake.assert_no_pending()


@pytest.mark.parametrize("profile", [None, PROFILE, "my profile"])
@pytest.mark.parametrize(
    "error",
    [
        NoCredentialsError(),
        ProfileNotFound(profile=PROFILE),
        TokenRetrievalError(provider="sso", error_msg="The token is expired."),
        SSOTokenLoadError(error_msg="The token is not there."),
    ],
    ids=["no-credentials", "profile-not-found", "token-retrieval", "sso-token"],
)
def test_check_refuses_a_sign_in_that_fails_naming_the_profile_with_exit_3(
    error: Exception, profile: str | None, tmp_path: Path
) -> None:
    """The identity cannot be read: the owner is told which profile to sign in to."""
    rig = make_rig(tmp_path, profile=profile)

    def raiser(**_: object) -> None:
        raise error

    sts = rig.stub("sts")
    sts.add_response("get_caller_identity", {}, {})  # Never reached: the handler raises first.
    rig.fake.client("sts").meta.events.register_first(
        "before-parameter-build.sts.GetCallerIdentity", raiser
    )
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    message = str(refusal.value)
    if profile is None:
        assert "default profile" in message
    else:
        # Quoted where a shell would split it, so that the line can be pasted.
        shown = f"'{profile}'" if " " in profile else profile
        assert f"`aws sso login --profile {shown}`" in message
    assert "again" in message


@pytest.mark.parametrize("profile", [None, PROFILE])
def test_check_refuses_an_expired_sign_in_from_aws_naming_the_profile(
    profile: str | None, tmp_path: Path
) -> None:
    """AWS's own refusal of the identity (an expired token) is a failed sign-in, exit 3."""
    rig = make_rig(tmp_path, profile=profile)
    client_error(
        rig.stub("sts"),
        "get_caller_identity",
        "ExpiredToken",
        "The security token included in the request is expired",
        {},
        status=403,
    )
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    assert (profile or "default profile") in str(refusal.value)
    rig.fake.assert_no_pending()


def test_check_refuses_another_account_than_the_saved_one_naming_both(tmp_path: Path) -> None:
    """D168: an instance set up in one account is never carried on in another."""
    rig = make_rig(tmp_path, account_id=OTHER_ACCOUNT)
    identity(rig)
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    message = str(refusal.value)
    assert ACCOUNT in message
    assert OTHER_ACCOUNT in message
    assert "profile" in message
    rig.fake.assert_no_pending()


def test_check_refuses_a_new_account_holding_another_instances_resources(tmp_path: Path) -> None:
    """A policy, a stack and the table of another instance: each found is named, none else."""
    rig = make_rig(tmp_path)
    identity(rig)
    policy_exists(rig, PERMISSIONS_BOUNDARY_NAME)
    policy_absent(rig, CFN_EXEC_POLICY_NAME)
    policy_absent(rig, CFN_EXEC_2_POLICY_NAME)
    stack_absent(rig, DEPLOY_ROLE_STACK)
    stack_is(rig, APP_STACK)
    table_exists(rig)
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    message = str(refusal.value)
    assert PERMISSIONS_BOUNDARY_NAME in message
    assert APP_STACK in message
    assert DATA_TABLE_NAME in message
    assert CFN_EXEC_POLICY_NAME not in message
    assert DEPLOY_ROLE_STACK not in message
    assert "account of its own" in message
    rig.fake.assert_no_pending()


@pytest.mark.parametrize("which", ["policy", "stack", "table"])
def test_check_refuses_on_any_one_other_instance_resource(which: str, tmp_path: Path) -> None:
    """Any one of the three kinds is enough, and it is the one named."""
    rig = make_rig(tmp_path)
    identity(rig)
    for name in POLICY_NAMES:
        if which == "policy" and name == CFN_EXEC_2_POLICY_NAME:
            policy_exists(rig, name)
        else:
            policy_absent(rig, name)
    if which == "stack":
        stack_is(rig, DEPLOY_ROLE_STACK)
    else:
        stack_absent(rig, DEPLOY_ROLE_STACK)
    stack_absent(rig, APP_STACK)
    if which == "table":
        table_exists(rig)
    else:
        table_absent(rig)
    with pytest.raises(CheckRefused) as refusal:
        STAGE.check(rig.context)
    named = {"policy": CFN_EXEC_2_POLICY_NAME, "stack": DEPLOY_ROLE_STACK, "table": DATA_TABLE_NAME}
    assert named[which] in str(refusal.value)
    rig.fake.assert_no_pending()


def test_check_does_not_refuse_the_instances_own_resources_once_its_account_is_saved(
    tmp_path: Path,
) -> None:
    """D179: with this account in the record, its resources are its own: no other-instance read."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    identity(rig)
    lambda_limit(rig)
    STAGE.check(rig.context)
    rig.fake.assert_no_pending()  # Nothing else was queued, so nothing else was read.


def test_check_stops_the_lambda_limit_below_108_for_the_owner_with_exit_5(tmp_path: Path) -> None:
    """The message gives the limit, the need and the exact command; no Service Quotas call."""
    rig = make_rig(tmp_path)
    check_passes_on_a_new_account(rig, limit=107)
    with pytest.raises(WaitingOnOwner) as waiting:
        STAGE.check(rig.context)
    assert waiting.value.code is ExitCode.WAITING_ON_OWNER
    assert waiting.value.step == "lambda-limit"
    message = str(waiting.value)
    assert "107" in message
    assert str(LAMBDA_NEEDED) in message
    assert QUOTA_COMMAND in message
    assert "--profile" not in message
    assert "hours" in message
    assert "service-quotas" not in {service for service, _ in rig.fake.stubbers}
    rig.fake.assert_no_pending()


def test_check_gives_the_lambda_command_the_profile_when_one_is_set(tmp_path: Path) -> None:
    """With a profile set, the command names it."""
    rig = make_rig(tmp_path, profile=PROFILE, account_id=ACCOUNT)
    identity(rig)
    lambda_limit(rig, 10)
    with pytest.raises(WaitingOnOwner) as waiting:
        STAGE.check(rig.context)
    message = str(waiting.value)
    assert f"--profile {PROFILE}" in message
    assert "aws service-quotas request-service-quota-increase --service-code lambda" in message
    assert "--quota-code L-B99A9384 --desired-value 1000" in message
    assert f"--region {REGION}" in message


def test_check_passes_at_a_limit_of_exactly_108(tmp_path: Path) -> None:
    """The stack reserves 108, and Lambda needs 100 unreserved besides: 108 is enough."""
    rig = make_rig(tmp_path)
    check_passes_on_a_new_account(rig, limit=108)
    STAGE.check(rig.context)
    rig.fake.assert_no_pending()


def test_check_gives_an_aws_refusal_as_exit_6_with_its_words(tmp_path: Path) -> None:
    """A refusal that is not an expected "not found" ends the command with AWS's own words."""
    rig = make_rig(tmp_path)
    identity(rig)
    client_error(
        rig.stub("iam"),
        "get_policy",
        "AccessDenied",
        "User is not authorized to perform: iam:GetPolicy",
        {"PolicyArn": BOUNDARY_ARN},
        status=403,
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "AWS"
    assert "AccessDenied" in refusal.value.words
    assert "User is not authorized to perform: iam:GetPolicy" in refusal.value.words


def test_check_gives_the_lambda_reads_refusal_as_exit_6(tmp_path: Path) -> None:
    """The same for the Lambda limit's read."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    identity(rig)
    client_error(
        rig.stub("lambda"),
        "get_account_settings",
        "AccessDeniedException",
        "User is not authorized to perform: lambda:GetAccountSettings",
        {},
        status=403,
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.check(rig.context)
    assert "AccessDeniedException" in refusal.value.words


def endpoint_unreachable(rig: Rig, service: str, method: str, url: str) -> None:
    """Make the service's `method` fail as botocore does when it cannot reach the endpoint."""

    def unreachable(**_kwargs: object) -> None:
        raise EndpointConnectionError(endpoint_url=url)

    setattr(rig.fake.client(service), method, unreachable)


def test_botocores_own_failure_in_a_step_is_exit_6_naming_its_class(tmp_path: Path) -> None:
    """`EndpointConnectionError` is AWS's refusal of the step, with its class and words."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    identity(rig)
    endpoint_unreachable(
        rig, "lambda", "get_account_settings", "https://lambda.eu-west-1.amazonaws.com/"
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "AWS"
    assert refusal.value.step == "lambda-limit"
    assert refusal.value.words.startswith("EndpointConnectionError: ")
    assert "lambda.eu-west-1.amazonaws.com" in refusal.value.words
    rig.fake.assert_no_pending()


def test_botocores_own_failure_reading_the_identity_is_exit_6(tmp_path: Path) -> None:
    """The identity's read is a step too: `identity`, and not a sign-in to fix."""
    rig = make_rig(tmp_path)
    endpoint_unreachable(rig, "sts", "get_caller_identity", "https://sts.eu-west-1.amazonaws.com/")
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.check(rig.context)
    assert refusal.value.step == "identity"
    assert "EndpointConnectionError" in refusal.value.words


# -- run, a first time ---------------------------------------------------------------------------


def queue_first_run(rig: Rig, *, provider_existed: bool = False) -> None:
    """Queue `run`'s own calls on a new account, in the spec's per-client order."""
    identity(rig)
    nothing_of_another_instance(rig)
    policies_created(rig)
    stack_absent(rig, TOOLKIT_STACK)
    provider_from_the_list(rig, existed=provider_existed)
    deploy_role_output(rig)
    service_role_absent(rig)
    service_role_created(rig)
    certificate_new_and_issued(rig)


def test_a_first_run_makes_everything_in_the_specs_order(tmp_path: Path) -> None:
    """Every call of the spec, the CDK CLI's exact arguments and the fork's keys in its env."""
    rig = make_rig(tmp_path)
    check_passes_on_a_new_account(rig)
    queue_first_run(rig)
    deployed_with_record: list[object] = []

    def deploy(_call: RecordedCall) -> CommandResult:
        # The provider decision MUST be saved before the deploy that may make the provider.
        deployed_with_record.append(rig.saved_on_disk().stages["aws"].get("oidc_provider_existed"))
        return CommandResult(0, "", "")

    rig.runner.answer([*CDK, "deploy"], deploy)

    STAGE.check(rig.context)
    assert rig.runner.calls == []  # `check` does not read the fork.
    STAGE.run(rig.context)

    rig.fake.assert_no_pending()
    assert calls(rig) == fork_and_cdk_calls()
    assert deployed_with_record == [False]
    assert rig.dns.writes == [
        DnsWrite(
            VALIDATION_NAME.removesuffix("."),
            "CNAME",
            VALIDATION_VALUE.removesuffix("."),
            "certificate-validation",
        )
    ]
    # The record, and the account the first run records (D168).
    assert rig.record() == {
        "oidc_provider_existed": False,
        "deploy_role_arn": DEPLOY_ROLE_ARN,
        "certificate_arn": CERTIFICATE_ARN,
        "api_certificate_id": CERTIFICATE_ID,
    }
    assert rig.context.saved.account_id == ACCOUNT
    saved = rig.saved_on_disk()
    assert saved.account_id == ACCOUNT
    assert saved.stages["aws"] == rig.record()
    # Each step said a line, each starting with a capital.
    assert rig.lines().count("\n") >= 6  # noqa: PLR2004
    assert_lines_capitalized(rig.lines())


def test_the_cdk_cli_is_given_the_region_the_fork_and_no_profile_when_none_is_set(
    tmp_path: Path,
) -> None:
    """Both CDK calls get the region twice and `ITINERARYWATCH_INSTANCE` with the fork's keys."""
    rig = make_rig(tmp_path)
    queue_first_run(rig)
    STAGE.run(rig.context)
    bootstrap, deploy = rig.cdk_calls()
    for call in (bootstrap, deploy):
        assert call.env is not None
        assert call.env["AWS_REGION"] == REGION
        assert call.env["AWS_DEFAULT_REGION"] == REGION
        assert "AWS_PROFILE" not in call.env
        assert json.loads(call.env["ITINERARYWATCH_INSTANCE"]) == expected_instance()
        assert call.stdin in (None, "")
    instance = json.loads(str(deploy.env and deploy.env["ITINERARYWATCH_INSTANCE"]))
    assert instance["githubRepository"] == FORK_FULL_NAME
    assert instance["githubOwnerId"] == str(FORK_OWNER_ID)
    assert instance["githubRepositoryId"] == str(FORK_REPOSITORY_ID)


def test_the_cdk_cli_is_given_the_profile_when_one_is_set(tmp_path: Path) -> None:
    """`AWS_PROFILE` and `--profile` are the owner's profile, for both calls, exactly."""
    rig = make_rig(tmp_path, profile=PROFILE)
    queue_first_run(rig)
    STAGE.run(rig.context)
    assert calls(rig) == fork_and_cdk_calls(profile=PROFILE)
    for call in rig.cdk_calls():
        assert call.env is not None
        assert call.env["AWS_PROFILE"] == PROFILE
    assert rig.fake.profiles == [PROFILE]
    rig.fake.assert_no_pending()


def test_the_cdk_cli_is_given_no_profile_flag_when_none_is_set(tmp_path: Path) -> None:
    """With boto3's default chain, the CDK CLI's own default chain is the same one."""
    rig = make_rig(tmp_path)
    queue_first_run(rig)
    STAGE.run(rig.context)
    for call in rig.cdk_calls():
        assert "--profile" not in call.args


def test_the_bootstrap_has_no_custom_permissions_boundary(tmp_path: Path) -> None:
    """docs/setup-by-hand.md 2.7: the boundary is on the app's roles, not on the bootstrap's."""
    rig = make_rig(tmp_path)
    queue_first_run(rig)
    STAGE.run(rig.context)
    bootstrap = rig.cdk_calls()[0]
    assert "--custom-permissions-boundary" not in bootstrap.args


def test_run_refuses_a_new_account_holding_another_instance_before_it_makes_anything(
    tmp_path: Path,
) -> None:
    """`run` guards again: it never relies on `check` having run."""
    rig = make_rig(tmp_path)
    identity(rig)
    policy_absent(rig, PERMISSIONS_BOUNDARY_NAME)
    policy_absent(rig, CFN_EXEC_POLICY_NAME)
    policy_absent(rig, CFN_EXEC_2_POLICY_NAME)
    stack_absent(rig, DEPLOY_ROLE_STACK)
    stack_absent(rig, APP_STACK)
    table_exists(rig)
    with pytest.raises(CheckRefused):
        STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.runner.calls == []
    assert rig.context.saved.account_id is None


def test_run_refuses_another_account_than_the_saved_one(tmp_path: Path) -> None:
    """`run` too reads the identity first, and stops on another account with nothing made."""
    rig = make_rig(tmp_path, account_id=OTHER_ACCOUNT)
    identity(rig)
    with pytest.raises(CheckRefused):
        STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.runner.calls == []


def test_run_stops_before_the_policies_when_the_fork_is_the_upstream(tmp_path: Path) -> None:
    """The fork is read right after the guard: the upstream as origin stops `run` there."""
    rig = make_rig(
        tmp_path,
        account_id=ACCOUNT,
        origin="https://github.com/SixbucksSolutions/ItineraryWatch.git",
    )
    FakeGh(rig.runner).api(
        "repos/SixbucksSolutions/ItineraryWatch",
        {
            "id": 1,
            "full_name": "SixbucksSolutions/ItineraryWatch",
            "fork": False,
            "owner": {"id": 2},
        },
    )
    identity(rig)
    with pytest.raises(CheckRefused):
        STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.cdk_calls() == []


def test_run_refused_at_the_fork_on_a_new_account_records_no_account(tmp_path: Path) -> None:
    """The account is recorded just before the first write: a refused fork fixes none (D168)."""
    rig = make_rig(tmp_path, origin="https://gitlab.com/example-owner/itinerarywatch.git")
    identity(rig)
    nothing_of_another_instance(rig)
    with pytest.raises(CheckRefused):
        STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.context.saved.account_id is None
    assert not rig.context.saved_path.exists()


def test_run_records_the_account_before_its_first_write(tmp_path: Path) -> None:
    """A first run whose first `CreatePolicy` is refused has already saved the account."""
    rig = make_rig(tmp_path)
    identity(rig)
    nothing_of_another_instance(rig)
    policy_absent(rig, PERMISSIONS_BOUNDARY_NAME)
    client_error(
        rig.stub("iam"),
        "create_policy",
        "LimitExceeded",
        "Cannot exceed quota for PoliciesPerAccount: 1500",
        status=409,
    )
    with pytest.raises(ProviderRefused):
        STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.saved_on_disk().account_id == ACCOUNT


# -- run, the policies ---------------------------------------------------------------------------


def run_to_the_policies(rig: Rig) -> None:
    """Queue the guard on the instance's own account, to go straight to the policies."""
    identity(rig)


def finish_after_the_policies(rig: Rig) -> None:
    """Queue every step after the policies as already right, so that a test can run to the end."""
    toolkit_current(rig)
    provider_from_the_list(rig, existed=True)
    deploy_role_output(rig)
    service_role_exists(rig)
    certificate_new_and_issued(rig)


def test_a_policy_that_differs_with_five_versions_deletes_the_oldest_that_is_not_the_default(
    tmp_path: Path,
) -> None:
    """IAM keeps five versions: the oldest by `CreateDate` that is not the default goes first."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    run_to_the_policies(rig)
    iam = rig.stub("iam")
    policy_exists(rig, PERMISSIONS_BOUNDARY_NAME)
    policy_document_is(rig, PERMISSIONS_BOUNDARY_NAME, expected_document(PERMISSIONS_BOUNDARY_NAME))
    policy_exists(rig, CFN_EXEC_POLICY_NAME, default_version="v3")
    policy_document_is(rig, CFN_EXEC_POLICY_NAME, {"Version": "2012-10-17", "Statement": []}, "v3")
    arn = policy_arn(CFN_EXEC_POLICY_NAME)
    # v3 is the default and the oldest; v2 is the oldest that is not. The list is not in date order.
    dates = {"v1": 3, "v2": 2, "v3": 1, "v4": 4, "v5": 5}
    iam.add_response(
        "list_policy_versions",
        {
            "Versions": [
                {
                    "VersionId": version,
                    "IsDefaultVersion": version == "v3",
                    "CreateDate": datetime(2026, 1, day, tzinfo=UTC),
                }
                for version, day in dates.items()
            ],
            "IsTruncated": False,
        },
        {"PolicyArn": arn},
    )
    iam.add_response("delete_policy_version", {}, {"PolicyArn": arn, "VersionId": "v2"})
    iam.add_response(
        "create_policy_version",
        {"PolicyVersion": {"VersionId": "v6", "IsDefaultVersion": True, "CreateDate": WHEN}},
        {
            "PolicyArn": arn,
            "PolicyDocument": SameJson(expected_document(CFN_EXEC_POLICY_NAME)),
            "SetAsDefault": True,
        },
    )
    policy_exists(rig, CFN_EXEC_2_POLICY_NAME)
    policy_document_is(rig, CFN_EXEC_2_POLICY_NAME, expected_document(CFN_EXEC_2_POLICY_NAME))
    finish_after_the_policies(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_a_policy_that_differs_with_fewer_than_five_versions_deletes_none(tmp_path: Path) -> None:
    """With room for another version nothing is deleted: the new one is made the default."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    run_to_the_policies(rig)
    iam = rig.stub("iam")
    for name in POLICY_NAMES:
        policy_exists(rig, name)
        if name == CFN_EXEC_2_POLICY_NAME:
            policy_document_is(rig, name, {"Version": "2012-10-17", "Statement": []})
            arn = policy_arn(name)
            iam.add_response(
                "list_policy_versions",
                {
                    "Versions": [
                        {"VersionId": "v1", "IsDefaultVersion": True, "CreateDate": WHEN},
                        {"VersionId": "v2", "IsDefaultVersion": False, "CreateDate": WHEN},
                    ],
                    "IsTruncated": False,
                },
                {"PolicyArn": arn},
            )
            iam.add_response(
                "create_policy_version",
                {
                    "PolicyVersion": {
                        "VersionId": "v3",
                        "IsDefaultVersion": True,
                        "CreateDate": WHEN,
                    }
                },
                {
                    "PolicyArn": arn,
                    "PolicyDocument": SameJson(expected_document(name)),
                    "SetAsDefault": True,
                },
            )
        else:
            policy_document_is(rig, name, expected_document(name))
    finish_after_the_policies(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()  # No `delete_policy_version` was queued, so none was made.


def test_a_policy_with_the_same_document_in_other_spacing_and_order_is_left_alone(
    tmp_path: Path,
) -> None:
    """The comparison is of parsed JSON: IAM's spacing and key order do not make a new version."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    run_to_the_policies(rig)
    for name in POLICY_NAMES:
        policy_exists(rig, name)
        document = expected_document(name)
        reordered = dict(reversed(list(document.items())))
        rig.stub("iam").add_response(
            "get_policy_version",
            {
                "PolicyVersion": {
                    "Document": quote(json.dumps(reordered, indent=4)),
                    "VersionId": "v1",
                    "IsDefaultVersion": True,
                    "CreateDate": WHEN,
                }
            },
            {"PolicyArn": policy_arn(name), "VersionId": "v1"},
        )
    finish_after_the_policies(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_a_url_encoded_document_string_is_read_as_its_json() -> None:
    """`_document`'s string branch: URL-decoded, then parsed; a dict is returned as it is."""
    document = expected_document(CFN_EXEC_POLICY_NAME)
    assert _document(quote(json.dumps(document))) == document
    assert _document(document) is document
    assert _document("not%20JSON") == "not%20JSON"


def test_a_policy_is_read_at_its_default_version(tmp_path: Path) -> None:
    """`GetPolicyVersion` is asked for `Policy.DefaultVersionId`, whatever it is."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    run_to_the_policies(rig)
    for name in POLICY_NAMES:
        policy_exists(rig, name, default_version="v7")
        policy_document_is(rig, name, expected_document(name), version="v7")
    finish_after_the_policies(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_an_aws_refusal_while_making_a_policy_is_exit_6_with_its_words(tmp_path: Path) -> None:
    """A refusal of `CreatePolicy` ends the command with the step and AWS's own message."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    run_to_the_policies(rig)
    policy_absent(rig, PERMISSIONS_BOUNDARY_NAME)
    client_error(
        rig.stub("iam"),
        "create_policy",
        "AccessDenied",
        "User is not authorized to perform: iam:CreatePolicy",
        None,
        status=403,
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "AWS"
    assert "AccessDenied" in refusal.value.words
    assert "User is not authorized to perform: iam:CreatePolicy" in refusal.value.words
    assert rig.runner.calls_to(*CDK) == []


# -- run, the bootstrap --------------------------------------------------------------------------


def after_policies_up_to_the_bootstrap(rig: Rig) -> None:
    """Queue the guard on the instance's own account and the three policies as current."""
    identity(rig)
    policies_current(rig)


def finish_after_the_bootstrap(rig: Rig, *, provider_existed: bool = True) -> None:
    """Queue every step after the bootstrap as already right."""
    provider_from_the_list(rig, existed=provider_existed)
    deploy_role_output(rig)
    service_role_exists(rig)
    certificate_new_and_issued(rig)


def test_a_bootstrap_that_exists_with_the_qualifier_and_policies_is_left_alone(
    tmp_path: Path,
) -> None:
    """`UPDATE_COMPLETE` with both parameters right: no bootstrap, the deploy still runs."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    after_policies_up_to_the_bootstrap(rig)
    toolkit_current(rig)
    finish_after_the_bootstrap(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert [call[3] for call in calls(rig) if call[:3] == CDK] == ["deploy"]


@pytest.mark.parametrize("status", ["CREATE_COMPLETE", "UPDATE_COMPLETE"])
def test_either_complete_status_leaves_the_bootstrap_alone(status: str, tmp_path: Path) -> None:
    """The two statuses the spec names."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    after_policies_up_to_the_bootstrap(rig)
    stack_is(
        rig,
        TOOLKIT_STACK,
        status,
        parameters={"Qualifier": QUALIFIER, "CloudFormationExecutionPolicies": EXEC_POLICIES},
    )
    finish_after_the_bootstrap(rig)
    STAGE.run(rig.context)
    assert [call[3] for call in calls(rig) if call[:3] == CDK] == ["deploy"]


@pytest.mark.parametrize(
    "parameters",
    [
        {"Qualifier": "other", "CloudFormationExecutionPolicies": EXEC_POLICIES},
        {"Qualifier": QUALIFIER, "CloudFormationExecutionPolicies": EXEC_ARN},
        {"Qualifier": QUALIFIER, "CloudFormationExecutionPolicies": f"{EXEC_2_ARN},{EXEC_ARN}"},
        {
            "Qualifier": QUALIFIER,
            "CloudFormationExecutionPolicies": "arn:aws:iam::aws:policy/AdministratorAccess",
        },
        {"Qualifier": QUALIFIER},
    ],
    ids=["qualifier", "one-policy", "other-order", "administrator-access", "no-policies"],
)
def test_a_bootstrap_with_other_parameters_is_run_again(
    parameters: dict[str, str], tmp_path: Path
) -> None:
    """A toolkit stack whose qualifier or execution policies differ is bootstrapped again."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    after_policies_up_to_the_bootstrap(rig)
    stack_is(rig, TOOLKIT_STACK, "CREATE_COMPLETE", parameters=parameters)
    finish_after_the_bootstrap(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert [call[3] for call in calls(rig) if call[:3] == CDK] == ["bootstrap", "deploy"]


@pytest.mark.parametrize(
    "status", ["CREATE_IN_PROGRESS", "UPDATE_IN_PROGRESS", "ROLLBACK_IN_PROGRESS"]
)
def test_a_bootstrap_still_in_progress_waits_on_the_world_with_exit_4(
    status: str, tmp_path: Path
) -> None:
    """A status ending in `_IN_PROGRESS` is waited on, and nothing after it is done."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    after_policies_up_to_the_bootstrap(rig)
    stack_is(rig, TOOLKIT_STACK, status)
    with pytest.raises(WaitingOnWorld) as waiting:
        STAGE.run(rig.context)
    assert waiting.value.code is ExitCode.WAITING_ON_WORLD
    assert waiting.value.step == "bootstrap"
    assert TOOLKIT_STACK in str(waiting.value)
    rig.fake.assert_no_pending()
    assert rig.cdk_calls() == []


def test_the_cdk_clis_refusal_of_the_bootstrap_is_exit_6_with_its_words(tmp_path: Path) -> None:
    """The step is `bootstrap`; the CDK CLI's own words are the message."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    after_policies_up_to_the_bootstrap(rig)
    stack_absent(rig, TOOLKIT_STACK)
    rig.runner.answer([*CDK, "bootstrap"], stderr="Bootstrap failed: example words", returncode=1)
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.step == "bootstrap"
    assert "Bootstrap failed: example words" in refusal.value.words
    assert [call[3] for call in calls(rig) if call[:3] == CDK] == ["bootstrap"]


# -- run, GitHub's OIDC provider -----------------------------------------------------------------


def to_the_provider_decision(rig: Rig) -> None:
    """Queue the guard, the policies and a bootstrap left alone, up to the provider decision."""
    after_policies_up_to_the_bootstrap(rig)
    toolkit_current(rig)


def finish_after_the_deploy_role(rig: Rig) -> None:
    """Queue the output read, the service-linked role and the certificate, all as already right."""
    deploy_role_output(rig)
    service_role_exists(rig)
    certificate_new_and_issued(rig)


def deploy_args(rig: Rig) -> list[str]:
    """Return the deploy's arguments after `npx --yes aws-cdk@<version>`."""
    (deploy,) = (call for call in rig.cdk_calls() if call.args[3] == "deploy")
    return list(deploy.args[3:])


@pytest.mark.parametrize("existed", [True, False])
def test_the_provider_decision_comes_from_the_record_with_no_read(
    *,
    existed: bool,
    tmp_path: Path,
) -> None:
    """The record has it: no stack read, no providers' list, and the flag only when it existed."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": existed})
    to_the_provider_decision(rig)
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    args = deploy_args(rig)
    assert ("-c" in args) is existed
    if existed:
        assert args[-2:] == ["-c", "githubOidcProviderExists=true"]
    assert rig.record()["oidc_provider_existed"] is existed


@pytest.mark.parametrize("existed", [True, False])
def test_the_provider_decision_comes_from_the_providers_list_when_there_is_no_stack(
    *,
    existed: bool,
    tmp_path: Path,
) -> None:
    """No stack: the provider existed exactly when an ARN ends in `:oidc-provider/<host>`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    to_the_provider_decision(rig)
    provider_from_the_list(rig, existed=existed)
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert ("githubOidcProviderExists=true" in deploy_args(rig)) is existed
    assert rig.record()["oidc_provider_existed"] is existed
    assert rig.saved_on_disk().stages["aws"]["oidc_provider_existed"] is existed


def test_the_provider_decision_reads_the_providers_list_when_the_stack_was_deleted(
    tmp_path: Path,
) -> None:
    """A stack in `DELETE_COMPLETE` is no stack: its resources are not read."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    to_the_provider_decision(rig)
    stack_is(rig, DEPLOY_ROLE_STACK, "DELETE_COMPLETE")
    rig.stub("iam").add_response(
        "list_open_id_connect_providers",
        {
            "OpenIDConnectProviderList": [
                {"Arn": f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}"}
            ]
        },
        {},
    )
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["oidc_provider_existed"] is True


def stack_resource(logical: str, resource_type: str) -> dict[str, object]:
    """Return a StackResourceSummary (https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_StackResourceSummary.html)."""
    return {
        "LogicalResourceId": logical,
        "ResourceType": resource_type,
        "LastUpdatedTimestamp": WHEN,
        "ResourceStatus": "CREATE_COMPLETE",
    }


@pytest.mark.parametrize(
    ("resources", "existed"),
    [
        ([("DeployRole", "AWS::IAM::Role")], True),
        ([("GithubOidc", "AWS::IAM::OIDCProvider"), ("DeployRole", "AWS::IAM::Role")], False),
    ],
    ids=["the-stack-made-none", "the-stack-made-it"],
)
def test_the_provider_decision_comes_from_the_stacks_resources(
    resources: list[tuple[str, str]],
    *,
    existed: bool,
    tmp_path: Path,
) -> None:
    """The stack exists: the provider existed exactly when the stack holds no OIDC provider."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    to_the_provider_decision(rig)
    stack_is(rig, DEPLOY_ROLE_STACK)
    rig.stub("cloudformation").add_response(
        "list_stack_resources",
        {"StackResourceSummaries": [stack_resource(*item) for item in resources]},
        {"StackName": DEPLOY_ROLE_STACK},
    )
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["oidc_provider_existed"] is existed
    assert ("githubOidcProviderExists=true" in deploy_args(rig)) is existed


def test_the_stacks_resources_are_read_through_every_page(tmp_path: Path) -> None:
    """`NextToken` is followed: an OIDC provider on the second page means the stack made it."""
    rig = make_rig(tmp_path, account_id=ACCOUNT)
    to_the_provider_decision(rig)
    stack_is(rig, DEPLOY_ROLE_STACK)
    cloudformation = rig.stub("cloudformation")
    cloudformation.add_response(
        "list_stack_resources",
        {
            "StackResourceSummaries": [stack_resource("DeployRole", "AWS::IAM::Role")],
            "NextToken": "example-token",
        },
        {"StackName": DEPLOY_ROLE_STACK},
    )
    cloudformation.add_response(
        "list_stack_resources",
        {"StackResourceSummaries": [stack_resource("GithubOidc", "AWS::IAM::OIDCProvider")]},
        {"StackName": DEPLOY_ROLE_STACK, "NextToken": "example-token"},
    )
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["oidc_provider_existed"] is False
    assert "githubOidcProviderExists=true" not in deploy_args(rig)


def test_the_deploy_runs_every_time_with_the_specs_arguments(tmp_path: Path) -> None:
    """The deploy's arguments, exactly, and `DeployRoleArn` recorded from the stack's outputs."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": True})
    to_the_provider_decision(rig)
    finish_after_the_deploy_role(rig)
    STAGE.run(rig.context)
    assert deploy_args(rig) == [
        "deploy",
        DEPLOY_ROLE_STACK,
        "--exclusively",
        "--toolkit-stack-name",
        TOOLKIT_STACK,
        "--require-approval",
        "never",
        "-c",
        "githubOidcProviderExists=true",
    ]
    assert rig.record()["deploy_role_arn"] == DEPLOY_ROLE_ARN


def test_a_deploy_role_stack_with_no_output_is_exit_6(tmp_path: Path) -> None:
    """No `DeployRoleArn` output is a refusal naming the output."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    to_the_provider_decision(rig)
    stack_is(rig, DEPLOY_ROLE_STACK, "CREATE_COMPLETE", outputs={"Other": "value"})
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert "DeployRoleArn" in str(refusal.value)
    rig.fake.assert_no_pending()


def test_a_deploy_role_in_another_account_is_refused_with_exit_3(tmp_path: Path) -> None:
    """The role's ARN names another account than the guarded one: the CDK CLI acted as it."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    to_the_provider_decision(rig)
    other_role = f"arn:aws:iam::{OTHER_ACCOUNT}:role/itinerarywatch-deploy-role-example"
    stack_is(rig, DEPLOY_ROLE_STACK, "CREATE_COMPLETE", outputs={"DeployRoleArn": other_role})
    with pytest.raises(CheckRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.code is ExitCode.REFUSED
    message = str(refusal.value)
    assert OTHER_ACCOUNT in message
    assert ACCOUNT in message
    assert "AWS_ACCESS_KEY_ID" in message
    assert "deploy_role_arn" not in rig.record()
    rig.fake.assert_no_pending()
    assert_lines_capitalized(message)


def test_a_deploy_role_the_cdk_cli_printed_in_another_account_is_refused(tmp_path: Path) -> None:
    """The CDK CLI prints the stack's outputs as `<stack>.<key> = <value>`; its account counts.

    The stage's own read is made as the profile, so it cannot see a deploy into another account;
    the CDK CLI's printed output can.
    """
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    to_the_provider_decision(rig)
    other_role = f"arn:aws:iam::{OTHER_ACCOUNT}:role/itinerarywatch-deploy-role-example"
    rig.runner.answer(
        [*CDK, "deploy"],
        stdout=f"Outputs:\n{DEPLOY_ROLE_STACK}.DeployRoleArn = {other_role}\n",
    )
    with pytest.raises(CheckRefused) as refusal:
        STAGE.run(rig.context)
    assert OTHER_ACCOUNT in str(refusal.value)
    assert "deploy_role_arn" not in rig.record()
    rig.fake.assert_no_pending()


def test_a_deploy_role_the_cdk_cli_printed_in_the_guarded_account_passes(tmp_path: Path) -> None:
    """The same printed output in the guarded account is the expected case."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    to_the_provider_decision(rig)
    finish_after_the_deploy_role(rig)
    rig.runner.answer(
        [*CDK, "deploy"],
        stdout=f"Outputs:\n{DEPLOY_ROLE_STACK}.DeployRoleArn = {DEPLOY_ROLE_ARN}\n",
    )
    STAGE.run(rig.context)
    assert rig.record()["deploy_role_arn"] == DEPLOY_ROLE_ARN
    rig.fake.assert_no_pending()


def test_the_cdk_clis_refusal_of_the_deploy_is_exit_6_with_its_words(tmp_path: Path) -> None:
    """The step is `deploy-role`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    to_the_provider_decision(rig)
    rig.runner.answer([*CDK, "deploy"], stderr="Deploy failed: example words", returncode=1)
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.step == "deploy-role"
    assert "Deploy failed: example words" in refusal.value.words
    rig.fake.assert_no_pending()


# -- run, API Gateway's service-linked role ------------------------------------------------------


def up_to_the_service_linked_role(rig: Rig) -> None:
    """Queue every step before the service-linked role as already right."""
    to_the_provider_decision(rig)
    deploy_role_output(rig)


def test_the_service_linked_role_that_exists_is_left_alone(tmp_path: Path) -> None:
    """`GetRole` finds it: no `CreateServiceLinkedRole`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_service_linked_role(rig)
    service_role_exists(rig)
    certificate_new_and_issued(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_the_service_linked_role_is_made_when_it_is_not_there(tmp_path: Path) -> None:
    """`NoSuchEntity` answers `CreateServiceLinkedRole` for `ops.apigateway.amazonaws.com`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_service_linked_role(rig)
    service_role_absent(rig)
    service_role_created(rig)
    certificate_new_and_issued(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_a_service_linked_role_made_meanwhile_counts_as_made(tmp_path: Path) -> None:
    """`InvalidInput` saying the name "has been taken" is another run's win, not a failure."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_service_linked_role(rig)
    service_role_absent(rig)
    client_error(
        rig.stub("iam"),
        "create_service_linked_role",
        "InvalidInput",
        f"Service role name {SERVICE_LINKED_ROLE} has been taken in this account, please try a"
        " different suffix.",
        {"AWSServiceName": "ops.apigateway.amazonaws.com"},
    )
    certificate_new_and_issued(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()


def test_another_invalid_input_for_the_service_linked_role_is_exit_6(tmp_path: Path) -> None:
    """Only the "has been taken" answer counts as made."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_service_linked_role(rig)
    service_role_absent(rig)
    client_error(
        rig.stub("iam"),
        "create_service_linked_role",
        "InvalidInput",
        "The specified service name is not valid.",
        {"AWSServiceName": "ops.apigateway.amazonaws.com"},
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert "InvalidInput" in refusal.value.words
    assert "The specified service name is not valid." in refusal.value.words


# -- run, the certificate ------------------------------------------------------------------------


def up_to_the_certificate(rig: Rig) -> None:
    """Queue every step before the certificate as already right."""
    up_to_the_service_linked_role(rig)
    service_role_exists(rig)


def test_a_certificate_found_by_the_record_is_not_requested_or_searched_for(
    tmp_path: Path,
) -> None:
    """The record's ARN is read; no list, no tags, no request; the record is written again."""
    rig = make_rig(
        tmp_path,
        account_id=ACCOUNT,
        record={"oidc_provider_existed": False, "certificate_arn": CERTIFICATE_ARN},
    )
    up_to_the_certificate(rig)
    certificate_known_and_issued(rig)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN
    assert rig.record()["api_certificate_id"] == CERTIFICATE_ID


def test_a_certificate_the_record_names_that_is_gone_is_forgotten_and_searched_for(
    tmp_path: Path,
) -> None:
    """`ResourceNotFoundException` for the record's ARN: the search runs and the new one is kept."""
    stale = OTHER_CERTIFICATE_ARN
    rig = make_rig(
        tmp_path,
        account_id=ACCOUNT,
        record={"oidc_provider_existed": False, "certificate_arn": stale},
    )
    up_to_the_certificate(rig)
    client_error(
        rig.stub("acm"),
        "describe_certificate",
        "ResourceNotFoundException",
        f"Could not find certificate {stale}.",
        {"CertificateArn": stale},
        status=404,
    )
    certificate_new_and_issued(rig, REPLACEMENT_TOKEN)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN
    assert rig.record()["api_certificate_id"] == CERTIFICATE_ID


@pytest.mark.parametrize(
    "status", ["VALIDATION_TIMED_OUT", "FAILED", "EXPIRED", "REVOKED", "INACTIVE"]
)
def test_a_recorded_certificate_neither_pending_nor_issued_is_forgotten_and_replaced(
    status: str, tmp_path: Path
) -> None:
    """It is left for the owner to delete, named by its ARN, and a new one is requested.

    Each status is one of DescribeCertificate's `Status` values
    (https://docs.aws.amazon.com/acm/latest/APIReference/API_CertificateDetail.html).
    """
    stale = OTHER_CERTIFICATE_ARN
    rig = make_rig(
        tmp_path,
        account_id=ACCOUNT,
        record={"oidc_provider_existed": False, "certificate_arn": stale},
    )
    up_to_the_certificate(rig)
    certificate_described(rig, status, arn=stale)
    certificate_new_and_issued(rig, REPLACEMENT_TOKEN)
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN
    assert rig.record()["api_certificate_id"] == CERTIFICATE_ID
    (line,) = [line for line in rig.lines().splitlines() if stale in line]
    assert status in line
    assert "delete" in line
    assert_lines_capitalized(rig.lines())


def test_a_replacements_token_differs_from_a_first_requests() -> None:
    """Both tokens are pinned, 32 hexadecimal characters, and not the same (ACM's one hour)."""
    assert IDEMPOTENCY_TOKEN != REPLACEMENT_TOKEN
    for token in (IDEMPOTENCY_TOKEN, REPLACEMENT_TOKEN):
        assert re.fullmatch(r"[0-9a-f]{32}", token)


def test_a_certificate_with_the_projects_tag_is_found_by_search_and_not_requested(
    tmp_path: Path,
) -> None:
    """The API's domain, its tags read, `project: itinerarywatch` found: recorded at once."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(
        rig,
        [
            (OTHER_CERTIFICATE_ARN, "other.example.com"),
            (CERTIFICATE_ARN, API_DOMAIN),
        ],
    )
    certificate_tags(rig, CERTIFICATE_ARN, project="itinerarywatch")
    certificate_described(rig, "ISSUED")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN
    assert rig.record()["api_certificate_id"] == CERTIFICATE_ID
    assert rig.saved_on_disk().stages["aws"]["certificate_arn"] == CERTIFICATE_ARN


def test_the_search_follows_next_token_by_hand(tmp_path: Path) -> None:
    """The certificate is on the second page of `ListCertificates`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [(OTHER_CERTIFICATE_ARN, "other.example.com")], page_out="page-2")
    certificate_listed(rig, [(CERTIFICATE_ARN, API_DOMAIN)], page_in="page-2")
    certificate_tags(rig, CERTIFICATE_ARN, project="itinerarywatch")
    certificate_described(rig, "ISSUED")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN


def test_the_search_takes_the_first_certificate_of_the_domain_that_has_the_tag(
    tmp_path: Path,
) -> None:
    """A certificate of the same domain with another project's tag is not this instance's."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [(OTHER_CERTIFICATE_ARN, API_DOMAIN), (CERTIFICATE_ARN, API_DOMAIN)])
    certificate_tags(rig, OTHER_CERTIFICATE_ARN, project="another")
    certificate_tags(rig, CERTIFICATE_ARN, project="itinerarywatch")
    certificate_described(rig, "ISSUED")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN


def test_a_certificate_of_the_domain_without_the_tag_is_not_taken_and_a_new_one_is_requested(
    tmp_path: Path,
) -> None:
    """No tagged certificate: `RequestCertificate` with DNS validation and the project tag."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [(OTHER_CERTIFICATE_ARN, API_DOMAIN)])
    certificate_tags(rig, OTHER_CERTIFICATE_ARN, project=None)
    certificate_requested(rig)
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.record()["certificate_arn"] == CERTIFICATE_ARN


def test_the_validation_record_is_handed_to_the_dns_writer_without_trailing_dots(
    tmp_path: Path,
) -> None:
    """Through the `DnsWriter` protocol only, as step `certificate-validation`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_new_and_issued(rig)
    STAGE.run(rig.context)
    assert rig.dns.writes == [
        DnsWrite(
            "_a79865eb4cd1a6ab990a45779b4e0b96.api.example.com",
            "CNAME",
            "_424c7224e9b0146f9a8aab62e1b6c4e0.mhbtsbpdnt.acm-validations.aws",
            "certificate-validation",
        )
    ]
    assert rig.dns.deletes == []  # The record MUST stay: ACM renews through it.


def test_the_validation_record_is_waited_for_every_5_seconds(tmp_path: Path) -> None:
    """Two reads without it, then it appears: two waits of 5 seconds."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    certificate_described(rig, "PENDING_VALIDATION", record=False)
    certificate_described(rig, "PENDING_VALIDATION", record=False)
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.clock.sleeps == [5.0, 5.0]
    assert len(rig.dns.writes) == 1


def test_a_validation_record_that_never_comes_waits_on_the_world_with_exit_4(
    tmp_path: Path,
) -> None:
    """After 120 seconds in waits of 5, `WaitingOnWorld` for `certificate`, with the ARN saved."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    for _ in range(60):
        certificate_described(rig, "PENDING_VALIDATION", record=False)
    with pytest.raises(WaitingOnWorld) as waiting:
        STAGE.run(rig.context)
    assert waiting.value.code is ExitCode.WAITING_ON_WORLD
    assert waiting.value.step == "certificate"
    assert set(rig.clock.sleeps) == {5.0}
    assert 120 <= sum(rig.clock.sleeps) <= 125  # noqa: PLR2004
    assert rig.dns.writes == []
    # The ARN was saved before the wait, so that the next run finds it.
    saved = rig.saved_on_disk().stages["aws"]
    assert saved["certificate_arn"] == CERTIFICATE_ARN
    assert saved["api_certificate_id"] == CERTIFICATE_ID


def test_the_certificate_is_waited_for_every_15_seconds_until_issued(tmp_path: Path) -> None:
    """Two reads still pending, then `ISSUED`: two waits of 15 seconds."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, "ISSUED")
    STAGE.run(rig.context)
    rig.fake.assert_no_pending()
    assert rig.clock.sleeps == [15.0, 15.0]


def test_a_certificate_never_issued_waits_on_the_world_with_exit_4(tmp_path: Path) -> None:
    """After 900 seconds in waits of 15: `WaitingOnWorld` saying to run `setup aws` again later."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    certificate_described(rig, "PENDING_VALIDATION")
    for _ in range(80):
        certificate_described(rig, "PENDING_VALIDATION")
    with pytest.raises(WaitingOnWorld) as waiting:
        STAGE.run(rig.context)
    assert waiting.value.code is ExitCode.WAITING_ON_WORLD
    assert waiting.value.step == "certificate"
    message = str(waiting.value)
    assert "setup aws" in message
    assert "later" in message
    assert set(rig.clock.sleeps) == {15.0}
    assert 900 <= sum(rig.clock.sleeps) <= 915  # noqa: PLR2004
    # The validation record was written before the wait, and stays.
    assert len(rig.dns.writes) == 1
    assert rig.dns.deletes == []


@pytest.mark.parametrize(
    ("status", "reason"),
    [
        ("FAILED", "NO_AVAILABLE_CONTACTS"),
        ("VALIDATION_TIMED_OUT", None),
        ("REVOKED", None),
    ],
)
def test_a_certificate_that_failed_is_exit_6_with_its_status_and_reason(
    status: str, reason: str | None, tmp_path: Path
) -> None:
    """Any other status is a refusal: `The certificate is <status>: <reason>`."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    certificate_described(rig, "PENDING_VALIDATION")
    certificate_described(rig, status, reason=reason)
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "AWS"
    assert refusal.value.step == "certificate"
    assert f"The certificate is {status}" in refusal.value.words
    if reason is not None:
        assert reason in refusal.value.words
    rig.fake.assert_no_pending()


def test_an_aws_refusal_while_requesting_the_certificate_is_exit_6_with_its_words(
    tmp_path: Path,
) -> None:
    """A refusal of `RequestCertificate` ends the command with AWS's own message."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_listed(rig, [])
    client_error(
        rig.stub("acm"),
        "request_certificate",
        "LimitExceededException",
        "The certificate limit for this account has been reached.",
        None,
    )
    with pytest.raises(ProviderRefused) as refusal:
        STAGE.run(rig.context)
    assert "LimitExceededException" in refusal.value.words
    assert "The certificate limit for this account has been reached." in refusal.value.words
    assert rig.dns.writes == []


def test_the_certificate_arn_is_printed_only_to_the_owners_terminal(tmp_path: Path) -> None:
    """The stage says its steps in lines that each start with a capital, the ARN among them."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    up_to_the_certificate(rig)
    certificate_new_and_issued(rig)
    STAGE.run(rig.context)
    assert_lines_capitalized(rig.lines())
    assert rig.lines().strip() != ""


# -- run, again ----------------------------------------------------------------------------------


COMPLETE_RECORD: dict[str, str | int | bool | None] = {
    "oidc_provider_existed": False,
    "deploy_role_arn": DEPLOY_ROLE_ARN,
    "certificate_arn": CERTIFICATE_ARN,
    "api_certificate_id": CERTIFICATE_ID,
}


def queue_run_again(rig: Rig) -> None:
    """Queue `run`'s calls when everything is already right and the record holds the account."""
    identity(rig)
    policies_current(rig)
    toolkit_current(rig)
    deploy_role_output(rig)
    service_role_exists(rig)
    certificate_known_and_issued(rig)


def test_run_again_with_everything_right_creates_nothing_and_still_deploys(tmp_path: Path) -> None:
    """No create, no new version, no bootstrap; the deploy runs; the record finds the cert."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record=COMPLETE_RECORD)
    queue_run_again(rig)
    STAGE.run(rig.context)
    # Nothing queued but reads and the deploy's own: every write call would have raised.
    rig.fake.assert_no_pending()
    assert [call[3] for call in calls(rig) if call[:3] == CDK] == ["deploy"]
    assert calls(rig)[:2] == fork_and_cdk_calls()[:2]
    assert rig.dns.writes == [
        DnsWrite(
            VALIDATION_NAME.removesuffix("."),
            "CNAME",
            VALIDATION_VALUE.removesuffix("."),
            "certificate-validation",
        )
    ]
    assert rig.dns.records == {
        (VALIDATION_NAME.removesuffix("."), "CNAME"): (
            "fake-record-1",
            VALIDATION_VALUE.removesuffix("."),
        )
    }
    assert rig.record() == COMPLETE_RECORD
    assert rig.clock.sleeps == []


def test_run_again_leaves_the_record_and_the_account_as_they_were(tmp_path: Path) -> None:
    """The account recorded is not asked for again, and the record keeps every key."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record=COMPLETE_RECORD)
    queue_run_again(rig)
    STAGE.run(rig.context)
    assert rig.context.saved.account_id == ACCOUNT
    assert rig.record()["deploy_role_arn"] == DEPLOY_ROLE_ARN


def test_a_run_after_a_run_that_stopped_takes_up_from_its_record(tmp_path: Path) -> None:
    """A first run stops waiting for the certificate; the next finds it in the record and ends."""
    rig = make_rig(tmp_path)
    identity(rig)
    nothing_of_another_instance(rig)
    policies_created(rig)
    stack_absent(rig, TOOLKIT_STACK)
    provider_from_the_list(rig, existed=False)
    deploy_role_output(rig)
    service_role_absent(rig)
    service_role_created(rig)
    certificate_listed(rig, [])
    certificate_requested(rig)
    for _ in range(60):
        certificate_described(rig, "PENDING_VALIDATION", record=False)
    with pytest.raises(WaitingOnWorld):
        STAGE.run(rig.context)
    saved = rig.saved_on_disk()
    assert saved.account_id == ACCOUNT
    assert saved.stages["aws"]["certificate_arn"] == CERTIFICATE_ARN
    # The second run: the account is the saved one, so its own resources are its own (D179).
    again = make_rig(tmp_path, account_id=saved.account_id, record=saved.stages["aws"])
    identity(again)
    policies_current(again)
    toolkit_current(again)
    deploy_role_output(again)
    service_role_exists(again)
    certificate_known_and_issued(again)
    STAGE.run(again.context)
    again.fake.assert_no_pending()
    assert again.record()["oidc_provider_existed"] is False


# -- state ---------------------------------------------------------------------------------------


def queue_state(rig: Rig, *, certificate: str = "ISSUED") -> None:
    """Queue `state`'s reads: the identity, the policies, the stacks, the role, the certificate."""
    identity(rig)
    for name in POLICY_NAMES:
        policy_exists(rig, name)
    stack_is(rig, TOOLKIT_STACK, "CREATE_COMPLETE")
    stack_is(rig, DEPLOY_ROLE_STACK, "UPDATE_COMPLETE")
    service_role_exists(rig)
    certificate_described(rig, certificate)


def test_state_with_no_account_recorded_is_not_done_and_reads_nothing(tmp_path: Path) -> None:
    """A stage never run: `NOT_DONE`, "Not run yet", and no call made."""
    rig = make_rig(tmp_path)
    report = STAGE.state(rig.context)
    assert report.name == "aws"
    assert report.state is StageState.NOT_DONE
    assert "Not run yet" in report.detail
    rig.fake.assert_no_pending()
    assert rig.runner.calls == []


def test_state_in_another_account_than_the_recorded_one_is_not_done_naming_both(
    tmp_path: Path,
) -> None:
    """The identity is read first; another account is named, and nothing of it is read."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record=COMPLETE_RECORD)
    identity(rig, OTHER_ACCOUNT)
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert ACCOUNT in report.detail
    assert OTHER_ACCOUNT in report.detail
    assert report.detail[0].isupper()
    rig.fake.assert_no_pending()


def test_state_is_done_when_everything_is_there_and_the_certificate_is_issued(
    tmp_path: Path,
) -> None:
    """Three policies, two complete stacks, the service-linked role and an `ISSUED` certificate."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record=COMPLETE_RECORD)
    queue_state(rig)
    report = STAGE.state(rig.context)
    assert report.state is StageState.DONE
    rig.fake.assert_no_pending()
    assert rig.runner.calls == []
    assert rig.dns.writes == []


def test_state_is_not_done_naming_the_certificate_when_it_is_still_pending(tmp_path: Path) -> None:
    """The first thing missing is named: here the certificate, everything before it being there."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record=COMPLETE_RECORD)
    queue_state(rig, certificate="PENDING_VALIDATION")
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert "certificate" in report.detail.lower()
    assert report.detail[0].isupper()
    rig.fake.assert_no_pending()


def test_state_is_not_done_when_the_record_names_no_certificate(tmp_path: Path) -> None:
    """A run that never reached the certificate is not done, and the detail says the certificate."""
    rig = make_rig(tmp_path, account_id=ACCOUNT, record={"oidc_provider_existed": False})
    identity(rig)
    for name in POLICY_NAMES:
        policy_exists(rig, name)
    stack_is(rig, TOOLKIT_STACK, "CREATE_COMPLETE")
    stack_is(rig, DEPLOY_ROLE_STACK, "CREATE_COMPLETE")
    service_role_exists(rig)
    report = STAGE.state(rig.context)
    assert report.state is StageState.NOT_DONE
    assert "certificate" in report.detail.lower()
    rig.fake.assert_no_pending()


def test_a_command_error_is_what_the_stage_raises_for_every_refusal() -> None:
    """Each error the stage raises is the frame's own, so that the runner gives it its exit code."""
    assert issubclass(CheckRefused, CommandError)
    assert issubclass(WaitingOnOwner, CommandError)
    assert issubclass(WaitingOnWorld, CommandError)
    assert issubclass(ProviderRefused, CommandError)
