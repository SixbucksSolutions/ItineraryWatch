"""Tests of the IAM policy documents in `policies/` (D47)."""

import json
import re
from fnmatch import fnmatchcase
from pathlib import Path
from typing import Any

import pytest

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    NAME_PREFIX,
    PERMISSIONS_BOUNDARY_NAME,
)

POLICIES = Path(__file__).parent.parent / "policies"
# The region the policy files are written for, which each regional ARN and condition in them
# names. They hold the region and the bootstrap's qualifier as they are applied to the first
# instance's account (D147, 8); how another instance's are written is open (E0.9-T01-S01's PR).
REGION = "us-east-2"
# The execution policy is split in two files, attached together to the execution role.
EXECUTION = (CFN_EXEC_POLICY_NAME, CFN_EXEC_2_POLICY_NAME)
NAMES = (*EXECUTION, PERMISSIONS_BOUNDARY_NAME)
ACCOUNT_VARIABLE = "${aws:PrincipalAccount}"
# The account a request is made in, which the policy variable stands for in these tests.
ACCOUNT = "123456789012"
OTHER_ACCOUNT = "999999999999"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT_VARIABLE}:policy/{PERMISSIONS_BOUNDARY_NAME}"
# IAM's limit on a customer-managed policy, which does not count white space.
MANAGED_POLICY_LIMIT = 6144
# The IAM actions that put permissions on a role, which the execution policy MUST allow only with
# the boundary attached.
ROLE_PERMISSION_ACTIONS = {
    "iam:createrole",
    "iam:putrolepolicy",
    "iam:attachrolepolicy",
    "iam:putrolepermissionsboundary",
    "iam:deleterolepolicy",
    "iam:detachrolepolicy",
}
ROLE_PATTERN = f"arn:aws:iam::*:role/{NAME_PREFIX}-*"
# The project's functions, as a condition on `lambda:FunctionArn` names them (E0.7-T04-S01).
PROJECT_FUNCTIONS = f"arn:aws:lambda:us-east-2:*:function:{NAME_PREFIX}-*"


def _text(name: str) -> str:
    return (POLICIES / f"{name}.json").read_text()


def _policy(name: str) -> dict[str, Any]:
    document: dict[str, Any] = json.loads(_text(name))
    return document


def _statements(names: str | tuple[str, ...], effect: str | None = None) -> list[dict[str, Any]]:
    statements: list[dict[str, Any]] = [
        statement
        for name in ((names,) if isinstance(names, str) else names)
        for statement in _policy(name)["Statement"]
    ]
    return [s for s in statements if effect is None or s["Effect"] == effect]


def _listed(value: str | list[str]) -> list[str]:
    return [value] if isinstance(value, str) else value


def _matches(pattern: str, value: str) -> bool:
    # IAM's wildcards are `*` and `?`, and its action names ignore case.
    return fnmatchcase(value.lower(), pattern.lower())


def _allows(names: str | tuple[str, ...], action: str, resource: str) -> list[dict[str, Any]]:
    """Return the Allow statements of `names` that cover `action` on `resource` in ACCOUNT."""
    return [
        statement
        for statement in _statements(names, "Allow")
        if any(_matches(pattern, action) for pattern in _listed(statement["Action"]))
        and any(
            _matches(pattern.replace(ACCOUNT_VARIABLE, ACCOUNT), resource)
            for pattern in _listed(statement["Resource"])
        )
    ]


def test_the_policy_files_are_named_as_in_config() -> None:
    """The files are exactly the policies the README creates, by their names in config.py."""
    assert sorted(path.stem for path in POLICIES.glob("*.json")) == sorted(NAMES)


@pytest.mark.parametrize("name", NAMES)
def test_policy_parses_with_the_current_version(name: str) -> None:
    """Each document is JSON, with the version that policy variables need."""
    assert _policy(name)["Version"] == "2012-10-17"
    assert _statements(name)


@pytest.mark.parametrize("name", NAMES)
def test_policy_is_within_the_managed_policy_limit(name: str) -> None:
    """IAM refuses a managed policy over 6,144 characters, white space aside."""
    assert len(re.sub(r"\s", "", _text(name))) <= MANAGED_POLICY_LIMIT


@pytest.mark.parametrize("name", NAMES)
def test_policy_names_no_account_and_no_other_region(name: str) -> None:
    """No account id is committed (D3), and nothing names us-east-1 (D39)."""
    text = _text(name)
    assert re.search(r"\d{12}", text) is None
    assert "us-east-1" not in text


def _variable_before_the_resource(arn: str) -> bool:
    # IAM substitutes a policy variable in an ARN only after its fifth colon, in the resource
    # part; one in the account field, or anywhere before it, is not substituted.
    return "${" in ":".join(arn.split(":")[:5])


@pytest.mark.parametrize("name", NAMES)
def test_no_policy_variable_is_in_an_arns_account_field(name: str) -> None:
    """A variable MAY appear only in an ARN's resource part, after its fifth colon."""
    for statement in _statements(name):
        for resource in _listed(statement["Resource"]):
            assert not _variable_before_the_resource(resource), resource


def test_the_variable_check_can_find_one_in_the_account_field() -> None:
    """The check above finds a variable in the account field, so its silence means something."""
    assert _variable_before_the_resource(f"arn:aws:iam::{ACCOUNT_VARIABLE}:role/x")
    assert not _variable_before_the_resource(f"arn:aws:s3:::bucket-{ACCOUNT_VARIABLE}")


def test_the_account_check_can_find_an_account_id() -> None:
    """The account check above finds an id when one is there, so its silence means something."""
    assert re.search(r"\d{12}", "arn:aws:iam::123456789012:role/x") is not None


@pytest.mark.parametrize("name", NAMES)
def test_statements_have_unique_sids(name: str) -> None:
    """Each statement has its own Sid, which the README uses to name it."""
    sids = [statement["Sid"] for statement in _statements(name)]
    assert len(sids) == len(set(sids))


@pytest.mark.parametrize("name", NAMES)
def test_no_statement_allows_every_action_of_a_service(name: str) -> None:
    """No Allow statement grants `*`, `iam:*` or any whole service, nor uses NotAction."""
    for statement in _statements(name):
        assert "NotAction" not in statement
        assert "NotResource" not in statement
    for statement in _statements(name, "Allow"):
        for action in _listed(statement["Action"]):
            assert action != "*"
            assert not action.endswith(":*"), action


@pytest.mark.parametrize("name", NAMES)
def test_every_arn_is_in_us_east_2_or_global(name: str) -> None:
    """Every ARN's region is us-east-2, or empty for a global service such as IAM or S3."""
    for statement in _statements(name):
        for resource in _listed(statement["Resource"]):
            if resource == "*":
                continue
            assert resource.split(":")[3] in {"", REGION}, resource


@pytest.mark.parametrize("name", NAMES)
def test_an_allow_on_every_resource_is_held_to_us_east_2(name: str) -> None:
    """An action that takes no resource ARN is allowed only in us-east-2.

    The one such statement with a second condition, an event source mapping's create, MAY add only
    the function it maps to (E0.7-T04-S01).
    """
    for statement in _statements(name, "Allow"):
        if "*" in _listed(statement["Resource"]):
            condition = statement["Condition"]
            assert condition["StringEquals"] == {"aws:RequestedRegion": REGION}
            assert set(condition) <= {"StringEquals", "ArnLike"}
            if "ArnLike" in condition:
                assert condition["ArnLike"] == {"lambda:FunctionArn": PROJECT_FUNCTIONS}


def test_role_permissions_need_the_boundary() -> None:
    """Every Allow that puts permissions on a role carries the boundary condition (D47)."""
    found = 0
    for statement in _statements(EXECUTION, "Allow"):
        actions = {action.lower() for action in _listed(statement["Action"])}
        if actions & ROLE_PERMISSION_ACTIONS:
            found += 1
            assert statement["Condition"] == {
                "StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN},
            }
            assert statement["Resource"] == ROLE_PATTERN
    assert found == 1
    for action in ROLE_PERMISSION_ACTIONS:
        assert not any(
            _matches(pattern, action)
            for statement in _statements(EXECUTION, "Allow")
            if "Condition" not in statement
            for pattern in _listed(statement["Action"])
        ), action


def test_iam_is_allowed_only_on_project_roles_and_githubs_provider() -> None:
    """Every IAM Allow is on `itinerarywatch-*` roles or GitHub's OIDC provider, by ARN."""
    provider = "arn:aws:iam::*:oidc-provider/token.actions.githubusercontent.com"
    for statement in _statements(EXECUTION, "Allow"):
        if any(action.startswith("iam:") for action in _listed(statement["Action"])):
            assert all(action.startswith("iam:") for action in _listed(statement["Action"]))
            assert statement["Resource"] in {ROLE_PATTERN, provider}


