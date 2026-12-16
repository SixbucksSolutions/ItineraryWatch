"""A whole instance in memory, for the teardown's tests (E0.10-T03-S02).

RFC 2119 keywords; the capitals are load-bearing. No test reaches AWS, Cloudflare, Clerk or GitHub
(docs/epics/v0.10.md, "Rules for every story"):

- **AWS is `FakeAwsAccount`**: boto3's own clients, with static credentials that are no one's,
  whose every call is answered in memory before anything is sent, as botocore's `Stubber` does
  it (its `before-parameter-build` and `before-call` events). **Each call's parameters are
  checked against botocore's own model of the operation**, and **a call it has no answer for fails
  the test**. Unlike a `Stubber`'s queue it holds state, so that a teardown stopped half-way can
  be run again against what the first run left. Each answer is written from the AWS API reference
  page cited beside it.
- **Cloudflare is `CloudflareAccount`** (`test_setup_cloudflare_tokens.py`), which checks which
  token asks, with the Worker's delete added below.
- **GitHub and Clerk are a `FakeRunner`'s answers**, each a function of the call that keeps the
  fork's Actions and the Clerk applications as state.

Every id is plainly false: `111122223333` is the account AWS's own documentation uses, and the only
domain is `example.com`.
"""

import io
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime
from typing import TYPE_CHECKING, cast, override

import httpx
from boto3.session import Session
from botocore.awsrequest import AWSResponse
from botocore.validate import ParamValidator

