"""The `aws` stage: the policies, the bootstrap, the deploy role and the API's certificate (D167).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The stages", 3) is its
design, and docs/setup-by-hand.md 1.2, section 2 and section 7 the steps it takes in place of the
owner:

- **Every write is preceded by the account guard** (D168, D179): the account the first run
  recorded, else an account that holds no other instance's policies, stacks or table. **An
  instance's own resources are never another's**: once the saved file holds this account's id,
  the other-instance check is not made.
- **Every step finds what an earlier run made**, by the stage's record or by name and tag, and
  never makes a second one; a policy already holding the file's document is left alone, so that
  no version is spent.
- **Every AWS refusal stops the command with AWS's own words and the step** (D171), except the
  "not found" answers each step expects.
- **The record holds ids only**, never a secret: whether GitHub's OIDC provider existed, the
  deploy role's ARN, and the certificate's ARN and id (D115). The certificate's and the role's
  ARNs hold the account's id, and MAY be printed to the owner's terminal only.
- **The certificate's validation record is written through the `DnsWriter` protocol only**
  (`Context.dns`), and MUST stay: ACM renews the certificate through it.
"""

import contextlib
import dataclasses
import hashlib
import json
import re
from pathlib import Path
from typing import TYPE_CHECKING, cast
from urllib.parse import unquote