def test_pass_role_names_the_services() -> None:
    """A role MAY be passed only to the services that run as one."""
    passing = _allows(EXECUTION, "iam:PassRole", f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-x")
    assert len(passing) == 1
    services = passing[0]["Condition"]["StringEquals"]["iam:PassedToService"]
    assert sorted(services) == [
        "apigateway.amazonaws.com",
        "lambda.amazonaws.com",
        "scheduler.amazonaws.com",
    ]


def test_another_boundary_and_removing_one_are_denied() -> None:
    """A role MUST NOT be created with another boundary or none, nor have its boundary removed."""
    denies = {statement["Sid"]: statement for statement in _statements(EXECUTION, "Deny")}
    other = denies["DenyOtherBoundary"]
    assert set(_listed(other["Action"])) == {"iam:CreateRole", "iam:PutRolePermissionsBoundary"}
    assert other["Resource"] == "*"
    assert other["Condition"] == {"StringNotEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}}
    removal = denies["DenyBoundaryRemoval"]
    assert removal["Action"] == "iam:DeleteRolePermissionsBoundary"
    assert removal["Resource"] == "*"


@pytest.mark.parametrize(
    "action",
    [
        "iam:CreatePolicyVersion",
        "iam:DeletePolicy",
        "iam:DeletePolicyVersion",
        "iam:SetDefaultPolicyVersion",
    ],
)
@pytest.mark.parametrize("name", NAMES)
def test_changing_any_of_the_policies_is_denied(action: str, name: str) -> None:
    """The execution policy MUST NOT let a template change any of the policies, its own included."""
    arn = f"arn:aws:iam::{ACCOUNT}:policy/{name}"
    denied = [
        statement
        for statement in _statements(CFN_EXEC_POLICY_NAME, "Deny")
        if any(_matches(pattern, action) for pattern in _listed(statement["Action"]))
        and any(_matches(pattern, arn) for pattern in _listed(statement["Resource"]))
    ]
    assert denied
    assert not _allows(EXECUTION, action, arn)


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("iam:CreateRole", f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-github-deploy"),
        ("iam:PutRolePolicy", f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-app-FnServiceRole-ABC"),
        ("iam:PassRole", f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-app-FnServiceRole-ABC"),
        (
            "iam:CreateOpenIDConnectProvider",
            f"arn:aws:iam::{ACCOUNT}:oidc-provider/token.actions.githubusercontent.com",
        ),
        (
            "lambda:CreateFunction",
            f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-app-Fn-1",
        ),
        (
            "dynamodb:CreateTable",
            f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/itinerarywatch-app-T-1",
        ),
        (
            "logs:CreateLogGroup",
            f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:itinerarywatch-app-L-1",
        ),
        (
            "iam:ListOpenIDConnectProviderTags",
            f"arn:aws:iam::{ACCOUNT}:oidc-provider/token.actions.githubusercontent.com",
        ),
        (
            "logs:GetDataProtectionPolicy",
            f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-app-Fn-1",
        ),
        ("s3:GetObject", f"arn:aws:s3:::cdk-itinwatch-assets-{ACCOUNT}-us-east-2/a.zip"),
        (
            "ssm:GetParameters",
            f"arn:aws:ssm:us-east-2:{ACCOUNT}:parameter/cdk-bootstrap/itinwatch/version",
        ),
    ],
)
def test_the_execution_policy_allows_what_the_stacks_create(action: str, resource: str) -> None:
    """The names CloudFormation and CDK give ItineraryWatch's resources are covered."""
    assert _allows(EXECUTION, action, resource)


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("iam:CreateRole", f"arn:aws:iam::{ACCOUNT}:role/agentspace-host"),
        (
            "iam:PassRole",
            f"arn:aws:iam::{ACCOUNT}:role/cdk-itinwatch-cfn-exec-role-{ACCOUNT}-us-east-2",
        ),
        ("lambda:CreateFunction", f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:agentspace-fn"),
        (
            "lambda:InvokeFunction",
            f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-app-Fn",
        ),
        (
            "lambda:CreateFunction",
            f"arn:aws:lambda:us-west-2:{ACCOUNT}:function:itinerarywatch-app-Fn",
        ),
        ("dynamodb:GetItem", f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/itinerarywatch-app-T-1"),
        ("s3:GetObject", f"arn:aws:s3:::cdk-hnb659fds-assets-{ACCOUNT}-us-east-2/a.zip"),
        (
            "secretsmanager:GetSecretValue",
            f"arn:aws:secretsmanager:us-east-2:{ACCOUNT}:secret:itinerarywatch-x",
        ),
        ("ec2:RunInstances", "*"),
    ],
)
def test_the_execution_policy_allows_nothing_else(action: str, resource: str) -> None:
    """Another project's resources, other regions and data-plane actions are not allowed."""
    assert not _allows(EXECUTION, action, resource)


def test_the_boundary_holds_no_iam_writes() -> None:
    """The boundary's only IAM action is passing a project role to the scheduler."""
    for statement in _statements(PERMISSIONS_BOUNDARY_NAME, "Allow"):
        for action in _listed(statement["Action"]):
            if action.startswith("iam:"):
                assert action == "iam:PassRole"
                assert statement["Resource"] == f"arn:aws:iam::*:role/{NAME_PREFIX}-*"
                assert statement["Condition"] == {
                    "StringEquals": {"iam:PassedToService": "scheduler.amazonaws.com"},
                }


def test_the_boundary_lets_a_role_assume_only_the_bootstrap_roles() -> None:
    """The boundary's sts:AssumeRole is on the `itinwatch` bootstrap's roles only."""
    assuming = [
        statement
        for statement in _statements(PERMISSIONS_BOUNDARY_NAME, "Allow")
        if "sts:AssumeRole" in _listed(statement["Action"])
    ]
    assert len(assuming) == 1
    assert assuming[0]["Resource"] == [
        f"arn:aws:iam::*:role/cdk-itinwatch-{kind}-role-{ACCOUNT_VARIABLE}-us-east-2"
        for kind in ("deploy", "file-publishing", "image-publishing")
    ]


@pytest.mark.parametrize("name", [*EXECUTION, PERMISSIONS_BOUNDARY_NAME])
def test_nothing_can_assume_the_lookup_role(name: str) -> None:
    """The bootstrap's lookup role holds ReadOnlyAccess across the shared account (D46)."""
    lookup = f"arn:aws:iam::{ACCOUNT}:role/cdk-itinwatch-lookup-role-{ACCOUNT}-us-east-2"
    assert not _allows(name, "sts:AssumeRole", lookup)


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        (
            "sts:AssumeRole",
            f"arn:aws:iam::{ACCOUNT}:role/cdk-itinwatch-deploy-role-{ACCOUNT}-us-east-2",
        ),
        (
            "lambda:InvokeFunction",
            f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-a-F",
        ),
        (
            "dynamodb:Query",
            f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/itinerarywatch-a-T/index/i",
        ),
        (
            "logs:PutLogEvents",
            f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-a:log-stream:s",
        ),
        ("ses:SendEmail", f"arn:aws:ses:us-east-2:{ACCOUNT}:identity/example.com"),
        (
            "secretsmanager:GetSecretValue",
            f"arn:aws:secretsmanager:us-east-2:{ACCOUNT}:secret:itinerarywatch-c-1",
        ),
    ],
)
def test_the_boundary_allows_what_the_app_needs(action: str, resource: str) -> None:
    """A role under the boundary reaches the project's own resources."""
    assert _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("lambda:InvokeFunction", f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:agentspace-fn"),
        (
            "sts:AssumeRole",
            f"arn:aws:iam::{OTHER_ACCOUNT}:role/cdk-itinwatch-deploy-role-{OTHER_ACCOUNT}-us-east-2",
        ),
        ("dynamodb:GetItem", f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/agentspace-table"),
        (
            "secretsmanager:GetSecretValue",
            f"arn:aws:secretsmanager:us-east-2:{ACCOUNT}:secret:other",
        ),
        (
            "sts:AssumeRole",
            f"arn:aws:iam::{ACCOUNT}:role/cdk-hnb659fds-deploy-role-{ACCOUNT}-us-east-2",
        ),
        ("iam:CreateRole", f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-x"),
        ("ssm:GetParameter", f"arn:aws:ssm:us-east-2:{ACCOUNT}:parameter/anything"),
    ],
)
def test_the_boundary_allows_nothing_outside_the_project(action: str, resource: str) -> None:
    """A role under the boundary reaches nothing of another project's."""
    assert not _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


REQUEST_TAG = {"StringEquals": {"aws:RequestTag/project": "itinerarywatch"}}
RESOURCE_TAG = {"StringEquals": {"aws:ResourceTag/project": "itinerarywatch"}}
API = "arn:aws:apigateway:us-east-2::"
IDENTITY = f"arn:aws:ses:us-east-2:{ACCOUNT}:identity/example.com"
CONFIGURATION_SET = f"arn:aws:ses:us-east-2:{ACCOUNT}:configuration-set/itinerarywatch-mail"


def _conditions(names: str | tuple[str, ...], action: str, resource: str) -> list[object]:
    """Return the condition of each Allow that covers the request, None for an unconditioned one."""
    return [statement.get("Condition") for statement in _allows(names, action, resource)]


@pytest.mark.parametrize("collection", ["/restapis", "/apis", "/domainnames"])
def test_creating_an_api_or_domain_needs_the_project_tag_in_the_request(collection: str) -> None:
    """A REST API, HTTP API or domain name MAY be created only tagged `project: itinerarywatch`."""
    assert _conditions(EXECUTION, "apigateway:POST", f"{API}{collection}") == [REQUEST_TAG]


@pytest.mark.parametrize(
    "path",
    [
        # A REST API and its children, which inherit its tags for access control.
        "/restapis/a1b2c3d4e5",
        "/restapis/a1b2c3d4e5/stages/prod",
        "/restapis/a1b2c3d4e5/deployments",
        "/restapis/a1b2c3d4e5/resources/r1/methods/GET",
        # A domain name and its mappings, which inherit its tags.
        "/domainnames/api.example.com",
        "/domainnames/api.example.com/basepathmappings",
        "/domainnames/api.example.com/apimappings/m1",
        # An HTTP API itself.
        "/apis/a1b2c3d4e5",
    ],
)
@pytest.mark.parametrize(
    "action",
    ["apigateway:POST", "apigateway:PUT", "apigateway:PATCH", "apigateway:DELETE"],
)
def test_changing_an_api_needs_its_project_tag(path: str, action: str) -> None:
    """Every change to an existing API, domain name or REST API child needs the resource tag."""
    assert _conditions(EXECUTION, action, f"{API}{path}") == [RESOURCE_TAG]


def test_changing_a_rest_api_policy_needs_its_project_tag() -> None:
    """A REST API's resource policy is changed only on a tagged API."""
    conditions = _conditions(EXECUTION, "apigateway:UpdateRestApiPolicy", f"{API}/restapis/a1")
    assert conditions == [RESOURCE_TAG]


@pytest.mark.parametrize(
    "path", ["/restapis/a1", "/apis/a1/routes/r1", "/domainnames/x", "/tags/x"]
)
def test_reading_an_api_is_unconditioned(path: str) -> None:
    """GET is allowed on every API Gateway resource in us-east-2, tagged or not."""
    assert None in _conditions(EXECUTION, "apigateway:GET", f"{API}{path}")


@pytest.mark.parametrize(
    "path",
    ["/apis/a1/routes", "/apis/a1/integrations/i1", "/apis/a1/stages/prod", "/apis/a1/deployments"],
)
def test_an_http_apis_children_stay_unconditioned(path: str) -> None:
    """A known gap: AWS documents tag inheritance for REST APIs only, not for HTTP API children.

    The README states it. A tag condition here could refuse T03's deploy, so the children of an
    HTTP API in us-east-2 MAY be changed without one; the API itself MAY not.
    """
    for action in ("apigateway:POST", "apigateway:PATCH", "apigateway:DELETE"):
        allowing = _allows(EXECUTION, action, f"{API}{path}")
        assert [statement["Sid"] for statement in allowing if "Condition" not in statement] == [
            "HttpApiChildren",
        ]


def test_api_tags_are_changed_without_a_condition() -> None:
    """A known gap: an API Gateway tags resource takes no tag condition key, so tagging is open."""
    for action in ("apigateway:POST", "apigateway:PUT", "apigateway:DELETE"):
        assert _conditions(EXECUTION, action, f"{API}/tags/arn%3Aaws%3Aapigateway") == [None]


@pytest.mark.parametrize(
    "path",
    ["/apis/ych8bs1p2b/stages", "/apis/a1/stages/$default", "/domainnames", "/domainnames/d1"],
)
def test_api_gateway_tag_actions_are_allowed(path: str) -> None:
    """`TagResource` and `UntagResource` are checked on a stage as it is made (#78's deploy).

    No tag condition: a stage has no tag before it is made, the same gap as `ApiTags`. Domains are
    included so that a domain's tags are not the next refused deploy.
    """
    for action in ("apigateway:TagResource", "apigateway:UntagResource"):
        assert [s["Sid"] for s in _allows(EXECUTION, action, f"{API}{path}")] == ["ApiTagActions"]


def test_an_http_api_is_tagged_on_create() -> None:
    """Making a tagged HTTP API is authorized as `POST` on its tags (E0.7-T04-S02's first deploy).

    No registry schema lists it: #77's deploy was refused `apigateway:POST` on this resource, the
    tags of `/v2/apis/*`, URL-encoded, and rolled back.
    """
    resource = f"{API}/tags/arn%3Aaws%3Aapigateway%3Aus-east-2%3A%3A%2Fv2%2Fapis%2F*"
    assert [s["Sid"] for s in _allows(EXECUTION, "apigateway:POST", resource)] == ["ApiTags"]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("ses:CreateEmailIdentity", IDENTITY),
        ("ses:CreateConfigurationSet", CONFIGURATION_SET),
    ],
)
def test_creating_email_resources_needs_the_project_tag_in_the_request(
    action: str,
    resource: str,
) -> None:
    """An SES identity or configuration set MAY be created only with the project tag."""
    assert _conditions(EXECUTION, action, resource) == [REQUEST_TAG]