from itinerarywatch_setup.cloudflare_tokens import account_resource, zone_resource
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import (
    CLERK_CLI_VERSION,
    Aws,
    Cdk,
    Clerk,
    CommandResult,
    Gh,
    Providers,
    cloudflare_factory,
)
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stages import Context
from tests.setup_fakes import FakeClock, FakeRunner, RecordedCall, cloudflare_success
from tests.setup_rig import owner_values
from tests.test_setup_cloudflare_tokens import (
    ACCOUNT_ID,
    DOMAIN,
    GROUP_IDS,
    MARK,
    WORKERS_NAME,
    CloudflareAccount,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping
    from pathlib import Path

    from botocore.client import BaseClient
    from botocore.model import OperationModel

ACCOUNT = "111122223333"
OTHER_ACCOUNT = "444455556666"
REGION = "eu-west-1"
QUALIFIER = "iwatch"
WHEN = datetime(2026, 1, 1, tzinfo=UTC)
APP_STACK = "itinerarywatch-app"
DEPLOY_ROLE_STACK = "itinerarywatch-deploy-role"
TOOLKIT_STACK = f"CDKToolkit-{QUALIFIER}"
TABLE = "itinerarywatch-data"
BUCKET = f"cdk-{QUALIFIER}-assets-{ACCOUNT}-{REGION}"
POLICIES = ("itinerarywatch-cfn-exec", "itinerarywatch-cfn-exec-2", "itinerarywatch-boundary")
CERTIFICATE_ARN = f"arn:aws:acm:{REGION}:{ACCOUNT}:certificate/11111111-2222-4333-8444-555555555555"
ADDRESS = "admin@example.com"
WORKER = "itinerarywatch-web"
FORK = "example-owner/example-fork"
APP_ID = "app_not_a_real_id_0001"
OTHER_APP_ID = "app_not_a_real_id_0002"
APP_NAME = f"ItineraryWatch {DOMAIN}"
# The log groups the app stack's resources leave (D46, D192), and others that are not its.
OWN_LOG_GROUPS = (
    "/aws/lambda/itinerarywatch-api",
    "/aws/lambda/itinerarywatch-checker",
    "/aws/lambda/itinerarywatch-summary",
    "itinerarywatch-api-access",
)
OTHER_LOG_GROUPS = (
    "/aws/lambda/someone-elses-function",
    "/aws/lambda/itinerarywatch",
    "itinerarywatchers-log",
    "/aws/apigateway/welcome",
)
LOG_PAGE = 2
CLERK = ("npx", "--yes", f"clerk@{CLERK_CLI_VERSION}", "--mode", "agent")


def policy_arn(name: str, account: str = ACCOUNT) -> str:
    """Return the ARN of the customer-managed policy `name`."""
    return f"arn:aws:iam::{account}:policy/{name}"


class AwsRefusal(Exception):  # noqa: N818 - It is AWS's answer, raised inside the fake.
    """An error answer of AWS's: its code, message and HTTP status."""

    def __init__(self, code: str, message: str, status: int = 400) -> None:
        """Hold the error's code, message and status."""
        super().__init__(message)
        self.code = code
        self.message = message
        self.status = status


@dataclass
class FakeStack:
    """A CloudFormation stack: its status, and how many reads its delete takes.

    Attributes:
        status: Its `StackStatus`.
        reads_to_delete: The `DescribeStacks` reads a delete takes before the stack is gone.
        fails_with: When set, the delete ends `DELETE_FAILED` with this reason instead.
    """

    status: str = "CREATE_COMPLETE"
    reads_to_delete: int = 1
    fails_with: str | None = None
    reason: str | None = None


@dataclass
class FakeTable:
    """The data table: its status, deletion protection and items."""

    status: str = "ACTIVE"
    protected: bool = True
    items: int = 0
    reads_to_delete: int = 1
    empty_first_page: bool = False


@dataclass
class FakeAwsAccount:
    """One AWS account in memory, answering the calls the teardown makes, and recording them.

    Attributes:
        account: The account's id, which STS gives.
        stacks: The stacks, by name.
        table: The data table, or `None`.
        certificates: The certificates' ARNs.
        identities: SES's identities.
        buckets: Each bucket's object versions and delete markers, as `(key, version id)`.
        bucket_owners: Each bucket's owning account.
        policies: Each policy's versions, as `(version id, is default)`, by name.
        attached: The policies IAM refuses to delete as still attached.
        log_groups: CloudWatch Logs' log groups, by name.
        calls: Every call, as `(service, operation, parameters)`, in order.
    """

    account: str = ACCOUNT
    stacks: dict[str, FakeStack] = field(default_factory=dict)
    table: FakeTable | None = None
    certificates: set[str] = field(default_factory=set)
    identities: set[str] = field(default_factory=set)
    buckets: dict[str, list[tuple[str, str]]] = field(default_factory=dict)
    bucket_owners: dict[str, str] = field(default_factory=dict)
    policies: dict[str, list[tuple[str, bool]]] = field(default_factory=dict)
    attached: set[str] = field(default_factory=set)
    log_groups: list[str] = field(default_factory=list)
    calls: list[tuple[str, str, dict[str, object]]] = field(default_factory=list)
    _pending: list[tuple[int, Mapping[str, object]]] = field(default_factory=list)

    @classmethod
    def whole(cls) -> FakeAwsAccount:
        """Return an account holding everything the `aws`, `ses` and `deploy` stages make."""
        fake = cls()
        for name in (APP_STACK, DEPLOY_ROLE_STACK, TOOLKIT_STACK):
            fake.stacks[name] = FakeStack()
        fake.table = FakeTable()
        fake.certificates.add(CERTIFICATE_ARN)
        fake.identities.update({ADDRESS, DOMAIN})
        fake.buckets[BUCKET] = [("assets/one.zip", "v1"), ("assets/one.zip", "v2")]
        fake.bucket_owners[BUCKET] = ACCOUNT
        for name in POLICIES:
            fake.policies[name] = [("v1", False), ("v2", True)]
        fake.log_groups = [*OWN_LOG_GROUPS, *OTHER_LOG_GROUPS]
        return fake

    # What a test looks at.

    def operations(self, service: str | None = None) -> list[str]:
        """Return each call's operation, of `service` or of all, in order."""
        return [op for svc, op, _ in self.calls if service is None or svc == service]

    def writes(self) -> list[str]:
        """Return each call that changes something, as `service.Operation`."""
        reads = ("Describe", "Get", "List", "Scan")
        return [f"{svc}.{op}" for svc, op, _ in self.calls if not op.startswith(reads)]

    # The session, whose clients are this account's.

    def session_factory(self, **kwargs: object) -> Session:
        """Return a session whose clients answer from this account; nothing is sent."""
        region = kwargs.get("region_name")
        return _AccountSession(self, region if isinstance(region, str) else REGION)

    def attach(self, client: BaseClient) -> None:
        """Answer every call of `client` from this account, as botocore's `Stubber` does."""
        events = client.meta.events
        events.register_first("before-parameter-build.*.*", self._before_parameter_build)
        # botocore's hooks are typed as returning nothing; `before-call`'s answer is the response.
        answer: Callable[..., None] = cast("Callable[..., None]", self._before_call)
        events.register_first("before-call.*.*", answer)

    def _before_parameter_build(
        self, params: dict[str, object], model: OperationModel, **kwargs: object
    ) -> None:
        del kwargs
        shape = model.input_shape
        report = ParamValidator().validate(params, shape) if shape is not None else None
        if report is not None and report.has_errors():
            message = f"{model.name}'s parameters are not valid: {report.generate_report()}"
            raise AssertionError(message)
        service = model.service_model.service_name
        self.calls.append((service, model.name, dict(params)))
        try:
            self._pending.append((200, self._answer(service, model.name, params)))
        except AwsRefusal as refusal:
            error = {"Code": refusal.code, "Message": refusal.message}
            self._pending.append((refusal.status, {"Error": error}))

    def _before_call(self, **kwargs: object) -> tuple[AWSResponse, dict[str, object]]:
        del kwargs
        status, body = self._pending.pop(0)
        parsed = {**body, "ResponseMetadata": {"HTTPStatusCode": status}}
        return AWSResponse(None, status, {}, None), parsed  # type: ignore[arg-type]

    def _answer(
        self, service: str, operation: str, params: Mapping[str, object]
    ) -> dict[str, object]:
        handler = getattr(self, f"_{service.replace('-', '_')}_{operation}", None)
        if handler is None:
            message = f"The fake AWS account has no answer for {service} {operation}."
            raise AssertionError(message)
        answer: dict[str, object] = handler(params)
        return answer

    # STS: https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html

    def _sts_GetCallerIdentity(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        del params
        arn = f"arn:aws:iam::{self.account}:user/example"
        return {"UserId": "AIDACKCEVSQ6C2EXAMPLE", "Account": self.account, "Arn": arn}

    # CloudFormation's DescribeStacks and DeleteStack, from their pages:
    # https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DescribeStacks.html and
    # https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/API_DeleteStack.html. A
    # stack that is not there is a `ValidationError` naming it.

    def _cloudformation_DescribeStacks(  # noqa: N802
        self, params: Mapping[str, object]
    ) -> dict[str, object]:
        name = str(params["StackName"])
        stack = self.stacks.get(name)
        if stack is None:
            raise AwsRefusal(code="ValidationError", message=f"Stack with id {name} does not exist")
        if stack.status == "DELETE_IN_PROGRESS":
            stack.reads_to_delete -= 1
            if stack.reads_to_delete <= 0:
                if stack.fails_with is None:
                    del self.stacks[name]
                    raise AwsRefusal(
                        code="ValidationError", message=f"Stack with id {name} does not exist"
                    )
                stack.status = "DELETE_FAILED"
                stack.reason = stack.fails_with
        described: dict[str, object] = {
            "StackName": name,
            "StackId": f"arn:aws:cloudformation:{REGION}:{self.account}:stack/{name}/example",
            "CreationTime": WHEN,
            "StackStatus": stack.status,
        }
        if stack.reason:
            described["StackStatusReason"] = stack.reason
        return {"Stacks": [described]}

    def _cloudformation_DeleteStack(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        stack = self.stacks.get(str(params["StackName"]))
        if stack is not None:
            stack.status = "DELETE_IN_PROGRESS"
            stack.reason = None
        return {}

    # DynamoDB: DescribeTable, Scan, UpdateTable and DeleteTable
    # (https://docs.aws.amazon.com/amazondynamodb/latest/APIReference/API_DescribeTable.html and
    # the pages beside it). A table that is not there is `ResourceNotFoundException`; a table with
    # deletion protection on cannot be deleted (DeleteTable's page).

    def _table(self, params: Mapping[str, object]) -> FakeTable:
        if params.get("TableName") != TABLE or self.table is None:
            raise AwsRefusal(
                code="ResourceNotFoundException", message="Requested resource not found"
            )
        return self.table

    def _dynamodb_DescribeTable(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        table = self._table(params)
        if table.status == "DELETING":
            table.reads_to_delete -= 1
            if table.reads_to_delete <= 0:
                self.table = None
                raise AwsRefusal(
                    code="ResourceNotFoundException", message="Requested resource not found"
                )
        description = {
            "TableName": TABLE,
            "TableStatus": table.status,
            "DeletionProtectionEnabled": table.protected,
        }
        return {"Table": description}

    def _dynamodb_Scan(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        table = self._table(params)
        if table.empty_first_page and "ExclusiveStartKey" not in params:
            return {"Count": 0, "ScannedCount": 0, "LastEvaluatedKey": {"pk": {"S": "next"}}}
        count = min(table.items, 1)
        return {"Count": count, "ScannedCount": count}

    def _dynamodb_UpdateTable(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        table = self._table(params)
        table.protected = bool(params["DeletionProtectionEnabled"])
        return {"TableDescription": {"TableName": TABLE, "TableStatus": table.status}}

    def _dynamodb_DeleteTable(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        table = self._table(params)
        if table.protected:
            raise AwsRefusal(
                code="ValidationException",
                message="Table can't be deleted while deletion protection is enabled",
            )
        table.status = "DELETING"
        return {"TableDescription": {"TableName": TABLE, "TableStatus": "DELETING"}}

    # ACM's DeleteCertificate and DescribeCertificate, from their pages, such as
    # https://docs.aws.amazon.com/acm/latest/APIReference/API_DeleteCertificate.html; a missing
    # one `ResourceNotFoundException`.

    def _certificate(self, params: Mapping[str, object]) -> str:
        arn = str(params["CertificateArn"])
        if arn not in self.certificates:
            raise AwsRefusal(
                code="ResourceNotFoundException", message=f"Could not find certificate {arn}."
            )
        return arn

    def _acm_DeleteCertificate(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        self.certificates.discard(self._certificate(params))
        return {}

    def _acm_DescribeCertificate(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        arn = self._certificate(params)
        return {"Certificate": {"CertificateArn": arn, "Status": "ISSUED"}}

    # SES's DeleteEmailIdentity and GetEmailIdentity, from their pages, such as
    # https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_DeleteEmailIdentity.html; a
    # missing one `NotFoundException`.

    def _identity(self, params: Mapping[str, object]) -> str:
        name = str(params["EmailIdentity"])
        if name not in self.identities:
            raise AwsRefusal(
                code="NotFoundException",
                message=f"Email identity {name} does not exist.",
                status=404,
            )
        return name

    def _sesv2_DeleteEmailIdentity(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        self.identities.discard(self._identity(params))
        return {}

    def _sesv2_GetEmailIdentity(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        self._identity(params)
        return {"IdentityType": "EMAIL_ADDRESS", "VerifiedForSendingStatus": True}

    # S3: ListObjectVersions, DeleteObjects and DeleteBucket
    # (https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListObjectVersions.html and the pages
    # beside it): a missing bucket is `NoSuchBucket`, one not empty `BucketNotEmpty`, and one whose
    # owner is not `ExpectedBucketOwner` is refused with 403 `AccessDenied`.

    def _bucket(self, params: Mapping[str, object]) -> list[tuple[str, str]]:
        name = str(params["Bucket"])
        if name not in self.buckets:
            raise AwsRefusal(
                code="NoSuchBucket", message="The specified bucket does not exist", status=404
            )
        if params.get("ExpectedBucketOwner") != self.bucket_owners.get(name):
            raise AwsRefusal(code="AccessDenied", message="Access Denied", status=403)
        return self.buckets[name]

    def _s3_ListObjectVersions(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        listed = self._bucket(params)[: int(str(params.get("MaxKeys", 1000)))]
        versions = [{"Key": key, "VersionId": version} for key, version in listed]
        return {"Versions": versions, "IsTruncated": len(listed) < len(self._bucket(params))}

    def _s3_DeleteObjects(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        objects = self._bucket(params)
        delete = params["Delete"]
        assert isinstance(delete, dict)
        gone = {(each["Key"], each["VersionId"]) for each in delete["Objects"]}
        self.buckets[str(params["Bucket"])] = [each for each in objects if each not in gone]
        return {"Deleted": [{"Key": key, "VersionId": version} for key, version in gone]}

    def _s3_DeleteBucket(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        if self._bucket(params):
            raise AwsRefusal(
                code="BucketNotEmpty",
                message="The bucket you tried to delete is not empty",
                status=409,
            )
        del self.buckets[str(params["Bucket"])]
        return {}

    # CloudWatch Logs' DescribeLogGroups and DeleteLogGroup, from their pages:
    # https://docs.aws.amazon.com/AmazonCloudWatchLogs/latest/APIReference/API_DescribeLogGroups.html
    # (`logGroupNamePrefix`, and `nextToken` while more pages follow) and
    # https://docs.aws.amazon.com/AmazonCloudWatchLogs/latest/APIReference/API_DeleteLogGroup.html
    # (a group that is not there is `ResourceNotFoundException`). Pages hold `LOG_PAGE` groups, so
    # that every test reads more than one.

    def _logs_DescribeLogGroups(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        prefix = str(params.get("logGroupNamePrefix", ""))
        named = sorted(name for name in self.log_groups if name.startswith(prefix))
        start = int(str(params.get("nextToken", "0")))
        page = named[start : start + LOG_PAGE]
        answer: dict[str, object] = {"logGroups": [{"logGroupName": name} for name in page]}
        if start + LOG_PAGE < len(named):
            answer["nextToken"] = str(start + LOG_PAGE)
        return answer

    def _logs_DeleteLogGroup(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        name = str(params["logGroupName"])
        if name not in self.log_groups:
            raise AwsRefusal(
                code="ResourceNotFoundException",
                message="The specified log group does not exist.",
            )
        self.log_groups.remove(name)
        return {}

    # IAM: GetPolicy, ListPolicyVersions, DeletePolicyVersion and DeletePolicy
    # (https://docs.aws.amazon.com/IAM/latest/APIReference/API_DeletePolicy.html and the pages
    # beside it): a missing policy is `NoSuchEntity`; one still attached, or with a version that is
    # not the default, is `DeleteConflict`.

    def _policy(self, params: Mapping[str, object]) -> str:
        arn = str(params["PolicyArn"])
        name = arn.rsplit("/", 1)[-1]
        if arn != policy_arn(name, self.account) or name not in self.policies:
            raise AwsRefusal(
                code="NoSuchEntity", message=f"Policy {arn} was not found.", status=404
            )
        return name

    def _iam_GetPolicy(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        name = self._policy(params)
        return {"Policy": {"PolicyName": name, "Arn": str(params["PolicyArn"])}}

    def _iam_ListPolicyVersions(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        versions = self.policies[self._policy(params)]
        listed = [
            {"VersionId": version, "IsDefaultVersion": default, "CreateDate": WHEN}
            for version, default in versions
        ]
        return {"Versions": listed, "IsTruncated": False}

    def _iam_DeletePolicyVersion(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        name = self._policy(params)
        version = str(params["VersionId"])
        if (version, True) in self.policies[name]:
            raise AwsRefusal(
                code="DeleteConflict",
                message="Cannot delete the default version of a policy.",
                status=409,
            )
        self.policies[name] = [each for each in self.policies[name] if each[0] != version]
        return {}

    def _iam_DeletePolicy(self, params: Mapping[str, object]) -> dict[str, object]:  # noqa: N802
        name = self._policy(params)
        if name in self.attached or len(self.policies[name]) > 1:
            raise AwsRefusal(
                code="DeleteConflict",
                message="Cannot delete a policy attached to entities.",
                status=409,
            )
        del self.policies[name]
        return {}


class _AccountSession(Session):
    """A boto3 session whose clients answer from a `FakeAwsAccount`; nothing is ever sent."""

    def __init__(self, fake: FakeAwsAccount, region: str) -> None:
        super().__init__(
            aws_access_key_id="testing",
            aws_secret_access_key="testing",  # noqa: S106 - A placeholder, never a secret.
            aws_session_token="testing",  # noqa: S106 - Likewise.
            region_name=region,
        )
        self._fake = fake
        self._region = region

    @override
    def client(  # type: ignore[override]  # boto3-stubs types it by each service's name.
        self, service_name: str, *args: object, **kwargs: object
    ) -> BaseClient:
        region = kwargs.get("region_name")
        make: Callable[..., BaseClient] = super().client
        client = make(service_name, region_name=region if isinstance(region, str) else self._region)
        self._fake.attach(client)
        return client


# GitHub: the fork, and its Actions' permissions (https://docs.github.com/en/rest/actions/permissions)
# as state; `gh api` prints the answer's JSON.


@dataclass
class FakeFork:
    """The fork's Actions, as GitHub's permissions endpoint gives them."""

    enabled: bool = True
    gone: bool = False

    def answer(self, runner: FakeRunner, fork: str = FORK) -> None:
        """Answer `origin`, the fork's repository and its Actions' permissions on `runner`."""
        owner, _ = fork.split("/")
        runner.answer(
            ["git", "remote", "get-url", "origin"], stdout=f"https://github.com/{fork}.git\n"
        )
        # https://docs.github.com/en/rest/repos/repos#get-a-repository
        repository = {"full_name": fork, "id": 900001, "owner": {"login": owner, "id": 900002}}
        answer = json.dumps({**repository, "fork": True})
        runner.answer(
            ["gh", "api", "--method", "GET", f"repos/{fork}"],
            lambda _call: self._gone() or CommandResult(0, answer, ""),
        )
        path = f"repos/{fork}/actions/permissions"
        runner.answer(["gh", "api", "--method", "GET", path], self._get)
        runner.answer(["gh", "api", "--method", "PUT", path], self._put)

    def _gone(self) -> CommandResult | None:
        # A repository that is not there: 404, which `gh api` prints as its body and words
        # (https://docs.github.com/en/rest/repos/repos#get-a-repository, "Resource not found").
        if not self.gone:
            return None
        body = json.dumps({"message": "Not Found", "status": "404"})
        return CommandResult(1, body, "gh: Not Found (HTTP 404)\n")

    def _get(self, call: RecordedCall) -> CommandResult:
        del call
        gone = self._gone()
        if gone is not None:
            return gone
        body = {"enabled": self.enabled, "allowed_actions": "all"}
        return CommandResult(0, json.dumps(body), "")

    def _put(self, call: RecordedCall) -> CommandResult:
        gone = self._gone()
        if gone is not None:
            return gone
        body = json.loads(call.stdin or "{}")
        self.enabled = bool(body["enabled"])
        # The PUT answers 204 No Content: `gh api` prints nothing.
        return CommandResult(0, "", "")


# Clerk: `apps list --json` (clerk/cli at 6bb1add, `commands/apps/README.md`) and the Platform API's
# `PlatformDeleteApplication` through `clerk api` (https://github.com/clerk/openapi-specs/blob/main/
# platform/beta.yml): 200 with `PlatformDeletedObjectResponse`, or 404 with `ClerkErrors`, on which
# the CLI exits non-zero.


@dataclass
class FakeClerkWorkspace:
    """The signed-in Clerk account's applications, by id, with their names."""

    applications: dict[str, str] = field(default_factory=dict)

    def answer(self, runner: FakeRunner) -> None:
        """Answer the applications' list and every application's delete on `runner`."""
        runner.answer([*CLERK, "apps", "list", "--json"], self._list)
        runner.answer([*CLERK, "api"], self._delete)

    def _list(self, call: RecordedCall) -> CommandResult:
        del call
        listed = [
            {
                "application_id": app_id,
                "name": name,
                "instances": [
                    {
                        "instance_id": f"ins_{app_id}",
                        "environment_type": "production",
                        "publishable_key": "pk_live_not_a_real_key",
                    }
                ],
            }
            for app_id, name in self.applications.items()
        ]
        return CommandResult(0, json.dumps(listed), "")

    def _delete(self, call: RecordedCall) -> CommandResult:
        args = list(call.args[len(CLERK) :])
        assert args[:1] == ["api"]
        assert "-X" in args
        assert args[args.index("-X") + 1] == "DELETE"
        path = args[1]
        app_id = path.removeprefix("/v1/platform/applications/")
        assert args[args.index("--app") + 1] == app_id
        body: dict[str, object]
        if app_id not in self.applications:
            body = {
                "errors": [
                    {
                        "message": "not found",
                        "long_message": "Resource not found",
                        "code": "resource_not_found",
                    }
                ]
            }
            return CommandResult(1, json.dumps(body), "Resource not found\n")
        del self.applications[app_id]
        body = {"deleted": True, "object": "application", "id": app_id}
        return CommandResult(0, json.dumps(body), "")


def workers_token_body() -> dict[str, object]:
    """Return the deploy's Workers token's body, as the `cloudflare` stage mints it."""
    return {
        "name": WORKERS_NAME,
        "policies": [
            {
                "effect": "allow",
                "resources": {account_resource(ACCOUNT_ID): "*"},
                "permission_groups": [{"id": GROUP_IDS["Workers Admin"]}],
            },
            {
                "effect": "allow",
                "resources": {zone_resource("a" * 28 + "0001"): "*"},
                "permission_groups": [{"id": GROUP_IDS["Workers Routes Write"]}],
            },
        ],
    }


def add_worker_routes(cloudflare: CloudflareAccount) -> None:
    """Answer the Worker's delete, for a token holding Workers Admin on the account.

    https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/delete/:
    `DELETE /accounts/{account_id}/workers/scripts/{script_name}`, its `result` null. The roles
    page (https://developers.cloudflare.com/workers/authorization/workers/) has Workers Admin, at
    the Workers product's scope, create and delete a Worker, which Workers Editor cannot (D220).
    """

    def delete(request: httpx.Request) -> httpx.Response:
        if not cloudflare._granted(request, account_resource(ACCOUNT_ID), "Workers Admin"):  # noqa: SLF001
            return cloudflare._denied()  # noqa: SLF001 - The account's own refusal.
        name = request.url.path.rsplit("/", 1)[-1]
        if name not in cloudflare.scripts:
            return cloudflare._missing(f"script {name}")  # noqa: SLF001 - Likewise.
        cloudflare.scripts.remove(name)
        cloudflare.domains[:] = [each for each in cloudflare.domains if each["service"] != name]
        return cloudflare_success(None)

    for name in {WORKER, "someone-elses-worker", *cloudflare.scripts}:
        cloudflare.fake.route("DELETE", f"/accounts/{ACCOUNT_ID}/workers/scripts/{name}", delete)


def serve(cloudflare: CloudflareAccount, hostname: str, service: str = WORKER) -> None:
    """Make the account's Workers custom domains hold `hostname` served by `service`.

    https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/list/
    """
    cloudflare.domains.append(
        {
            "id": f"{0x3000 + len(cloudflare.domains):032x}",
            "hostname": hostname,
            "service": service,
            "zone_id": "a" * 28 + "0001",
            "zone_name": DOMAIN,
            "environment": "production",
        }
    )


@dataclass
class Instance:
    """Everything one instance holds, across its four providers, and the saved file's state."""

    aws: FakeAwsAccount
    cloudflare: CloudflareAccount
    fork: FakeFork
    clerk: FakeClerkWorkspace
    runner: FakeRunner
    saved: SavedState
    clock: FakeClock = field(default_factory=FakeClock)

    def context(self, tmp_path: Path, *, delete_data: bool = False) -> Context:
        """Return a context on this world, as one process of the command would make it."""
        values = owner_values()
        providers = Providers(
            aws=Aws(None, REGION, self.aws.session_factory),
            gh=Gh(self.runner),
            clerk=Clerk(self.runner),
            cdk=Cdk(self.runner),
            cloudflare=cloudflare_factory(
                {"ITINERARYWATCH_CLOUDFLARE_TOKEN": self.cloudflare.owner_token},
                _no_prompt,
                self.cloudflare.fake.transport,
            ),
            http=httpx.Client(transport=httpx.MockTransport(_no_http)),
        )
        return Context(
            values=values,
            saved=self.saved,
            saved_path=tmp_path / "home" / ".itinerarywatch" / f"{DOMAIN}.json",
            providers=providers,
            dry_run=False,
            out=Reporter(stream=io.StringIO()),
            delete_data=delete_data,
            sleep=self.clock.sleep,
            monotonic=self.clock.monotonic,
        )


def _no_prompt(prompt: str) -> str:
    message = f"A test MUST NOT be asked for a secret: {prompt}"
    raise AssertionError(message)


def _no_http(request: httpx.Request) -> httpx.Response:
    message = f"A test MUST NOT reach the network: {request.method} {request.url}"
    raise AssertionError(message)


def saved_whole(account_id: str | None = ACCOUNT) -> SavedState:
    """Return the saved state a whole setup leaves: the account and every stage's record."""
    values = owner_values().to_json()
    return SavedState(
        values=values,
        account_id=account_id,
        stages={
            "cloudflare": {
                "finished": True,
                "zone_id": "a" * 28 + "0001",
                "account_id": ACCOUNT_ID,
            },
            "aws": {
                "finished": True,
                "certificate_arn": CERTIFICATE_ARN,
                "api_certificate_id": CERTIFICATE_ARN.rsplit("/", 1)[-1],
            },
            "github": {"finished": True, "github_repository": FORK},
            "clerk": {"finished": True, "app_id": APP_ID},
            "ses": {
                "finished": True,
                "address_identity_created": True,
                "address_identities": ADDRESS,
            },
            "deploy": {"finished": True, "web_worker_deployed": True},
        },
    )


def whole_instance(*, account_id: str | None = ACCOUNT) -> Instance:
    """Return a world holding a whole instance, as `setup` leaves one."""
    cloudflare = CloudflareAccount()
    cloudflare.scripts.append(WORKER)
    serve(cloudflare, DOMAIN)
    add_worker_routes(cloudflare)
    cloudflare.add_token("itinerarywatch-dns example.com")
    cloudflare.add_token(WORKERS_NAME, body=workers_token_body())
    zone = "a" * 28 + "0001"
    # The `api` CNAME as `scripts/api_cname.py` writes it, with the mark (D195, 1).
    cloudflare.add_record(
        f"api.{DOMAIN}", "CNAME", "d-example.execute-api.eu-west-1.amazonaws.com", comment=MARK
    )
    cloudflare.add_record(
        f"_dmarc.{DOMAIN}", "TXT", '"v=DMARC1; p=none"', comment=MARK, zone_id=zone
    )
    runner = FakeRunner()
    fork = FakeFork()
    fork.answer(runner)
    clerk = FakeClerkWorkspace({APP_ID: APP_NAME})
    clerk.answer(runner)
    return Instance(
        aws=FakeAwsAccount.whole(),
        cloudflare=cloudflare,
        fork=fork,
        clerk=clerk,
        runner=runner,
        saved=saved_whole(account_id),
    )