from botocore.exceptions import (
    BotoCoreError,
    ClientError,
    CredentialRetrievalError,
    NoCredentialsError,
    PartialCredentialsError,
    ProfileNotFound,
    SSOError,
    TokenRetrievalError,
)

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    CONTEXT_OIDC_PROVIDER_EXISTS,
    DATA_TABLE_NAME,
    GITHUB_OIDC_HOST,
    INSTANCE_VARIABLE,
    NAME_PREFIX,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
)
from itinerarywatch_setup import suggest
from itinerarywatch_setup.derive import PLACEHOLDER_DERIVED, derive_instance
from itinerarywatch_setup.errors import (
    CheckRefused,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.fork import read_fork
from itinerarywatch_setup.policies import POLICY_NAMES, rendered_policies
from itinerarywatch_setup.providers import CDK_CLI_VERSION
from itinerarywatch_setup.stages import StageReport, StageState
from itinerarywatch_setup.values import setup_command, unsaved_address

if TYPE_CHECKING:
    from collections.abc import Iterator, Mapping

    from mypy_boto3_acm import ACMClient
    from mypy_boto3_acm.literals import CertificateStatusType
    from mypy_boto3_acm.type_defs import CertificateDetailTypeDef
    from mypy_boto3_cloudformation import CloudFormationClient
    from mypy_boto3_cloudformation.type_defs import StackTypeDef
    from mypy_boto3_iam import IAMClient

    from itinerarywatch_setup.fork import Fork
    from itinerarywatch_setup.stages import Context

STAGE_NAME = "aws"
# The provider's name, as a refusal names it (D171).
AWS = "AWS"
# The account's Lambda concurrency the stack needs: 8 reserved, and 100 Lambda keeps unreserved
# (docs/setup.md 1.2, 4).
LAMBDA_CONCURRENCY_NEEDED = 108
LAMBDA_QUOTA_CODE = "L-B99A9384"
LAMBDA_CONCURRENCY_ASKED = 1000
# API Gateway's service-linked role, which the execution policy MUST NOT make (D160).
API_GATEWAY_ROLE_NAME = "AWSServiceRoleForAPIGateway"
API_GATEWAY_SERVICE = "ops.apigateway.amazonaws.com"
# The CDK app's stacks, as `app.py` names them.
DEPLOY_ROLE_STACK_NAME = f"{NAME_PREFIX}-deploy-role"
APP_STACK_NAME = f"{NAME_PREFIX}-app"
DEPLOY_ROLE_OUTPUT = "DeployRoleArn"
TOOLKIT_STACK_PREFIX = "CDKToolkit-"
# IAM keeps at most five versions of a managed policy.
POLICY_VERSION_LIMIT = 5
# The certificate's waits, in seconds: for its validation record to appear, then for `ISSUED`.
CERTIFICATE_RECORD_INTERVAL = 5.0
CERTIFICATE_RECORD_LIMIT = 120.0
CERTIFICATE_ISSUED_INTERVAL = 15.0
CERTIFICATE_ISSUED_LIMIT = 900.0
CERTIFICATE_STATUSES: tuple[CertificateStatusType, ...] = ("PENDING_VALIDATION", "ISSUED")
ISSUED = "ISSUED"
PENDING_VALIDATION = "PENDING_VALIDATION"
# The record's keys.
OIDC_PROVIDER_EXISTED = "oidc_provider_existed"
DEPLOY_ROLE_ARN = "deploy_role_arn"
CERTIFICATE_ARN = "certificate_arn"
API_CERTIFICATE_ID = "api_certificate_id"
# The steps, as a refusal or a wait names them.
STEP_IDENTITY = "identity"
STEP_GUARD = "account-guard"
STEP_LAMBDA_LIMIT = "lambda-limit"
STEP_POLICIES = "policies"
STEP_BOOTSTRAP = "bootstrap"
STEP_OIDC_PROVIDER = "oidc-provider"
STEP_DEPLOY_ROLE = "deploy-role"
STEP_SERVICE_LINKED_ROLE = "service-linked-role"
STEP_CERTIFICATE = "certificate"
STEP_CERTIFICATE_VALIDATION = "certificate-validation"
# A stack whose status is one of these is complete, and one ending in `_IN_PROGRESS` is changing.
_COMPLETE = ("CREATE_COMPLETE", "UPDATE_COMPLETE")
_IN_PROGRESS = "_IN_PROGRESS"
_DELETED = "DELETE_COMPLETE"
_ARN_ACCOUNT_PART = 4
_IDEMPOTENCY_TOKEN_LENGTH = 32
_DEPLOY_ROLE_PRINTED = re.compile(
    rf"{re.escape(DEPLOY_ROLE_STACK_NAME)}\.{DEPLOY_ROLE_OUTPUT}\s*=\s*(?P<arn>arn:\S+)"
)
_OIDC_PROVIDER_TYPE = "AWS::IAM::OIDCProvider"
_OIDC_PROVIDER_SUFFIX = f":oidc-provider/{GITHUB_OIDC_HOST}"
# The errors that say the profile cannot sign in, which `check` refuses with what to do.
_SIGN_IN_ERRORS = (
    NoCredentialsError,
    PartialCredentialsError,
    CredentialRetrievalError,
    ProfileNotFound,
    TokenRetrievalError,
    SSOError,
    ClientError,
)


def _code(error: ClientError) -> str:
    return error.response.get("Error", {}).get("Code", "")


def _aws_words(error: ClientError) -> str:
    # AWS's own message, with its code; neither holds a credential.
    detail = error.response.get("Error", {})
    code = detail.get("Code") or "an error with no code"
    message = detail.get("Message") or "It gave no message."
    return f"{message} ({code}, at {error.operation_name})"


@contextlib.contextmanager
def _refusals(step: str) -> Iterator[None]:
    # An AWS refusal not handled inside stops the command with AWS's words and the step (D171).
    try:
        yield
    except ClientError as error:
        raise ProviderRefused(AWS, step, _aws_words(error)) from None
    except BotoCoreError as error:
        # Such as `EndpointConnectionError`: botocore's own failure, which no credential is in.
        raise ProviderRefused(AWS, step, f"{type(error).__name__}: {error}") from None


def _profile_args(context: Context) -> list[str]:
    # The CDK CLI ranks exported AWS keys above `AWS_PROFILE`, while boto3's session with a
    # profile ignores them; `--profile` makes the CDK CLI act as the account the guard checked.
    profile = context.values.aws_profile
    return ["--profile", profile] if profile else []


def _check_role_account(context: Context, account: str, role_arn: str) -> None:
    """Refuse a deploy role in another account than the guarded one.

    Raises:
        CheckRefused: The role's ARN names another account.
    """
    parts = role_arn.split(":")
    role_account = parts[_ARN_ACCOUNT_PART] if len(parts) > _ARN_ACCOUNT_PART else ""
    if role_account == account:
        return
    message = (
        f"The deploy role {role_arn} is not in the AWS account {account}, which"
        f" {_profile_words(context)} signs in to: the CDK CLI acted as another account. Unset the"
        " exported AWS keys (AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY and AWS_SESSION_TOKEN), then"
        " run the command again."
    )
    raise CheckRefused(message)


def _idempotency_token(domain: str, forgotten: str | None = None) -> str:
    """Return `RequestCertificate`'s token: 32 hexadecimal characters of a SHA-256.

    ACM takes at most 32 word characters, and for an hour answers the same token with the same
    certificate. A first request's token is the API domain's alone; a request that replaces a
    certificate the stage forgot also takes in that certificate's ARN, so that ACM does not hand
    back the one being replaced and the owner need not wait out the hour.
    """
    text = domain if forgotten is None else f"{domain} {forgotten}"
    return hashlib.sha256(text.encode()).hexdigest()[:_IDEMPOTENCY_TOKEN_LENGTH]


def policy_arn(account: str, name: str) -> str:
    """Return the ARN of the account's customer-managed policy `name`."""
    return f"arn:aws:iam::{account}:policy/{name}"


def toolkit_stack(context: Context) -> str:
    """Return the name of the bootstrap's stack, `CDKToolkit-<qualifier>`."""
    return f"{TOOLKIT_STACK_PREFIX}{context.values.bootstrap_qualifier}"


def _api_domain(context: Context) -> str:
    return f"{context.values.api_subdomain}.{context.values.domain}"


def _profile_words(context: Context) -> str:
    profile = context.values.aws_profile
    return f"the profile {profile}" if profile else "the default profile"


def find_stack(cloudformation: CloudFormationClient, name: str) -> StackTypeDef | None:
    """Return the stack named `name`, or `None` when there is none or it is deleted.

    Raises:
        ClientError: AWS refused, other than to say that the stack does not exist.
    """
    try:
        answer = cloudformation.describe_stacks(StackName=name)
    except ClientError as error:
        message = error.response.get("Error", {}).get("Message", "")
        if _code(error) == "ValidationError" and "does not exist" in message:
            return None
        raise
    for stack in answer.get("Stacks", []):
        if stack.get("StackStatus") != _DELETED:
            return stack
    return None


def policy_exists(iam: IAMClient, arn: str) -> bool:
    """Say whether the policy `arn` exists.

    Raises:
        ClientError: AWS refused, other than with `NoSuchEntity`.
    """
    try:
        iam.get_policy(PolicyArn=arn)
    except ClientError as error:
        if _code(error) == "NoSuchEntity":
            return False
        raise
    return True


def _table_exists(context: Context, name: str) -> bool:
    try:
        context.providers.aws.dynamodb().describe_table(TableName=name)
    except ClientError as error:
        if _code(error) == "ResourceNotFoundException":
            return False
        raise
    return True


def _parameters(stack: StackTypeDef) -> dict[str, str]:
    return {
        parameter.get("ParameterKey", ""): parameter.get("ParameterValue", "")
        for parameter in stack.get("Parameters", [])
    }


def _document(value: object) -> object:
    # IAM gives a policy's document URL-encoded; botocore decodes it to a dict, but a string is
    # read too, URL-decoded, then parsed.
    if isinstance(value, str):
        try:
            return cast("object", json.loads(unquote(value)))
        except json.JSONDecodeError:
            return value
    return value


class AwsStage:
    """`aws`: the policies, the bootstrap, the deploy role, and the API's certificate (D167).

    Each is found before it is made (docs/epics/v0.10.md, "The stages", 3), and the
    service-linked role API Gateway needs is made with them (D160).
    """

    name: str = STAGE_NAME
    summary: str = "Make the policies, the bootstrap, the deploy role and the API's certificate."
    description: str = (
        "Check the AWS sign-in, that the account is the one this instance was set up in or holds"
        " no other instance, and the account's Lambda concurrency limit.\n"
        "Then create the three scoped policies from infra/policies/, rendered for the region and"
        " the bootstrap qualifier, or bring each to the file's document.\n"
        "Then bootstrap the region with the qualifier and the two execution policies, deploy the"
        " deploy-role stack, and make API Gateway's service-linked role.\n"
        "Then find or request the API's certificate, write its validation record to the zone, and"
        " wait for it to be issued.\n"
        "Run it from infra/ of your fork's clone; run again, it finds what an earlier run made."
    )

    # The checks.

    def check(self, context: Context) -> None:
        """Check the directory, the sign-in, the account guard and the Lambda limit; read only.

        Raises:
            CheckRefused: The command is not run from `infra/`, the profile cannot sign in, the
                account is not the recorded one, or it holds another instance's resources.
            WaitingOnOwner: The account's Lambda concurrency limit is below 108.
            ProviderRefused: AWS refused a read.
        """
        cwd = Path.cwd()
        if not (cwd / "cdk.json").is_file() or not (cwd / "policies").is_dir():
            message = (
                f"The current directory, {cwd}, holds no cdk.json and policies/. Run the command"
                " from infra/ of your fork's clone."
            )
            raise CheckRefused(message)
        account = self._account(context)
        self._guard(context, account)
        self._check_lambda_limit(context)

    def _account(self, context: Context) -> str:
        """Return the account the profile signs in to.

        Raises:
            CheckRefused: The profile cannot sign in.
        """
        profile = context.values.aws_profile
        login = f"aws sso login --profile {suggest.quoted(profile)}" if profile else "aws sso login"
        try:
            answer = context.providers.aws.sts().get_caller_identity()
        except _SIGN_IN_ERRORS as error:
            message = (
                f"AWS cannot sign in as {_profile_words(context)}: {error}. Sign in to it, such"
                f" as with `{login}`, or configure it as docs/setup.md 1.2 says, then run the"
                " command again."
            )
            raise CheckRefused(message) from None
        except BotoCoreError as error:
            words = f"{type(error).__name__}: {error}"
            raise ProviderRefused(AWS, STEP_IDENTITY, words) from None
        account = answer.get("Account")
        if not account:
            message = (
                f"AWS named no account for {_profile_words(context)}. Configure it as"
                " docs/setup.md 1.2 says, then run the command again."
            )
            raise CheckRefused(message)
        return account

    def _guard(self, context: Context, account: str) -> None:
        """Refuse another account than the recorded one, or a new one holding an instance (D179).

        Raises:
            CheckRefused: The account differs from the recorded one, or holds another
                instance's policies, stacks or table.
            ProviderRefused: AWS refused a read.
        """
        recorded = context.saved.account_id
        if recorded is not None:
            if recorded != account:
                message = (
                    f"As {_profile_words(context)}, AWS signs in to the account {account}, but"
                    f" this instance was set up in the account {recorded}. Switch the profile to"
                    f" the account {recorded}, then run the command again."
                )
                raise CheckRefused(message)
            # The instance's own resources are its own (D179): no other-instance check.
            return
        found: list[str] = []
        aws = context.providers.aws
        with _refusals(STEP_GUARD):
            iam = aws.iam()
            found.extend(
                f"the policy {name}"
                for name in POLICY_NAMES
                if policy_exists(iam, policy_arn(account, name))
            )
            cloudformation = aws.cloudformation()
            found.extend(
                f"the stack {name}"
                for name in (DEPLOY_ROLE_STACK_NAME, APP_STACK_NAME)
                if find_stack(cloudformation, name) is not None
            )
            if _table_exists(context, DATA_TABLE_NAME):
                found.append(f"the table {DATA_TABLE_NAME}")
        if found:
            message = (
                f"The AWS account {account} already holds an ItineraryWatch instance's resources:"
                f" {', '.join(found)}. An instance needs an AWS account of its own (docs/setup.md"
                " 1.2): switch the profile to a new account, then run the command again."
            )
            raise CheckRefused(message)

    def guarded_account(self, context: Context) -> str:
        """Return the account the profile signs in to, once it is the one this stage recorded.

        It is this stage's own guard (D168, D185, D191, 3): its sign-in, then its comparison with
        the recorded account. A stage after `aws` MUST NOT write to AWS, or to anything AWS's
        answers decide, without it; `ses` and `deploy` call it, through `guarded_account`.

        Raises:
            CheckRefused: No account is recorded yet, the profile cannot sign in, or it signs in
                to another account than the recorded one.
            ProviderRefused: AWS refused the sign-in's read.
        """
        if context.saved.account_id is None:
            setup_aws = setup_command(context.values, context.saved, "aws")
            address = unsaved_address(context.values, context.saved)
            message = (
                f"The aws stage has not recorded the AWS account yet. Run `{setup_aws}` first"
                f"{address}, then run the command again."
            )
            raise CheckRefused(message)
        account = self._account(context)
        self._guard(context, account)
        return account

    def _check_lambda_limit(self, context: Context) -> None:
        """Ask the owner to raise the account's Lambda concurrency limit when it is below 108.

        Raises:
            WaitingOnOwner: The limit is below 108; the message gives the exact command.
            ProviderRefused: AWS refused the read.
        """
        with _refusals(STEP_LAMBDA_LIMIT):
            settings = context.providers.aws.lambda_().get_account_settings()
        limit = settings.get("AccountLimit", {}).get("ConcurrentExecutions", 0)
        if limit >= LAMBDA_CONCURRENCY_NEEDED:
            return
        region = context.values.aws_region
        command = (
            "aws service-quotas request-service-quota-increase --service-code lambda --quota-code"
            f" {LAMBDA_QUOTA_CODE} --desired-value {LAMBDA_CONCURRENCY_ASKED} --region {region}"
        )
        if context.values.aws_profile:
            command += f" --profile {context.values.aws_profile}"
        message = (
            f"The account's Lambda concurrency limit in {region} is {limit}, and the instance needs"
            f" at least {LAMBDA_CONCURRENCY_NEEDED} (docs/setup.md 1.2, 4). Ask AWS for"
            f" {LAMBDA_CONCURRENCY_ASKED} with `{command}`, which can take hours to be granted."
            " If one was already asked for, wait for AWS to grant it. Then run the command again."
        )
        raise WaitingOnOwner(STEP_LAMBDA_LIMIT, message)

    # The plan.

    def plan(self, context: Context) -> list[str]:
        """Return what `run` would do, one line each, calling no provider."""
        values = context.values
        toolkit = toolkit_stack(context)
        profile = _profile_words(context)
        return [
            (
                f"Sign in to AWS as {profile} in {values.aws_region}, and check that the account"
                " is the one this instance was set up in, or holds no other instance."
            ),
            "Read the fork's GitHub keys from the clone's origin and gh.",
            (
                f"Create the policies {', '.join(POLICY_NAMES)} from infra/policies/, rendered for"
                f" {values.aws_region} and the qualifier {values.bootstrap_qualifier}, or bring"
                " each to the file's document."
            ),
            (
                f"Bootstrap {values.aws_region} as the stack {toolkit}, with the qualifier"
                f" {values.bootstrap_qualifier} and the policies {CFN_EXEC_POLICY_NAME} and"
                f" {CFN_EXEC_2_POLICY_NAME}, unless it already is."
            ),
            "Decide once whether GitHub's OIDC provider already existed in the account.",
            (
                f"Deploy the stack {DEPLOY_ROLE_STACK_NAME} with the CDK CLI {CDK_CLI_VERSION} and"
                f" {toolkit}, and record its {DEPLOY_ROLE_OUTPUT}."
            ),
            f"Make API Gateway's service-linked role, {API_GATEWAY_ROLE_NAME}, unless it exists.",
            (
                f"Find or request the certificate for {_api_domain(context)} in"
                f" {values.aws_region}, write its validation record to the zone, and wait for it"
                " to be issued."
            ),
        ]

    # The run.

    def run(self, context: Context) -> None:
        """Guard, then make or find each of the stage's resources, in order.

        Raises:
            CheckRefused: The account guard or the fork refused.
            WaitingOnWorld: The bootstrap is changing, or the certificate is not issued yet.
            ProviderRefused: AWS, GitHub or the CDK CLI refused.
        """
        account = self._account(context)
        self._guard(context, account)
        context.out.line(f"Signed in to the AWS account {account} as {_profile_words(context)}.")
        fork = read_fork(context)
        context.out.line(f"The fork is {fork.full_name}.")
        # The account is recorded just before the first write, so that a run refused at the fork
        # fixes no account (D168).
        if context.saved.account_id is None:
            context.saved.account_id = account
            context.save()
        self._policies(context, account)
        environment = self._cdk_environment(context, fork)
        self._bootstrap(context, account, environment)
        existed = self._oidc_provider_existed(context)
        self._deploy_role(context, account, environment, existed=existed)
        self._service_linked_role(context)
        self._certificate(context)

    def _policies(self, context: Context, account: str) -> None:
        """Create each policy, or bring it to the file's document; leave one already right."""
        values = context.values
        documents = rendered_policies(values.aws_region, values.bootstrap_qualifier)
        iam = context.providers.aws.iam()
        with _refusals(STEP_POLICIES):
            for name, document in documents.items():
                arn = policy_arn(account, name)
                try:
                    answer = iam.get_policy(PolicyArn=arn)
                except ClientError as error:
                    if _code(error) != "NoSuchEntity":
                        raise
                    iam.create_policy(
                        PolicyName=name,
                        PolicyDocument=json.dumps(document),
                        Tags=[{"Key": PROJECT_TAG_KEY, "Value": PROJECT_TAG_VALUE}],
                    )
                    context.out.line(f"Created the policy {name}.")
                    continue
                version = answer.get("Policy", {}).get("DefaultVersionId", "")
                current = iam.get_policy_version(PolicyArn=arn, VersionId=version)
                if _document(current.get("PolicyVersion", {}).get("Document")) == document:
                    context.out.line(f"The policy {name} already holds the file's document.")
                    continue
                versions = iam.list_policy_versions(PolicyArn=arn).get("Versions", [])
                if len(versions) >= POLICY_VERSION_LIMIT:
                    others = [each for each in versions if not each.get("IsDefaultVersion")]
                    oldest = min(others, key=lambda each: each["CreateDate"])
                    iam.delete_policy_version(PolicyArn=arn, VersionId=oldest["VersionId"])
                    context.out.line(
                        f"Deleted the policy {name}'s oldest version, {oldest['VersionId']}, to"
                        " make room for the new one."
                    )
                iam.create_policy_version(
                    PolicyArn=arn, PolicyDocument=json.dumps(document), SetAsDefault=True
                )
                context.out.line(f"Updated the policy {name} to the file's document.")

    def _cdk_environment(self, context: Context, fork: Fork) -> dict[str, str]:
        """Return the CDK CLI's environment: the region, the profile, and the instance's values.

        `ITINERARYWATCH_INSTANCE` holds the fork's real keys and placeholders for the rest, as
        docs/setup-by-hand.md 2.1 does: the deploy-role stack reads only the region, the qualifier
        and the GitHub keys.
        """
        values = context.values
        derived = dataclasses.replace(
            PLACEHOLDER_DERIVED,
            github_repository=fork.full_name,
            github_owner_id=fork.owner_id,
            github_repository_id=fork.repository_id,
        )
        environment = {
            "AWS_REGION": values.aws_region,
            "AWS_DEFAULT_REGION": values.aws_region,
            INSTANCE_VARIABLE: json.dumps(derive_instance(values, derived)),
        }
        if values.aws_profile:
            environment["AWS_PROFILE"] = values.aws_profile
        return environment

    def _bootstrap(self, context: Context, account: str, environment: Mapping[str, str]) -> None:
        """Bootstrap the region with the qualifier and the two execution policies, unless it is.

        Raises:
            WaitingOnWorld: The toolkit stack is changing.
            ProviderRefused: AWS or the CDK CLI refused.
        """
        values = context.values
        qualifier = values.bootstrap_qualifier
        toolkit = toolkit_stack(context)
        execution = [policy_arn(account, CFN_EXEC_POLICY_NAME)]
        execution.append(policy_arn(account, CFN_EXEC_2_POLICY_NAME))
        with _refusals(STEP_BOOTSTRAP):
            stack = find_stack(context.providers.aws.cloudformation(), toolkit)
        if stack is not None:
            status = stack.get("StackStatus", "")
            parameters = _parameters(stack)
            if (
                status in _COMPLETE
                and parameters.get("Qualifier") == qualifier
                and parameters.get("CloudFormationExecutionPolicies") == ",".join(execution)
            ):
                context.out.line(f"The bootstrap {toolkit} is already as it should be.")
                return
            if status.endswith(_IN_PROGRESS):
                setup_aws = setup_command(values, context.saved, "aws")
                address = unsaved_address(values, context.saved)
                message = (
                    f"The bootstrap's stack {toolkit} is {status}. Wait for it to finish, then run"
                    f" `{setup_aws}` again{address}."
                )
                raise WaitingOnWorld(STEP_BOOTSTRAP, message)
        context.out.line(f"Bootstrapping {values.aws_region} as {toolkit}.")
        context.providers.cdk.cdk(
            [
                "bootstrap",
                f"aws://{account}/{values.aws_region}",
                "--qualifier",
                qualifier,
                "--toolkit-stack-name",
                toolkit,
                "--cloudformation-execution-policies",
                execution[0],
                "--cloudformation-execution-policies",
                execution[1],
                "--tags",
                f"{PROJECT_TAG_KEY}={PROJECT_TAG_VALUE}",
                *_profile_args(context),
            ],
            step=STEP_BOOTSTRAP,
            env=environment,
        )

    def _oidc_provider_existed(self, context: Context) -> bool:
        """Decide once whether GitHub's OIDC provider existed before the deploy-role stack.

        The record's answer stands; else the stack's own resources say whether it made one; else
        the account's providers say whether one is there. The answer is saved before the deploy.
        """
        record = context.record(STAGE_NAME)
        recorded = record.get(OIDC_PROVIDER_EXISTED)
        if isinstance(recorded, bool):
            return recorded
        aws = context.providers.aws
        with _refusals(STEP_OIDC_PROVIDER):
            cloudformation = aws.cloudformation()
            if find_stack(cloudformation, DEPLOY_ROLE_STACK_NAME) is not None:
                types: list[str] = []
                token: str | None = None
                while True:
                    page = (
                        cloudformation.list_stack_resources(
                            StackName=DEPLOY_ROLE_STACK_NAME, NextToken=token
                        )
                        if token
                        else cloudformation.list_stack_resources(StackName=DEPLOY_ROLE_STACK_NAME)
                    )
                    types.extend(
                        each.get("ResourceType", "")
                        for each in page.get("StackResourceSummaries", [])
                    )
                    token = page.get("NextToken")
                    if not token:
                        break
                existed = _OIDC_PROVIDER_TYPE not in types
            else:
                providers = aws.iam().list_open_id_connect_providers()
                existed = any(
                    each.get("Arn", "").endswith(_OIDC_PROVIDER_SUFFIX)
                    for each in providers.get("OpenIDConnectProviderList", [])
                )
        record[OIDC_PROVIDER_EXISTED] = existed
        context.save()
        context.out.line(
            "GitHub's OIDC provider existed before the deploy role, so the stack uses it."
            if existed
            else "GitHub's OIDC provider is the deploy-role stack's own."
        )
        return existed

    def _deploy_role(
        self, context: Context, account: str, environment: Mapping[str, str], *, existed: bool
    ) -> None:
        """Deploy the deploy-role stack, every time, check its role's account, and record its ARN.

        Raises:
            CheckRefused: The role is in another account than the guarded one: the CDK CLI
                acted as other credentials than the profile's.
            ProviderRefused: The CDK CLI or AWS refused, or the stack has no `DeployRoleArn`.
        """
        args = [
            "deploy",
            DEPLOY_ROLE_STACK_NAME,
            "--exclusively",
            "--toolkit-stack-name",
            toolkit_stack(context),
            "--require-approval",
            "never",
        ]
        if existed:
            args += ["-c", f"{CONTEXT_OIDC_PROVIDER_EXISTS}=true"]
        args += _profile_args(context)
        context.out.line(f"Deploying the stack {DEPLOY_ROLE_STACK_NAME}.")
        result = context.providers.cdk.cdk(args, step=STEP_DEPLOY_ROLE, env=environment)
        # The CDK CLI prints the stack's outputs as `<stack>.<key> = <value>`: the role it names
        # is in the account the CDK CLI acted as, which the read below cannot see.
        for printed in _DEPLOY_ROLE_PRINTED.finditer(f"{result.stdout}\n{result.stderr}"):
            _check_role_account(context, account, printed["arn"])
        with _refusals(STEP_DEPLOY_ROLE):
            stack = find_stack(context.providers.aws.cloudformation(), DEPLOY_ROLE_STACK_NAME)
        outputs = {
            output.get("OutputKey", ""): output.get("OutputValue", "")
            for output in (stack.get("Outputs", []) if stack is not None else [])
        }
        role_arn = outputs.get(DEPLOY_ROLE_OUTPUT)
        if not role_arn:
            words = f"The stack {DEPLOY_ROLE_STACK_NAME} has no output {DEPLOY_ROLE_OUTPUT}."
            raise ProviderRefused(AWS, STEP_DEPLOY_ROLE, words)
        _check_role_account(context, account, role_arn)
        context.record(STAGE_NAME)[DEPLOY_ROLE_ARN] = role_arn
        context.save()
        context.out.line(f"The deploy role is {role_arn}.")

    def _service_linked_role(self, context: Context) -> None:
        """Make API Gateway's service-linked role, unless the account holds it (D160)."""
        iam = context.providers.aws.iam()
        with _refusals(STEP_SERVICE_LINKED_ROLE):
            try:
                iam.get_role(RoleName=API_GATEWAY_ROLE_NAME)
            except ClientError as error:
                if _code(error) != "NoSuchEntity":
                    raise
            else:
                context.out.line(f"The role {API_GATEWAY_ROLE_NAME} is already there.")
                return
            try:
                iam.create_service_linked_role(AWSServiceName=API_GATEWAY_SERVICE)
            except ClientError as error:
                message = error.response.get("Error", {}).get("Message", "")
                if _code(error) != "InvalidInput" or "has been taken" not in message:
                    raise
        context.out.line(f"Made the role {API_GATEWAY_ROLE_NAME}.")

    def _certificate(self, context: Context) -> None:
        """Find or request the API's certificate, write its validation record, wait for `ISSUED`.

        Raises:
            WaitingOnWorld: Its validation record or its issue did not come within the limit.
            ProviderRefused: AWS refused, or the certificate's status is neither pending nor
                issued.
        """
        acm = context.providers.aws.acm()
        domain = _api_domain(context)
        record = context.record(STAGE_NAME)
        with _refusals(STEP_CERTIFICATE):
            recorded = record.get(CERTIFICATE_ARN)
            arn = self._find_certificate(context, acm, record, domain)
            # A recorded certificate that was not found again was forgotten, and is replaced.
            forgotten = recorded if isinstance(recorded, str) and recorded else None
            if arn is None:
                answer = acm.request_certificate(
                    DomainName=domain,
                    ValidationMethod="DNS",
                    IdempotencyToken=_idempotency_token(domain, forgotten),
                    Tags=[{"Key": PROJECT_TAG_KEY, "Value": PROJECT_TAG_VALUE}],
                )
                arn = answer["CertificateArn"]
                context.out.line(f"Requested the certificate for {domain}: {arn}.")
            else:
                context.out.line(f"The certificate for {domain} is {arn}.")
            record[CERTIFICATE_ARN] = arn
            record[API_CERTIFICATE_ID] = arn.rsplit("certificate/", 1)[-1]
            context.save()
            validation = self._validation_record(context, acm, arn)
        name = validation["Name"].removesuffix(".")
        value = validation["Value"].removesuffix(".")
        context.dns().ensure_record(
            name, validation["Type"], value, step=STEP_CERTIFICATE_VALIDATION
        )
        context.out.line(f"The certificate's validation record {name} is in the zone.")
        with _refusals(STEP_CERTIFICATE):
            self._wait_for_issued(context, acm, arn, domain)
        context.out.line(f"The certificate for {domain} is issued.")

    def _find_certificate(
        self, context: Context, acm: ACMClient, record: Mapping[str, object], domain: str
    ) -> str | None:
        """Return the certificate's ARN: the record's, else the one tagged as the instance's.

        A recorded certificate that is gone, or is neither pending nor issued (such as one whose
        validation timed out), is forgotten, and the search runs; one that is still there is
        left for the owner to delete.

        Raises:
            ClientError: AWS refused, other than to say that the recorded one is gone.
        """
        recorded = record.get(CERTIFICATE_ARN)
        if isinstance(recorded, str) and recorded:
            try:
                answer = acm.describe_certificate(CertificateArn=recorded)
            except ClientError as error:
                if _code(error) != "ResourceNotFoundException":
                    raise
            else:
                status = answer["Certificate"].get("Status", "")
                if status in CERTIFICATE_STATUSES:
                    return recorded
                context.out.line(
                    f"The recorded certificate {recorded} is {status}, so a new one is found or"
                    " requested. The old one is left for you to delete, in ACM's console or with"
                    f" `aws acm delete-certificate --certificate-arn {recorded}`."
                )
        candidates: list[str] = []
        token: str | None = None
        while True:
            page = (
                acm.list_certificates(
                    CertificateStatuses=list(CERTIFICATE_STATUSES), NextToken=token
                )
                if token
                else acm.list_certificates(CertificateStatuses=list(CERTIFICATE_STATUSES))
            )
            candidates.extend(
                summary["CertificateArn"]
                for summary in page.get("CertificateSummaryList", [])
                if summary.get("DomainName") == domain and "CertificateArn" in summary
            )
            token = page.get("NextToken")
            if not token:
                break
        for arn in candidates:
            tags = acm.list_tags_for_certificate(CertificateArn=arn).get("Tags", [])
            if any(
                tag.get("Key") == PROJECT_TAG_KEY and tag.get("Value") == PROJECT_TAG_VALUE
                for tag in tags
            ):
                return arn
        return None

    def _validation_record(self, context: Context, acm: ACMClient, arn: str) -> dict[str, str]:
        """Read the certificate until its DNS validation record is there, up to the limit.

        Raises:
            WaitingOnWorld: The record did not appear within 120 seconds.
            ProviderRefused: The certificate is neither pending nor issued.
        """
        start = context.monotonic()
        while True:
            certificate = acm.describe_certificate(CertificateArn=arn)["Certificate"]
            self._refuse_failed(certificate)
            options = certificate.get("DomainValidationOptions", [])
            resource = options[0].get("ResourceRecord") if options else None
            if resource is not None:
                return {
                    "Name": resource["Name"],
                    "Type": resource["Type"],
                    "Value": resource["Value"],
                }
            if context.monotonic() - start >= CERTIFICATE_RECORD_LIMIT:
                setup_aws = setup_command(context.values, context.saved, "aws")
                address = unsaved_address(context.values, context.saved)
                message = (
                    f"ACM has not given the certificate's validation record within"
                    f" {CERTIFICATE_RECORD_LIMIT:.0f} seconds. Run `{setup_aws}` again{address} in"
                    " a few minutes."
                )
                raise WaitingOnWorld(STEP_CERTIFICATE, message)
            context.sleep(CERTIFICATE_RECORD_INTERVAL)

    def _wait_for_issued(self, context: Context, acm: ACMClient, arn: str, domain: str) -> None:
        """Read the certificate until it is `ISSUED`, up to the limit.

        Raises:
            WaitingOnWorld: It is still pending validation after 900 seconds.
            ProviderRefused: Its status is neither pending nor issued.
        """
        start = context.monotonic()
        while True:
            certificate = acm.describe_certificate(CertificateArn=arn)["Certificate"]
            self._refuse_failed(certificate)
            if certificate.get("Status") == ISSUED:
                return
            if context.monotonic() - start >= CERTIFICATE_ISSUED_LIMIT:
                setup_aws = setup_command(context.values, context.saved, "aws")
                address = unsaved_address(context.values, context.saved)
                message = (
                    f"The certificate for {domain} is still pending validation after"
                    f" {CERTIFICATE_ISSUED_LIMIT:.0f} seconds; DNS validation can take a while."
                    f" Run `{setup_aws}` again{address} later."
                )
                raise WaitingOnWorld(STEP_CERTIFICATE, message)
            context.sleep(CERTIFICATE_ISSUED_INTERVAL)

    @staticmethod
    def _refuse_failed(certificate: CertificateDetailTypeDef) -> None:
        status = certificate.get("Status", "")
        if status in (ISSUED, PENDING_VALIDATION):
            return
        reason = certificate.get("FailureReason")
        words = (
            f"The certificate is {status}: {reason}" if reason else f"The certificate is {status}."
        )
        raise ProviderRefused(AWS, STEP_CERTIFICATE, words)

    # The state.

    def state(self, context: Context) -> StageReport:
        """Say whether the policies, the stacks, the role and the certificate are all there.

        It reads only. With no account recorded, the stage has not run; signed in to another
        account than the recorded one, it reads nothing of that account.

        Raises:
            CheckRefused: The profile cannot sign in.
            ProviderRefused: AWS refused a read.
        """
        account = context.saved.account_id
        if account is None:
            return self._not_done("Not run yet.")
        current = self._account(context)
        if current != account:
            return self._not_done(
                f"As {_profile_words(context)}, AWS signs in to the account {current}, but this"
                f" instance was set up in the account {account}."
            )
        with _refusals(STAGE_NAME):
            missing = (
                self._missing_policy(context, account)
                or self._missing_stack(context)
                or self._missing_role(context)
                or self._missing_certificate(context)
            )
        if missing is not None:
            return self._not_done(missing)
        return StageReport(self.name, StageState.DONE)

    def _missing_policy(self, context: Context, account: str) -> str | None:
        iam = context.providers.aws.iam()
        for name in POLICY_NAMES:
            if not policy_exists(iam, policy_arn(account, name)):
                return f"The policy {name} does not exist."
        return None

    def _missing_stack(self, context: Context) -> str | None:
        cloudformation = context.providers.aws.cloudformation()
        for name in (toolkit_stack(context), DEPLOY_ROLE_STACK_NAME):
            stack = find_stack(cloudformation, name)
            if stack is None:
                return f"The stack {name} does not exist."
            status = stack.get("StackStatus", "")
            if status not in _COMPLETE:
                return f"The stack {name} is {status}."
        return None

    def _missing_role(self, context: Context) -> str | None:
        try:
            context.providers.aws.iam().get_role(RoleName=API_GATEWAY_ROLE_NAME)
        except ClientError as error:
            if _code(error) != "NoSuchEntity":
                raise
            return f"The role {API_GATEWAY_ROLE_NAME} does not exist."
        return None

    def _missing_certificate(self, context: Context) -> str | None:
        arn = context.record(STAGE_NAME).get(CERTIFICATE_ARN)
        if not isinstance(arn, str) or not arn:
            return "No certificate is recorded."
        try:
            answer = context.providers.aws.acm().describe_certificate(CertificateArn=arn)
        except ClientError as error:
            if _code(error) != "ResourceNotFoundException":
                raise
            return "The recorded certificate does not exist."
        status = answer["Certificate"].get("Status", "")
        if status != ISSUED:
            return f"The certificate is {status}, not issued."
        return None

    def _not_done(self, detail: str) -> StageReport:
        return StageReport(self.name, StageState.NOT_DONE, detail)


STAGE = AwsStage()


def guarded_account(context: Context) -> str:
    """Return the account the profile signs in to, once it is the one this stage recorded.

    `AwsStage.guarded_account`, the account guard (D168, D191, 3), as a function.

    Raises:
        CheckRefused: No account is recorded yet, the profile cannot sign in, or it signs in to
            another account than the recorded one.
        ProviderRefused: AWS refused the sign-in's read.
    """
    return STAGE.guarded_account(context)