@pytest.mark.parametrize("resource", [IDENTITY, CONFIGURATION_SET])
def test_tagging_email_resources_needs_the_project_tag(resource: str) -> None:
    """An SES resource MAY be tagged with the project tag in the request, or once it carries it.

    The identity's create handler calls `ses:TagResource` after the create, for tags the create's
    request did not carry, such as CloudFormation's own: without `EmailOwned`'s resource-tag
    allowance, the first deploy of the identity was refused (run 46765939000, D101).
    """
    assert _conditions(EXECUTION, "ses:TagResource", resource) == [REQUEST_TAG, RESOURCE_TAG]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("ses:DeleteEmailIdentity", IDENTITY),
        ("ses:PutEmailIdentityDkimAttributes", IDENTITY),
        ("ses:PutEmailIdentityMailFromAttributes", IDENTITY),
        ("ses:PutEmailIdentityConfigurationSetAttributes", IDENTITY),
        ("ses:UntagResource", IDENTITY),
        ("ses:DeleteConfigurationSet", CONFIGURATION_SET),
        ("ses:PutConfigurationSetSendingOptions", CONFIGURATION_SET),
        ("ses:CreateConfigurationSetEventDestination", CONFIGURATION_SET),
        ("ses:UpdateConfigurationSetEventDestination", CONFIGURATION_SET),
    ],
)
def test_changing_email_resources_needs_their_project_tag(action: str, resource: str) -> None:
    """Every change to an existing SES identity or configuration set needs the resource tag."""
    assert _conditions(EXECUTION, action, resource) == [RESOURCE_TAG]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("ses:GetEmailIdentity", IDENTITY),
        ("ses:GetConfigurationSet", CONFIGURATION_SET),
        ("ses:ListTagsForResource", IDENTITY),
    ],
)
def test_reading_email_resources_is_unconditioned(action: str, resource: str) -> None:
    """CloudFormation MAY read any SES identity, and project configuration sets, in us-east-2."""
    assert _conditions(EXECUTION, action, resource) == [None]


@pytest.mark.parametrize("action", ["ses:SendEmail", "ses:SendRawEmail"])
def test_the_boundary_sends_through_identities_with_no_tag_condition(action: str) -> None:
    """A role under the boundary sends through any identity in us-east-2, with no tag condition.

    SES does not give IAM an identity's tags when it authorizes a send, so a tag condition is never
    met: the notifier's first rehearsal send was refused on the tagged domain identity (D102). The
    role's own policy holds it to the sender.
    """
    assert _conditions(PERMISSIONS_BOUNDARY_NAME, action, IDENTITY) == [None]
    assert _conditions(PERMISSIONS_BOUNDARY_NAME, action, CONFIGURATION_SET) == [None]
    assert not _allows(
        PERMISSIONS_BOUNDARY_NAME, action, IDENTITY.replace("us-east-2", "us-west-2")
    )


# The deploy of E0.9-T01-S02 (D147, 9 and 10) removes two functions, their log groups, their roles
# and the probe's GitHub role, and updates the history role's one inline policy and its
# description. Every call CloudFormation makes to do it is already allowed, so that neither policy
# file changes for it, and `itinerarywatch-cfn-exec-2`, at IAM's limit of five versions (D117), is
# left alone.
REMOVED_FUNCTIONS = ("itinerarywatch-probe", "itinerarywatch-sailing-ids")
REMOVED_EXECUTION_ROLES = ("itinerarywatch-probe-execution", "itinerarywatch-sailing-ids-execution")
REMOVED_GITHUB_ROLE = "itinerarywatch-github-probe"
HISTORY_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-github-history"


def _function_arn(name: str) -> str:
    return f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:{name}"


def _log_group_arn(name: str) -> str:
    return f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/{name}"


def _role_arn(name: str) -> str:
    return f"arn:aws:iam::{ACCOUNT}:role/{name}"


REMOVAL_CALLS = [
    *[
        (action, _function_arn(name))
        for name in REMOVED_FUNCTIONS
        for action in (
            # AWS::Lambda::Function: its delete handler and the reads CloudFormation makes first.
            "lambda:DeleteFunction",
            "lambda:GetFunction",
            "lambda:ListTags",
            # The reserved concurrency, which the backfill's function held.
            "lambda:DeleteFunctionConcurrency",
            "lambda:GetFunctionConcurrency",
            # AWS::Lambda::EventInvokeConfig, which the backfill's function held.
            "lambda:DeleteFunctionEventInvokeConfig",
            "lambda:GetFunctionEventInvokeConfig",
        )
    ],
    *[
        (action, f"{_function_arn(name)}:$LATEST")
        for name in REMOVED_FUNCTIONS
        for action in (
            "lambda:DeleteFunctionEventInvokeConfig",
            "lambda:GetFunctionEventInvokeConfig",
        )
    ],
    # AWS::Logs::LogGroup, which goes with the stack (`RemovalPolicy.DESTROY`).
    *[
        (action, _log_group_arn(name))
        for name in REMOVED_FUNCTIONS
        for action in (
            "logs:DeleteLogGroup",
            "logs:DeleteRetentionPolicy",
            "logs:GetDataProtectionPolicy",
        )
    ],
    # AWS::IAM::Role, with inline policies and no managed one: the delete handler's calls.
    *[
        (action, _role_arn(name))
        for name in (*REMOVED_EXECUTION_ROLES, REMOVED_GITHUB_ROLE)
        for action in (
            "iam:DeleteRole",
            "iam:DeleteRolePolicy",
            "iam:DetachRolePolicy",
            "iam:GetRole",
            "iam:GetRolePolicy",
            "iam:ListRolePolicies",
            "iam:ListAttachedRolePolicies",
            "iam:ListInstanceProfilesForRole",
        )
    ],
    # The history role's `InvokeHistoryFunctions` policy, rewritten without the backfill's ARN.
    ("iam:PutRolePolicy", HISTORY_ROLE),
    ("iam:GetRolePolicy", HISTORY_ROLE),
    # The history role's description, which no longer names `deploy.yml`'s `sailing-ids` job.
    ("iam:UpdateRole", HISTORY_ROLE),
    ("iam:UpdateRoleDescription", HISTORY_ROLE),
]


@pytest.mark.parametrize(("action", "resource"), REMOVAL_CALLS)
def test_the_execution_policy_allows_the_removal_of_the_probe_and_the_backfill(
    action: str, resource: str
) -> None:
    """Each call the deploy makes to delete the two functions and three roles is allowed."""
    assert _allows(EXECUTION, action, resource)


@pytest.mark.parametrize("role", [*REMOVED_EXECUTION_ROLES, REMOVED_GITHUB_ROLE])
def test_the_removed_roles_policies_are_deleted_only_with_the_boundary(role: str) -> None:
    """Deleting a role's inline policy needs the boundary on the role, which each carries (D47)."""
    for action in ("iam:DeleteRolePolicy", "iam:DetachRolePolicy"):
        assert _conditions(EXECUTION, action, _role_arn(role)) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]


DATA_TABLE = f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/itinerarywatch-data"
REHEARSAL_TABLE = f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/itinerarywatch-rehearsal"
# Every action the CloudFormation registry schema of `AWS::DynamoDB::Table` lists for its create,
# read, update and delete handlers and its tagging, as of 2026-11-30 (E0.4-T01-S03). The list
# handler's one action, `dynamodb:ListTables`, is left out: a deploy never calls it, and it takes
# only Resource "*", which the execution policy MUST NOT be widened to.
TABLE_HANDLER_ACTIONS = {
    "dynamodb:AssociateTableReplica",
    "dynamodb:BatchWriteItem",
    "dynamodb:CreateTable",
    "dynamodb:CreateTableReplica",
    "dynamodb:DeleteItem",
    "dynamodb:DeleteResourcePolicy",
    "dynamodb:DeleteTable",
    "dynamodb:DescribeContinuousBackups",
    "dynamodb:DescribeContributorInsights",
    "dynamodb:DescribeImport",
    "dynamodb:DescribeKinesisStreamingDestination",
    "dynamodb:DescribeTable",
    "dynamodb:DescribeTimeToLive",
    "dynamodb:DisableKinesisStreamingDestination",
    "dynamodb:EnableKinesisStreamingDestination",
    "dynamodb:GetItem",
    "dynamodb:GetResourcePolicy",
    "dynamodb:ImportTable",
    "dynamodb:ListTagsOfResource",
    "dynamodb:PutItem",
    "dynamodb:PutResourcePolicy",
    "dynamodb:Query",
    "dynamodb:Scan",
    "dynamodb:TagResource",
    "dynamodb:UntagResource",
    "dynamodb:UpdateContinuousBackups",
    "dynamodb:UpdateContributorInsights",
    "dynamodb:UpdateItem",
    "dynamodb:UpdateKinesisStreamingDestination",
    "dynamodb:UpdateTable",
    "dynamodb:UpdateTimeToLive",
    "iam:CreateServiceLinkedRole",
    "kinesis:DescribeStream",
    "kinesis:PutRecords",
    "kms:CreateGrant",
    "kms:Decrypt",
    "kms:DescribeKey",
    "kms:Encrypt",
    "kms:ListAliases",
    "kms:RevokeGrant",
    "logs:CreateLogGroup",
    "logs:CreateLogStream",
    "logs:DescribeLogGroups",
    "logs:DescribeLogStreams",
    "logs:PutLogEvents",
    "logs:PutRetentionPolicy",
    "s3:GetObject",
    "s3:GetObjectMetadata",
    "s3:ListBucket",
}
# The handler actions the execution policy does not allow on the tables, each for a setting the
# tables do not use. A table that starts to use one MUST first widen the policy and the boundary.
TABLE_ACTIONS_NOT_USED = {
    "dynamodb:BatchWriteItem": "Item writes: CloudFormation writes no item to a plain table",
    "dynamodb:DeleteItem": "Item writes: the same",
    "dynamodb:GetItem": "Item reads: the same",
    "dynamodb:PutItem": "Item writes: the same",
    "dynamodb:Query": "Item reads: the same",
    "dynamodb:Scan": "Item reads: the same",
    "dynamodb:UpdateItem": "Item writes: the same",
    "dynamodb:DisableKinesisStreamingDestination": "A Kinesis stream: none is set",
    "dynamodb:EnableKinesisStreamingDestination": "A Kinesis stream: none is set",
    "dynamodb:UpdateKinesisStreamingDestination": "A Kinesis stream: none is set",
    "kinesis:DescribeStream": "A Kinesis stream: none is set",
    "kinesis:PutRecords": "A Kinesis stream: none is set",
    "iam:CreateServiceLinkedRole": "Replicas and auto scaling: neither is used",
    "kms:CreateGrant": "A customer-managed key: the tables use DynamoDB's own key",
    "kms:Decrypt": "A customer-managed key: the same",
    "kms:DescribeKey": "A customer-managed key: the same",
    "kms:Encrypt": "A customer-managed key: the same",
    "kms:ListAliases": "A customer-managed key: the same",
    "kms:RevokeGrant": "A customer-managed key: the same",
    "logs:CreateLogGroup": "An import from S3, which logs its errors: none is made",
    "logs:CreateLogStream": "An import from S3: the same",
    "logs:DescribeLogGroups": "An import from S3: the same",
    "logs:DescribeLogStreams": "An import from S3: the same",
    "logs:PutLogEvents": "An import from S3: the same",
    "logs:PutRetentionPolicy": "An import from S3: the same",
    "s3:GetObject": "An import from S3: the same",
    "s3:GetObjectMetadata": "An import from S3: the same",
    "s3:ListBucket": "An import from S3: the same",
}


def test_the_table_handler_actions_are_each_allowed_or_not_used() -> None:
    """Each handler action is in exactly one of the two sets the tests below check."""
    assert set(TABLE_ACTIONS_NOT_USED) <= TABLE_HANDLER_ACTIONS
    assert all(reason[0].isupper() for reason in TABLE_ACTIONS_NOT_USED.values())


@pytest.mark.parametrize("table", [DATA_TABLE, REHEARSAL_TABLE])
@pytest.mark.parametrize(
    "action",
    sorted(TABLE_HANDLER_ACTIONS - set(TABLE_ACTIONS_NOT_USED)),
)
def test_the_execution_policy_allows_the_tables_deploy(action: str, table: str) -> None:
    """Each call CloudFormation makes to create, tag, read, update and delete a table is allowed.

    That covers deletion protection (`UpdateTable`) and point-in-time recovery
    (`UpdateContinuousBackups`, `DescribeContinuousBackups`), with no widening (E0.4-T01-S03).
    """
    assert _allows(EXECUTION, action, table)


@pytest.mark.parametrize("table", [DATA_TABLE, REHEARSAL_TABLE])
@pytest.mark.parametrize(
    "action",
    sorted(action for action in TABLE_ACTIONS_NOT_USED if action.startswith("dynamodb:")),
)
def test_the_execution_policy_allows_no_unused_table_action(action: str, table: str) -> None:
    """The DynamoDB actions the tables do not use are not allowed on them, so the list is exact."""
    assert not _allows(EXECUTION, action, table)


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("dynamodb:DeleteTable", f"arn:aws:dynamodb:us-east-2:{ACCOUNT}:table/agentspace-table"),
        ("dynamodb:UpdateTable", f"arn:aws:dynamodb:us-west-2:{ACCOUNT}:table/itinerarywatch-data"),
        ("dynamodb:CreateTable", f"arn:aws:dynamodb:us-east-1:{ACCOUNT}:table/itinerarywatch-data"),
    ],
)
def test_the_execution_policy_reaches_no_other_table(action: str, resource: str) -> None:
    """Another project's table, or one in another region, is out of reach (D39, D46)."""
    assert not _allows(EXECUTION, action, resource)


@pytest.mark.parametrize("table", [DATA_TABLE, REHEARSAL_TABLE])
@pytest.mark.parametrize(
    "action",
    [
        # What CDK's `grant_read_write_data` gives a later story's function (E0.4-T03-S01, S02).
        "dynamodb:BatchGetItem",
        "dynamodb:BatchWriteItem",
        "dynamodb:ConditionCheckItem",
        "dynamodb:DeleteItem",
        "dynamodb:DescribeTable",
        "dynamodb:GetItem",
        "dynamodb:GetRecords",
        "dynamodb:GetShardIterator",
        "dynamodb:PutItem",
        "dynamodb:Query",
        "dynamodb:Scan",
        "dynamodb:UpdateItem",
    ],
)
def test_the_boundary_allows_what_the_tables_users_need(action: str, table: str) -> None:
    """A role under the boundary MAY read and write both tables' items, so no widening is needed."""
    assert _allows(PERMISSIONS_BOUNDARY_NAME, action, table)


CHECKER_FUNCTION = f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-checker"
CHECKER_LOG_GROUP = f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-checker"
CHECKER_EXECUTION_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-checker-execution"
CHECKER_SCHEDULE_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-checker-schedule"
# A schedule with no group named is in the `default` group, and its ARN names the group. Each
# search had its own schedule (E0.5-T03-S01), named with its index; the first is checked here.
# E0.7-T04-S01's deploy deletes them and their role, so their delete handlers MUST still be
# allowed; the dispatcher's schedule and role are of the same types.
CHECKER_SCHEDULE = (
    f"arn:aws:scheduler:us-east-2:{ACCOUNT}:schedule/default/itinerarywatch-checker-daily-0"
)


# What CloudFormation calls for the checker's function, log group, roles and schedule.
CHECKER_DEPLOY = [
    # AWS::Lambda::Function, with reserved concurrency and environment
    # variables, which Lambda encrypts with its own key, so that no KMS permission is needed.
    ("lambda:CreateFunction", CHECKER_FUNCTION),
    ("lambda:GetFunction", CHECKER_FUNCTION),
    ("lambda:GetFunctionCodeSigningConfig", CHECKER_FUNCTION),
    ("lambda:GetFunctionRecursionConfig", CHECKER_FUNCTION),
    ("lambda:GetRuntimeManagementConfig", CHECKER_FUNCTION),
    ("lambda:GetFunctionScalingConfig", CHECKER_FUNCTION),
    ("lambda:PutFunctionRecursionConfig", CHECKER_FUNCTION),
    ("lambda:PutRuntimeManagementConfig", CHECKER_FUNCTION),
    ("lambda:PutFunctionConcurrency", CHECKER_FUNCTION),
    ("lambda:GetFunctionConcurrency", CHECKER_FUNCTION),
    ("lambda:DeleteFunctionConcurrency", CHECKER_FUNCTION),
    ("lambda:TagResource", CHECKER_FUNCTION),
    ("lambda:UntagResource", CHECKER_FUNCTION),
    ("lambda:ListTags", CHECKER_FUNCTION),
    ("lambda:UpdateFunctionCode", CHECKER_FUNCTION),
    ("lambda:UpdateFunctionConfiguration", CHECKER_FUNCTION),
    ("lambda:DeleteFunction", CHECKER_FUNCTION),
    ("iam:PassRole", CHECKER_EXECUTION_ROLE),
    # AWS::Lambda::EventInvokeConfig, which turns off the retries of an asynchronous invoke,
    # on the function's `$LATEST`.
    ("lambda:PutFunctionEventInvokeConfig", f"{CHECKER_FUNCTION}:$LATEST"),
    ("lambda:GetFunctionEventInvokeConfig", f"{CHECKER_FUNCTION}:$LATEST"),
    ("lambda:UpdateFunctionEventInvokeConfig", f"{CHECKER_FUNCTION}:$LATEST"),
    ("lambda:DeleteFunctionEventInvokeConfig", f"{CHECKER_FUNCTION}:$LATEST"),
    ("lambda:PutFunctionEventInvokeConfig", CHECKER_FUNCTION),
    ("lambda:DeleteFunctionEventInvokeConfig", CHECKER_FUNCTION),
    # AWS::Logs::LogGroup.
    ("logs:CreateLogGroup", CHECKER_LOG_GROUP),
    ("logs:PutRetentionPolicy", CHECKER_LOG_GROUP),
    ("logs:DeleteRetentionPolicy", CHECKER_LOG_GROUP),
    ("logs:TagResource", f"{CHECKER_LOG_GROUP}:*"),
    ("logs:UntagResource", f"{CHECKER_LOG_GROUP}:*"),
    ("logs:ListTagsForResource", f"{CHECKER_LOG_GROUP}:*"),
    ("logs:GetDataProtectionPolicy", CHECKER_LOG_GROUP),
    ("logs:DeleteLogGroup", CHECKER_LOG_GROUP),
    # AWS::IAM::Role, for both of the checker's roles, with inline policies and tags.
    ("iam:CreateRole", CHECKER_EXECUTION_ROLE),
    ("iam:CreateRole", CHECKER_SCHEDULE_ROLE),
    ("iam:PutRolePolicy", CHECKER_EXECUTION_ROLE),
    ("iam:PutRolePolicy", CHECKER_SCHEDULE_ROLE),
    ("iam:DeleteRolePolicy", CHECKER_SCHEDULE_ROLE),
    ("iam:GetRole", CHECKER_SCHEDULE_ROLE),
    ("iam:GetRolePolicy", CHECKER_SCHEDULE_ROLE),
    ("iam:ListRolePolicies", CHECKER_SCHEDULE_ROLE),
    ("iam:ListAttachedRolePolicies", CHECKER_SCHEDULE_ROLE),
    ("iam:TagRole", CHECKER_SCHEDULE_ROLE),
    ("iam:UntagRole", CHECKER_SCHEDULE_ROLE),
    ("iam:UpdateRole", CHECKER_SCHEDULE_ROLE),
    ("iam:UpdateRoleDescription", CHECKER_SCHEDULE_ROLE),
    ("iam:UpdateAssumeRolePolicy", CHECKER_SCHEDULE_ROLE),
    ("iam:DeleteRole", CHECKER_SCHEDULE_ROLE),
    # AWS::Scheduler::Schedule: its create, read, update and delete handlers, and the role
    # passed to it. Its list handler's `scheduler:ListSchedules` is left out, as the tables'
    # `ListTables` is: a deploy never calls it.
    ("scheduler:CreateSchedule", CHECKER_SCHEDULE),
    ("scheduler:GetSchedule", CHECKER_SCHEDULE),
    ("scheduler:UpdateSchedule", CHECKER_SCHEDULE),
    ("scheduler:DeleteSchedule", CHECKER_SCHEDULE),
    ("iam:PassRole", CHECKER_SCHEDULE_ROLE),
]


@pytest.mark.parametrize(("action", "resource"), CHECKER_DEPLOY)
def test_the_execution_policy_allows_the_checkers_deploy(action: str, resource: str) -> None:
    """Each call CloudFormation makes for the checker's seven resources is allowed (E0.4-T03-S01).

    The actions are those the CloudFormation registry schemas of the five resource types list for
    their handlers, less those for settings the checker does not use: so no widening is needed.
    """
    assert _allows(EXECUTION, action, resource)


@pytest.mark.parametrize("role", [CHECKER_EXECUTION_ROLE, CHECKER_SCHEDULE_ROLE])
def test_the_checkers_roles_are_created_only_with_the_boundary(role: str) -> None:
    """Creating either checker role, or putting its policy, needs the boundary condition (D47)."""
    for action in ("iam:CreateRole", "iam:PutRolePolicy"):
        assert _conditions(EXECUTION, action, role) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]


@pytest.mark.parametrize(
    ("role", "service"),
    [
        (CHECKER_EXECUTION_ROLE, "lambda.amazonaws.com"),
        (CHECKER_SCHEDULE_ROLE, "scheduler.amazonaws.com"),
    ],
)
def test_the_checkers_roles_are_passed_only_to_named_services(role: str, service: str) -> None:
    """Each checker role MAY be passed to its service, which the condition names."""
    passing = _allows(EXECUTION, "iam:PassRole", role)
    assert len(passing) == 1
    assert service in passing[0]["Condition"]["StringEquals"]["iam:PassedToService"]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        # The schedule role's one permission.
        ("lambda:InvokeFunction", CHECKER_FUNCTION),
        # The function's own role: the store's four calls on the data table, and its logs.
        ("dynamodb:GetItem", DATA_TABLE),
        ("dynamodb:Query", DATA_TABLE),
        ("dynamodb:PutItem", DATA_TABLE),
        ("dynamodb:DeleteItem", DATA_TABLE),
        ("logs:CreateLogStream", f"{CHECKER_LOG_GROUP}:log-stream:2026/12/01/[$LATEST]abc"),
        ("logs:PutLogEvents", f"{CHECKER_LOG_GROUP}:log-stream:2026/12/01/[$LATEST]abc"),
    ],
)
def test_the_boundary_allows_what_the_checkers_roles_use(action: str, resource: str) -> None:
    """The boundary does not cut down either checker role's permissions (D47)."""
    assert _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


def test_the_execution_policy_still_cannot_invoke_the_checker() -> None:
    """CloudFormation creates and changes the checker, and never invokes it."""
    assert not _allows(EXECUTION, "lambda:InvokeFunction", CHECKER_FUNCTION)


# The notifier and SES's identity (E0.6-T03-S01): no widening.

NOTIFIER_FUNCTION = f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-notifier"
NOTIFIER_EXECUTION_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-notifier-execution"
NOTIFIER_SCHEDULE_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-notifier-schedule"
NOTIFIER_LOG_GROUP = (
    f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-notifier"
)
NOTIFIER_SCHEDULE = (
    f"arn:aws:scheduler:us-east-2:{ACCOUNT}:schedule/default/itinerarywatch-notifier-daily"
)
# A recipient's address identity, verified by hand in SES's console while SES is in its sandbox.
ADDRESS_IDENTITY = f"arn:aws:ses:us-east-2:{ACCOUNT}:identity/someone@example.com"
# What CloudFormation calls for the checker's function, log group, roles and schedule, each made
# the notifier's: the notifier's resources are of the same five types, with the same settings.
NOTIFIER_DEPLOY = [
    (
        action,
        re.sub(
            r"itinerarywatch-checker(-daily-0)?",
            lambda found: "itinerarywatch-notifier" + ("-daily" if found.group(1) else ""),
            resource,
        ),
    )
    for action, resource in CHECKER_DEPLOY
]


def test_the_notifiers_deploy_is_the_checkers_made_the_notifiers() -> None:
    """The list the next test checks names the notifier's resources, and no checker's."""
    assert len(NOTIFIER_DEPLOY) == len(CHECKER_DEPLOY) > 40  # noqa: PLR2004 - Not empty.
    resources = {resource for _, resource in NOTIFIER_DEPLOY}
    assert {
        NOTIFIER_FUNCTION,
        NOTIFIER_EXECUTION_ROLE,
        NOTIFIER_SCHEDULE_ROLE,
        NOTIFIER_LOG_GROUP,
        NOTIFIER_SCHEDULE,
    } <= resources
    assert not any("checker" in resource for resource in resources)


@pytest.mark.parametrize(("action", "resource"), NOTIFIER_DEPLOY)
def test_the_execution_policy_allows_the_notifiers_deploy(action: str, resource: str) -> None:
    """Each call CloudFormation makes for the notifier's six resources is allowed (E0.6-T03-S01).

    They are the checker's resource types with the checker's settings: the function with reserved
    concurrency and its asynchronous invocation's settings, its log group, its two roles and its
    schedule, so the same handler actions cover them.
    """
    assert _allows(EXECUTION, action, resource)


# AWS::SES::EmailIdentity's handlers, from CloudFormation's registry schema for us-east-2
# (https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip,
# `aws-ses-emailidentity.json`, read 2026-12-01), each with the condition the execution policy
# puts on it. The list handler's `ses:ListEmailIdentities` is left out, as the tables' `ListTables`
# and the schedules' `ListSchedules` are: a deploy never calls it. Create passes the tags in its
# request (`tagOnCreate`), so every later call of the create finds the identity tagged, and its
# `ses:TagResource`, for tags the create's request did not carry, is allowed by the identity's tag.
EMAIL_IDENTITY_HANDLERS = {
    "create": [
        "ses:CreateEmailIdentity",
        "ses:PutEmailIdentityMailFromAttributes",
        "ses:PutEmailIdentityFeedbackAttributes",
        "ses:PutEmailIdentityDkimAttributes",
        "ses:GetEmailIdentity",
        "ses:ListTagsForResource",
        "ses:TagResource",
        "ses:UntagResource",
    ],
    "read": ["ses:GetEmailIdentity", "ses:ListTagsForResource"],
    "update": [
        "ses:PutEmailIdentityMailFromAttributes",
        "ses:PutEmailIdentityFeedbackAttributes",
        "ses:PutEmailIdentityConfigurationSetAttributes",
        "ses:PutEmailIdentityDkimSigningAttributes",
        "ses:PutEmailIdentityDkimAttributes",
        "ses:GetEmailIdentity",
        "ses:ListTagsForResource",
        "ses:TagResource",
        "ses:UntagResource",
    ],
    "delete": ["ses:DeleteEmailIdentity"],
}
EMAIL_IDENTITY_CONDITIONS = {
    "ses:CreateEmailIdentity": REQUEST_TAG,
    "ses:GetEmailIdentity": None,
    "ses:ListTagsForResource": None,
}


@pytest.mark.parametrize(
    ("handler", "action"),
    [
        (handler, action)
        for handler, actions in EMAIL_IDENTITY_HANDLERS.items()
        for action in actions
    ],
)
def test_the_execution_policy_allows_the_identitys_handlers(handler: str, action: str) -> None:
    """Each action of each handler is allowed once, on the tag condition it MUST meet (D47).

    A create's request carries the project tag; every other change needs the identity's own tag,
    which the create put on it; a read needs none. `ses:TagResource` alone is allowed twice: with
    the project tag in its request, or on an identity that carries it.
    """
    assert handler in {"create", "read", "update", "delete"}
    if action == "ses:TagResource":
        assert _conditions(EXECUTION, action, IDENTITY) == [REQUEST_TAG, RESOURCE_TAG]
        return
    expected = EMAIL_IDENTITY_CONDITIONS.get(action, RESOURCE_TAG)
    assert _conditions(EXECUTION, action, IDENTITY) == [expected]


@pytest.mark.parametrize("resource", [IDENTITY, ADDRESS_IDENTITY])
def test_the_boundary_lets_the_notifier_send_through_any_identity(resource: str) -> None:
    """`ses:SendEmail` through the domain's identity or an address identity needs no tag (D102)."""
    assert _conditions(PERMISSIONS_BOUNDARY_NAME, "ses:SendEmail", resource) == [None]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("lambda:InvokeFunction", NOTIFIER_FUNCTION),
        ("dynamodb:GetItem", DATA_TABLE),
        ("dynamodb:Query", DATA_TABLE),
        ("dynamodb:PutItem", DATA_TABLE),
        ("dynamodb:GetItem", REHEARSAL_TABLE),
        ("dynamodb:Query", REHEARSAL_TABLE),
        ("dynamodb:PutItem", REHEARSAL_TABLE),
        ("logs:CreateLogStream", f"{NOTIFIER_LOG_GROUP}:log-stream:2026/12/01/[$LATEST]abc"),
        ("logs:PutLogEvents", f"{NOTIFIER_LOG_GROUP}:log-stream:2026/12/01/[$LATEST]abc"),
        ("ses:SendEmail", IDENTITY),
        ("ses:SendEmail", ADDRESS_IDENTITY),
    ],
)
def test_the_boundary_allows_what_the_notifiers_roles_use(action: str, resource: str) -> None:
    """The boundary does not cut down the notifier's roles, nor the history role's new invoke."""
    assert _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


@pytest.mark.parametrize("role", [NOTIFIER_EXECUTION_ROLE, NOTIFIER_SCHEDULE_ROLE])
def test_the_notifiers_roles_are_created_only_with_the_boundary(role: str) -> None:
    """Creating either notifier role, or putting its policy, needs the boundary condition (D47)."""
    for action in ("iam:CreateRole", "iam:PutRolePolicy"):
        assert _conditions(EXECUTION, action, role) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]


def test_the_execution_policy_cannot_send_email_or_invoke_the_notifier() -> None:
    """CloudFormation creates the identity and the notifier, and never sends or invokes."""
    assert not _allows(EXECUTION, "lambda:InvokeFunction", NOTIFIER_FUNCTION)
    assert not _allows(EXECUTION, "ses:SendEmail", IDENTITY)


# The day's checks on AWS (E0.7-T04-S01): the checks queue, its dead-letter queue, the trigger
# from the queue to the checker, and the dispatcher.

CHECKS_QUEUE = f"arn:aws:sqs:us-east-2:{ACCOUNT}:itinerarywatch-checks.fifo"
CHECKS_DEAD_LETTER_QUEUE = f"arn:aws:sqs:us-east-2:{ACCOUNT}:itinerarywatch-checks-dlq.fifo"
EVENT_SOURCE_MAPPING = (
    f"arn:aws:lambda:us-east-2:{ACCOUNT}:event-source-mapping:a1b2c3d4-5678-4e90-8abc-def012345678"
)
DISPATCHER_FUNCTION = f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-dispatcher"
DISPATCHER_LOG_GROUP = (
    f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-dispatcher"
)
DISPATCHER_EXECUTION_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-dispatcher-execution"
DISPATCHER_SCHEDULE_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-dispatcher-schedule"
DISPATCHER_SCHEDULE = (
    f"arn:aws:scheduler:us-east-2:{ACCOUNT}:schedule/default/itinerarywatch-dispatcher-daily"
)

# AWS::SQS::Queue's handlers, from CloudFormation's registry schema for us-east-2
# (https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip,
# `aws-sqs-queue.json`, read 2026-12-04). The list handler's `sqs:ListQueues` is left out, as the
# tables' `ListTables` is: a deploy never calls it. Create passes the tags in its request
# (`tagOnCreate`), so no tag condition is put on the queues: SQS's `CreateQueue` reads none, and
# the queues' names, which the prefix holds, are the scope.
QUEUE_HANDLERS = {
    "create": [
        "sqs:CreateQueue",
        "sqs:GetQueueUrl",
        "sqs:GetQueueAttributes",
        "sqs:ListQueueTags",
        "sqs:TagQueue",
    ],
    "read": ["sqs:GetQueueAttributes", "sqs:ListQueueTags"],
    "update": [
        "sqs:SetQueueAttributes",
        "sqs:GetQueueAttributes",
        "sqs:ListQueueTags",
        "sqs:TagQueue",
        "sqs:UntagQueue",
    ],
    "delete": ["sqs:DeleteQueue", "sqs:GetQueueAttributes"],
}

# AWS::Lambda::EventSourceMapping's handlers, from the same schema (`aws-lambda-eventsourcemapping
# .json`, read 2026-12-04). The list handler's `lambda:ListEventSourceMappings` is left out: a
# deploy never calls it. Each handler's `kms:` actions are for a filter criteria's KMS key, which
# the mapping does not use, and are not allowed.
EVENT_SOURCE_MAPPING_HANDLERS = {
    "create": [
        "lambda:CreateEventSourceMapping",
        "lambda:GetEventSourceMapping",
        "lambda:TagResource",
    ],
    "read": ["lambda:GetEventSourceMapping", "lambda:ListTags"],
    "update": [
        "lambda:UpdateEventSourceMapping",
        "lambda:GetEventSourceMapping",
        "lambda:TagResource",
        "lambda:UntagResource",
    ],
    "delete": ["lambda:DeleteEventSourceMapping", "lambda:GetEventSourceMapping"],
}
# The condition each mapping action is allowed on. Create takes no resource ARN, so it is held to
# the region and to the project's functions; update and delete are held to the project's
# functions. The read and the tagging calls are unconditioned on any mapping in the region: IAM
# documents `lambda:FunctionArn` for them less clearly, and a refused read would fail every deploy
# (a gap, recorded in infra/README.md: they change or show no function, and grant no invoke).
OWN_FUNCTIONS = {"ArnLike": {"lambda:FunctionArn": PROJECT_FUNCTIONS}}
# The one read allowed on resource `*` (D162, card #101): CloudFormation's wait for a mapping's
# delete asks for the mapping after it is gone, and Lambda then checks the call against `*`. It
# is held to the region, as the create is. `EventSourceMappingRead` is its statement.
READ_ON_ANY_RESOURCE = {"StringEquals": {"aws:RequestedRegion": REGION}}
EVENT_SOURCE_MAPPING_CONDITIONS: dict[str, object] = {
    "lambda:CreateEventSourceMapping": {
        "StringEquals": {"aws:RequestedRegion": REGION},
        **OWN_FUNCTIONS,
    },
    "lambda:UpdateEventSourceMapping": OWN_FUNCTIONS,
    "lambda:DeleteEventSourceMapping": OWN_FUNCTIONS,
    "lambda:GetEventSourceMapping": None,
    "lambda:ListTags": None,
    "lambda:TagResource": None,
    "lambda:UntagResource": None,
}


@pytest.mark.parametrize(
    ("action", "queue"),
    [
        (action, queue)
        for actions in QUEUE_HANDLERS.values()
        for action in actions
        for queue in (CHECKS_QUEUE, CHECKS_DEAD_LETTER_QUEUE)
    ],
)
def test_the_execution_policy_allows_the_queues_handlers(action: str, queue: str) -> None:
    """Each action of each queue handler is allowed on both queues, unconditioned, once."""
    assert _conditions(EXECUTION, action, queue) == [None]


@pytest.mark.parametrize(
    ("action", "queue"),
    [
        ("sqs:CreateQueue", f"arn:aws:sqs:us-east-2:{ACCOUNT}:agentspace-queue"),
        ("sqs:DeleteQueue", f"arn:aws:sqs:us-west-2:{ACCOUNT}:itinerarywatch-checks.fifo"),
        ("sqs:SendMessage", CHECKS_QUEUE),
        ("sqs:ReceiveMessage", CHECKS_QUEUE),
        ("sqs:PurgeQueue", CHECKS_QUEUE),
        ("sqs:SetQueueAttributes", f"arn:aws:sqs:us-east-2:{ACCOUNT}:other-itinerarywatch-x"),
        ("sqs:AddPermission", CHECKS_QUEUE),
        ("sqs:ListQueues", "*"),
    ],
)
def test_the_execution_policy_reaches_no_other_queue_and_no_message(
    action: str, queue: str
) -> None:
    """CloudFormation manages the project's queues in us-east-2, and never reads or sends."""
    assert not _allows(EXECUTION, action, queue)


@pytest.mark.parametrize(
    "action",
    sorted({action for actions in EVENT_SOURCE_MAPPING_HANDLERS.values() for action in actions}),
)
def test_the_execution_policy_allows_the_mappings_handlers(action: str) -> None:
    """Each mapping handler's action is allowed on the condition the test names, and only so.

    The read is also allowed by `EventSourceMappingRead` on `*` (D162), which covers a mapping's
    ARN too.
    """
    resource = "*" if action == "lambda:CreateEventSourceMapping" else EVENT_SOURCE_MAPPING
    expected = [EVENT_SOURCE_MAPPING_CONDITIONS[action]]
    if action == "lambda:GetEventSourceMapping":
        # A mapping's ARN is also covered by the read on `*`, which `_allows` matches by pattern.
        expected.append(READ_ON_ANY_RESOURCE)
    found = _conditions(EXECUTION, action, resource)
    assert len(found) == len(expected)
    assert all(condition in found for condition in expected)


def test_the_mapping_conditions_cover_exactly_the_handlers_actions() -> None:
    """No condition is left for an action no handler calls, and none is missing."""
    handlers = {action for actions in EVENT_SOURCE_MAPPING_HANDLERS.values() for action in actions}
    assert set(EVENT_SOURCE_MAPPING_CONDITIONS) == handlers


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("lambda:ListEventSourceMappings", "*"),
        ("kms:Decrypt", "*"),
        ("kms:GenerateDataKey", "*"),
    ],
)
def test_the_execution_policy_allows_no_other_mapping_action(action: str, resource: str) -> None:
    """No listing and no KMS: the mapping uses no filter criteria's key.

    A create or a read in another region is refused by its region condition, which
    `test_the_execution_policy_allows_the_mappings_handlers` and
    `test_the_mapping_read_is_refused_in_no_other_region` pin.
    """
    assert not _allows(EXECUTION, action, resource)


def test_the_mapping_read_on_any_resource_is_one_action_held_to_the_region() -> None:
    """`EventSourceMappingRead` allows `lambda:GetEventSourceMapping` on `*` in us-east-2 (D162)."""
    statements = [
        s for s in _statements(EXECUTION, "Allow") if s["Sid"] == "EventSourceMappingRead"
    ]
    assert len(statements) == 1
    assert statements[0]["Action"] == "lambda:GetEventSourceMapping"
    assert statements[0]["Resource"] == "*"
    assert statements[0]["Condition"] == READ_ON_ANY_RESOURCE


def test_no_other_statement_allows_a_mapping_action_on_any_resource() -> None:
    """The create is the only other mapping action on `*`, and it keeps its function condition."""
    # Matched by pattern, so that a `lambda:*` or `lambda:Get*` on `*` would be found too.
    actions = [*sorted(EVENT_SOURCE_MAPPING_CONDITIONS), "lambda:ListEventSourceMappings"]
    on_any_resource = {
        (statement["Sid"], action)
        for action in actions
        for statement in _allows(EXECUTION, action, "*")
    }
    assert on_any_resource == {
        ("EventSourceMappingCreate", "lambda:CreateEventSourceMapping"),
        ("EventSourceMappingRead", "lambda:GetEventSourceMapping"),
    }


def test_the_mapping_read_is_refused_in_no_other_region() -> None:
    """A mapping in another region is covered only by the statement that holds the region."""
    resource = f"arn:aws:lambda:us-west-2:{ACCOUNT}:event-source-mapping:a1b2"
    statements = _allows(EXECUTION, "lambda:GetEventSourceMapping", resource)
    assert [(s["Sid"], s.get("Condition")) for s in statements] == [
        ("EventSourceMappingRead", READ_ON_ANY_RESOURCE),
    ]


# What CloudFormation calls for the dispatcher's function, log group, roles and schedule: the
# checker's own resource types and settings, made the dispatcher's.
DISPATCHER_DEPLOY = [
    (
        action,
        re.sub(
            r"itinerarywatch-checker(-daily-0)?",
            lambda found: "itinerarywatch-dispatcher" + ("-daily" if found.group(1) else ""),
            resource,
        ),
    )
    for action, resource in CHECKER_DEPLOY
]


def test_the_dispatchers_deploy_is_the_checkers_made_the_dispatchers() -> None:
    """The list the next test checks names the dispatcher's resources, and no checker's."""
    resources = {resource for _, resource in DISPATCHER_DEPLOY}
    assert {
        DISPATCHER_FUNCTION,
        DISPATCHER_EXECUTION_ROLE,
        DISPATCHER_SCHEDULE_ROLE,
        DISPATCHER_LOG_GROUP,
        DISPATCHER_SCHEDULE,
    } <= resources
    assert not any("checker" in resource for resource in resources)


@pytest.mark.parametrize(("action", "resource"), DISPATCHER_DEPLOY)
def test_the_execution_policy_allows_the_dispatchers_deploy(action: str, resource: str) -> None:
    """Each call CloudFormation makes for the dispatcher's resources is allowed: no widening."""
    assert _allows(EXECUTION, action, resource)


@pytest.mark.parametrize("role", [DISPATCHER_EXECUTION_ROLE, DISPATCHER_SCHEDULE_ROLE])
def test_the_dispatchers_roles_are_created_only_with_the_boundary(role: str) -> None:
    """Creating either dispatcher role, or putting its policy, needs the boundary (D47)."""
    for action in ("iam:CreateRole", "iam:PutRolePolicy"):
        assert _conditions(EXECUTION, action, role) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        # The checker's role: the queue's four calls Lambda's trigger makes, and the notifier.
        ("sqs:ReceiveMessage", CHECKS_QUEUE),
        ("sqs:DeleteMessage", CHECKS_QUEUE),
        ("sqs:ChangeMessageVisibility", CHECKS_QUEUE),
        ("sqs:GetQueueAttributes", CHECKS_QUEUE),
        ("lambda:InvokeFunction", NOTIFIER_FUNCTION),
        # The dispatcher's role: the watches' Query, the send, and its logs.
        ("dynamodb:Query", DATA_TABLE),
        ("sqs:SendMessage", CHECKS_QUEUE),
        ("logs:CreateLogStream", f"{DISPATCHER_LOG_GROUP}:log-stream:2026/12/04/[$LATEST]abc"),
        ("logs:PutLogEvents", f"{DISPATCHER_LOG_GROUP}:log-stream:2026/12/04/[$LATEST]abc"),
        # The dispatcher's schedule's role.
        ("lambda:InvokeFunction", DISPATCHER_FUNCTION),
    ],
)
def test_the_boundary_allows_what_the_days_checks_use(action: str, resource: str) -> None:
    """The boundary does not cut down the checker's, the dispatcher's or its schedule's roles."""
    assert _conditions(PERMISSIONS_BOUNDARY_NAME, action, resource) == [None]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("sqs:SendMessage", f"arn:aws:sqs:us-east-2:{ACCOUNT}:agentspace-queue"),
        ("sqs:ReceiveMessage", f"arn:aws:sqs:us-west-2:{ACCOUNT}:itinerarywatch-checks.fifo"),
        ("sqs:PurgeQueue", CHECKS_QUEUE),
        ("sqs:DeleteQueue", CHECKS_QUEUE),
        ("sqs:SetQueueAttributes", CHECKS_QUEUE),
        ("sqs:CreateQueue", CHECKS_QUEUE),
        ("sqs:AddPermission", CHECKS_QUEUE),
        ("lambda:CreateEventSourceMapping", "*"),
    ],
)
def test_the_boundary_allows_no_other_queue_and_no_queue_change(action: str, resource: str) -> None:
    """A role under the boundary sends and receives on the project's queues, and changes none."""
    assert not _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


@pytest.mark.parametrize("name", NAMES)
def test_every_queue_statement_names_the_projects_queues(name: str) -> None:
    """Every statement that allows an `sqs:` action names `itinerarywatch-*` queues in us-east-2."""
    found = 0
    for statement in _statements(name, "Allow"):
        actions = _listed(statement["Action"])
        if any(action.startswith("sqs:") for action in actions):
            found += 1
            assert all(action.startswith("sqs:") for action in actions), statement["Sid"]
            assert _listed(statement["Resource"]) == [
                f"arn:aws:sqs:us-east-2:*:{NAME_PREFIX}-*",
            ]
    assert found == (0 if name == CFN_EXEC_POLICY_NAME else 1)


# The API (E0.7-T04-S02): two statements more, `DomainCertificatesAdd` and
# `DomainCertificatesRemove`.

API_FUNCTION = f"arn:aws:lambda:us-east-2:{ACCOUNT}:function:itinerarywatch-api"
API_EXECUTION_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-api-execution"
API_LOG_GROUP = f"arn:aws:logs:us-east-2:{ACCOUNT}:log-group:/aws/lambda/itinerarywatch-api"
HTTP_API = f"{API}/apis/a1b2c3d4e5"
API_DOMAIN = f"{API}/domainnames/api.example.com"
# The handlers' permissions in CloudFormation's registry schemas for `us-east-2`
# (`aws-apigatewayv2-*.json` and `aws-lambda-permission.json` in
# https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip, 2026-12-04), each
# with the resource it is called on, or the reason it is never called for the API.
API_HANDLERS: dict[str, dict[str, str | None]] = {
    "AWS::ApiGatewayV2::Api": {
        # POST /apis, then PUT of its tags and body; update PATCHes it.
        "apigateway:POST": f"{API}/apis",
        "apigateway:PUT": HTTP_API,
        "apigateway:PATCH": HTTP_API,
        "apigateway:GET": HTTP_API,
        "apigateway:DELETE": HTTP_API,
        # Only for a body imported from S3 (`BodyS3Location`), which the API has not.
        "s3:getObject": None,
    },
    "AWS::ApiGatewayV2::Stage": {
        "apigateway:POST": f"{HTTP_API}/stages",
        "apigateway:PATCH": f"{HTTP_API}/stages/$default",
        "apigateway:DELETE": f"{HTTP_API}/stages/$default",
        "apigateway:GET": f"{HTTP_API}/stages/$default",
        # IAM actions after all: #78's deploy was refused `apigateway:TagResource` on
        # `/apis/<id>/stages` while making the stage (`ApiTagActions`).
        "apigateway:TagResource": f"{HTTP_API}/stages",
        "apigateway:UntagResource": f"{HTTP_API}/stages/$default",
    },
    "AWS::ApiGatewayV2::Integration": {
        "apigateway:POST": f"{HTTP_API}/integrations",
        "apigateway:PATCH": f"{HTTP_API}/integrations/i1",
        "apigateway:PUT": f"{HTTP_API}/integrations/i1",
        "apigateway:GET": f"{HTTP_API}/integrations/i1",
        "apigateway:DELETE": f"{HTTP_API}/integrations/i1",
        # Only for an integration's credentials role; the API's has none, since a Lambda
        # permission lets API Gateway invoke the function.
        "iam:PassRole": None,
    },
    "AWS::ApiGatewayV2::Route": {
        "apigateway:POST": f"{HTTP_API}/routes",
        "apigateway:PATCH": f"{HTTP_API}/routes/r1",
        "apigateway:PUT": f"{HTTP_API}/routes/r1",
        "apigateway:GET": f"{HTTP_API}/routes/r1",
        "apigateway:DELETE": f"{HTTP_API}/routes/r1",
    },
    "AWS::ApiGatewayV2::DomainName": {
        "apigateway:POST": f"{API}/domainnames",
        "apigateway:GET": API_DOMAIN,
        "apigateway:PUT": API_DOMAIN,
        "apigateway:PATCH": API_DOMAIN,
        "apigateway:DELETE": API_DOMAIN,
        # Checked on the collection when the domain is made, and on the domain itself after.
        "apigateway:AddCertificateToDomain": f"{API}/domainnames",
        "apigateway:RemoveCertificateFromDomain": API_DOMAIN,
        # Only for a mutual TLS truststore in S3, which the domain has not.
        "s3:GetObject": None,
        "s3:GetObjectVersion": None,
    },
    "AWS::ApiGatewayV2::ApiMapping": {
        "apigateway:POST": f"{API_DOMAIN}/apimappings",
        "apigateway:PATCH": f"{API_DOMAIN}/apimappings/m1",
        "apigateway:PUT": f"{API_DOMAIN}/apimappings/m1",
        "apigateway:GET": f"{API_DOMAIN}/apimappings/m1",
        "apigateway:DELETE": f"{API_DOMAIN}/apimappings/m1",
    },
    "AWS::Lambda::Permission": {
        "lambda:AddPermission": API_FUNCTION,
        "lambda:GetPolicy": API_FUNCTION,
        "lambda:RemovePermission": API_FUNCTION,
    },
}
# The domain name's update and delete also call these on the domain itself.
API_DOMAIN_EXTRA = [("apigateway:AddCertificateToDomain", API_DOMAIN)]
# What CloudFormation calls for the function, its log group and its role: the checker's list made
# the API's, less the asynchronous invocation's settings and the reserved concurrency, which the
# API's function has not.
API_FUNCTION_DEPLOY = [
    (action, resource.replace("itinerarywatch-checker", "itinerarywatch-api"))
    for action, resource in CHECKER_DEPLOY
    if "checker-schedule" not in resource
    and "checker-daily" not in resource
    and "EventInvokeConfig" not in action
    and "Concurrency" not in action
]
API_DEPLOY = [
    *API_FUNCTION_DEPLOY,
    *(
        (action, resource)
        for handlers in API_HANDLERS.values()
        for action, resource in handlers.items()
        if resource is not None
    ),
    *API_DOMAIN_EXTRA,
]


def test_the_apis_deploy_names_the_apis_resources() -> None:
    """The list the next test checks names the API's function, log group and role only."""
    resources = {resource for _, resource in API_FUNCTION_DEPLOY}
    assert {API_FUNCTION, API_EXECUTION_ROLE, API_LOG_GROUP} <= resources
    assert not any("checker" in resource for resource in resources)
    assert len(API_DEPLOY) > 50  # noqa: PLR2004 - Not empty.


@pytest.mark.parametrize(("action", "resource"), API_DEPLOY)
def test_the_execution_policy_allows_the_apis_deploy(action: str, resource: str) -> None:
    """Each call CloudFormation makes for the API's resources is allowed (E0.7-T04-S02)."""
    assert _allows(EXECUTION, action, resource)


def test_every_api_handler_permission_is_allowed_or_never_called() -> None:
    """The handlers' permissions the API's deploy never calls are only these, for these reasons."""
    never = sorted(
        (kind, action)
        for kind, handlers in API_HANDLERS.items()
        for action, resource in handlers.items()
        if resource is None
    )
    assert never == [
        ("AWS::ApiGatewayV2::Api", "s3:getObject"),
        ("AWS::ApiGatewayV2::DomainName", "s3:GetObject"),
        ("AWS::ApiGatewayV2::DomainName", "s3:GetObjectVersion"),
        ("AWS::ApiGatewayV2::Integration", "iam:PassRole"),
    ]
    for _, action in never:
        if action.startswith("s3:"):
            assert not _allows(EXECUTION, action, f"arn:aws:s3:::some-truststore/{action}")


@pytest.mark.parametrize(
    ("action", "resource", "statement"),
    [
        # Made only with the tag in the request, and changed only with it on the resource.
        ("apigateway:POST", f"{API}/apis", "ApiCreate"),
        ("apigateway:POST", f"{API}/domainnames", "ApiCreate"),
        ("apigateway:PATCH", HTTP_API, "ApiOwned"),
        ("apigateway:PATCH", API_DOMAIN, "ApiOwned"),
        # A domain's API mapping inherits the domain's tags.
        ("apigateway:POST", f"{API_DOMAIN}/apimappings", "ApiOwned"),
        ("apigateway:DELETE", f"{API_DOMAIN}/apimappings/m1", "ApiOwned"),
        # An HTTP API's children are the known gap: `ApiOwned` covers them only if they inherit
        # the API's tag, and `HttpApiChildren` with no condition.
        ("apigateway:POST", f"{HTTP_API}/stages", "ApiOwned HttpApiChildren"),
        ("apigateway:POST", f"{HTTP_API}/integrations", "ApiOwned HttpApiChildren"),
        ("apigateway:POST", f"{HTTP_API}/routes", "ApiOwned HttpApiChildren"),
        # The certificate's additional authorization, on its own.
        ("apigateway:AddCertificateToDomain", f"{API}/domainnames", "DomainCertificatesAdd"),
        ("apigateway:AddCertificateToDomain", API_DOMAIN, "DomainCertificatesAdd"),
        ("apigateway:RemoveCertificateFromDomain", API_DOMAIN, "DomainCertificatesRemove"),
        # CORS (E0.8-T01-S01) is the API's own property: CloudFormation sets or changes it with
        # UpdateApi, the `PATCH` of the API above, and removes it with DeleteCorsConfiguration, a
        # DELETE of its `/cors` child. No new action, and no policy change.
        ("apigateway:DELETE", f"{HTTP_API}/cors", "ApiOwned HttpApiChildren"),
        # PR #84's `OPTIONS /{proxy+}` route is removed (D127): DeleteRoute, a DELETE of the route,
        # after its read, `ApiRead`'s GET. No new action, and no policy change.
        ("apigateway:DELETE", f"{HTTP_API}/routes/r1", "ApiOwned HttpApiChildren"),
    ],
)
def test_each_api_call_is_allowed_by_the_statement_meant(
    action: str, resource: str, statement: str
) -> None:
    """Each of the API's calls is allowed by exactly the statements the README names for it."""
    allowing = [allowing["Sid"] for allowing in _allows(EXECUTION, action, resource)]
    assert allowing == statement.split()


def test_the_preflight_routes_removal_is_allowed() -> None:
    """`itinerarywatch-cfn-exec-2` deletes PR #84's `OPTIONS /{proxy+}` route (D127).

    Its removal needs no policy change, which matters since the policy is at IAM's limit of five
    versions (D117): the route's delete handler, DeleteRoute, is a GET and a DELETE of
    `/apis/<id>/routes/<id>`. The DELETE is `HttpApiChildren`'s, under `/apis/*/*`; the GET is
    `ApiRead`'s.
    """
    (children,) = [s for s in _statements(CFN_EXEC_2_POLICY_NAME) if s["Sid"] == "HttpApiChildren"]
    assert children == {
        "Sid": "HttpApiChildren",
        "Effect": "Allow",
        "Action": ["apigateway:POST", "apigateway:PUT", "apigateway:PATCH", "apigateway:DELETE"],
        "Resource": f"{API}/apis/*/*",
    }
    route = f"{HTTP_API}/routes/r1"
    assert children in _allows(CFN_EXEC_2_POLICY_NAME, "apigateway:DELETE", route)
    reading = _allows(CFN_EXEC_2_POLICY_NAME, "apigateway:GET", route)
    assert [s["Sid"] for s in reading] == ["ApiRead"]


def test_domain_certificates_hold_only_the_certificate_actions() -> None:
    """A known gap, recorded: the certificate actions take no tag condition.

    API Gateway's Service Authorization Reference gives `AddCertificateToDomain` and
    `RemoveCertificateFromDomain` no condition key of their own, and the domain has no tags before
    it is made. Each is an additional authorization only: no domain is made or changed without a
    `POST` or `PATCH`, which `ApiCreate` and `ApiOwned` hold to the tag. Removing is allowed on a
    domain, never on the collection, since only the domain's update and delete handlers call it;
    without it a rolled-back first deploy could not delete the domain.
    """
    by_sid = {s["Sid"]: s for s in _statements(EXECUTION)}
    assert "DomainCertificates" not in by_sid
    assert by_sid["DomainCertificatesAdd"] == {
        "Sid": "DomainCertificatesAdd",
        "Effect": "Allow",
        "Action": "apigateway:AddCertificateToDomain",
        "Resource": [f"{API}/domainnames", f"{API}/domainnames/*"],
    }
    assert by_sid["DomainCertificatesRemove"] == {
        "Sid": "DomainCertificatesRemove",
        "Effect": "Allow",
        "Action": "apigateway:RemoveCertificateFromDomain",
        "Resource": f"{API}/domainnames/*",
    }
    assert not _allows(EXECUTION, "apigateway:RemoveCertificateFromDomain", f"{API}/domainnames")


def test_the_apis_role_is_created_only_with_the_boundary_and_passed_only_to_lambda() -> None:
    """The API's role is made with the boundary (D47), and passed to Lambda alone."""
    for action in ("iam:CreateRole", "iam:PutRolePolicy"):
        assert _conditions(EXECUTION, action, API_EXECUTION_ROLE) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]
    (passing,) = _allows(EXECUTION, "iam:PassRole", API_EXECUTION_ROLE)
    assert "lambda.amazonaws.com" in passing["Condition"]["StringEquals"]["iam:PassedToService"]


@pytest.mark.parametrize(
    ("action", "resource"),
    [
        ("dynamodb:GetItem", DATA_TABLE),
        ("dynamodb:Query", DATA_TABLE),
        ("dynamodb:PutItem", DATA_TABLE),
        ("dynamodb:DeleteItem", DATA_TABLE),
        ("logs:CreateLogStream", f"{API_LOG_GROUP}:log-stream:2026/12/04/[$LATEST]abc"),
        ("logs:PutLogEvents", f"{API_LOG_GROUP}:log-stream:2026/12/04/[$LATEST]abc"),
        ("sqs:SendMessage", CHECKS_QUEUE),
    ],
)
def test_the_boundary_allows_what_the_apis_role_uses(action: str, resource: str) -> None:
    """The boundary's `TableData`, `WriteLogs` and `QueueMessages` cover the API's role."""
    assert _allows(PERMISSIONS_BOUNDARY_NAME, action, resource)


def test_the_execution_policy_cannot_invoke_the_api_or_use_the_table() -> None:
    """CloudFormation makes the API's function and never invokes it or reads the users."""
    assert not _allows(EXECUTION, "lambda:InvokeFunction", API_FUNCTION)
    assert not _allows(EXECUTION, "dynamodb:GetItem", DATA_TABLE)


@pytest.mark.parametrize(
    "action",
    [
        "acm:RequestCertificate",
        "acm:DescribeCertificate",
        "acm:ListTagsForCertificate",
        "acm:AddTagsToCertificate",
        "acm:RemoveTagsFromCertificate",
        "acm:DeleteCertificate",
        "acm:UpdateCertificateOptions",
        "acm:RenewCertificate",
        "acm:ExportCertificate",
        "acm:ImportCertificate",
    ],
)
def test_no_deploy_can_read_change_or_delete_a_certificate(action: str) -> None:
    """Since D115 the API's certificate is Terry's and only imported by its ARN (D117).

    No stack makes a certificate, and no handler of `AWS::ApiGatewayV2::DomainName` or
    `AWS::ApiGatewayV2::ApiMapping` lists an ACM action, so the deploy MUST NOT be able to retag or
    delete the owner's certificate, whatever its tags. `acm:RequestCertificate`, which was left in
    `UnscopedInRegion` after D115, was dropped by E0.9-T01-S02 (D117, D147, 8).
    """
    certificate = (
        f"arn:aws:acm:us-east-2:{ACCOUNT}:certificate/00000000-0000-4000-8000-000000000002"
    )
    assert not _allows(EXECUTION, action, certificate)
    assert not [
        s for s in _statements(EXECUTION) if s["Sid"] in {"Certificates", "OwnCertificates"}
    ]


@pytest.mark.parametrize("name", NAMES)
def test_no_policy_holds_any_acm_action(name: str) -> None:
    """No execution policy or boundary statement names an `acm:` action, wildcard or not."""
    for statement in _statements(name):
        actions = statement.get("Action", [])
        for action in [actions] if isinstance(actions, str) else actions:
            assert not action.lower().startswith("acm:"), (name, statement["Sid"], action)


# The API's warming schedule (E0.8-T02-S03, D129, #74): a schedule, its role and the function's
# asynchronous invocation's settings, each of a kind the stack already has. No widening, which
# matters since `itinerarywatch-cfn-exec-2` is at IAM's limit of five versions (D117).

API_WARMING_SCHEDULE = (
    f"arn:aws:scheduler:us-east-2:{ACCOUNT}:schedule/default/itinerarywatch-api-warming"
)
API_WARMING_SCHEDULE_ROLE = f"arn:aws:iam::{ACCOUNT}:role/itinerarywatch-api-warming-schedule"
# What CloudFormation calls for them: the checker's schedule, its role and its function's
# `AWS::Lambda::EventInvokeConfig`, made the API's.
API_WARMING_DEPLOY = [
    (
        action,
        resource.replace(CHECKER_SCHEDULE, API_WARMING_SCHEDULE)
        .replace(CHECKER_SCHEDULE_ROLE, API_WARMING_SCHEDULE_ROLE)
        .replace(CHECKER_FUNCTION, API_FUNCTION),
    )
    for action, resource in CHECKER_DEPLOY
    if resource in {CHECKER_SCHEDULE, CHECKER_SCHEDULE_ROLE} or "EventInvokeConfig" in action
]


def test_the_warming_deploy_names_the_schedule_its_role_and_the_apis_invoke_settings() -> None:
    """The list the next test checks holds the three new resources' calls, and no checker's."""
    assert {resource for _, resource in API_WARMING_DEPLOY} == {
        API_WARMING_SCHEDULE,
        API_WARMING_SCHEDULE_ROLE,
        API_FUNCTION,
        f"{API_FUNCTION}:$LATEST",
    }
    actions = {action for action, _ in API_WARMING_DEPLOY}
    assert {
        "scheduler:CreateSchedule",
        "iam:CreateRole",
        "iam:PutRolePolicy",
        "iam:PassRole",
        "lambda:PutFunctionEventInvokeConfig",
    } <= actions


@pytest.mark.parametrize(("action", "resource"), API_WARMING_DEPLOY)
def test_the_execution_policy_allows_the_warming_schedules_deploy(
    action: str, resource: str
) -> None:
    """Each call CloudFormation makes for the warming schedule is allowed: no policy change."""
    assert _allows(EXECUTION, action, resource)


@pytest.mark.parametrize(
    ("action", "resource", "statement"),
    [
        ("scheduler:CreateSchedule", API_WARMING_SCHEDULE, "Schedules"),
        ("iam:CreateRole", API_WARMING_SCHEDULE_ROLE, "RolesWithBoundary"),
        ("iam:PutRolePolicy", API_WARMING_SCHEDULE_ROLE, "RolesWithBoundary"),
        ("iam:GetRole", API_WARMING_SCHEDULE_ROLE, "Roles"),
        ("iam:PassRole", API_WARMING_SCHEDULE_ROLE, "PassRoles"),
        ("lambda:PutFunctionEventInvokeConfig", f"{API_FUNCTION}:$LATEST", "Functions"),
    ],
)
def test_each_warming_call_is_allowed_by_the_statement_meant(
    action: str, resource: str, statement: str
) -> None:
    """The statements `infra/README.md` names for the warming schedule are those that allow it."""
    allowing = [allowing["Sid"] for allowing in _allows(EXECUTION, action, resource)]
    assert allowing == [statement]


def test_the_warming_schedules_role_has_the_boundary_and_is_passed_to_the_scheduler() -> None:
    """Its role is made with the boundary (D47), and MAY be passed to EventBridge Scheduler."""
    for action in ("iam:CreateRole", "iam:PutRolePolicy"):
        assert _conditions(EXECUTION, action, API_WARMING_SCHEDULE_ROLE) == [
            {"StringEquals": {"iam:PermissionsBoundary": BOUNDARY_ARN}},
        ]
    (passing,) = _allows(EXECUTION, "iam:PassRole", API_WARMING_SCHEDULE_ROLE)
    assert "scheduler.amazonaws.com" in passing["Condition"]["StringEquals"]["iam:PassedToService"]


def test_the_boundary_lets_the_warming_schedules_role_invoke_the_api_function() -> None:
    """The boundary's `InvokeFunctions` covers the role's one permission, unconditioned."""
    assert _conditions(PERMISSIONS_BOUNDARY_NAME, "lambda:InvokeFunction", API_FUNCTION) == [None]
    assert [
        s["Sid"] for s in _allows(PERMISSIONS_BOUNDARY_NAME, "lambda:InvokeFunction", API_FUNCTION)
    ] == ["InvokeFunctions"]
