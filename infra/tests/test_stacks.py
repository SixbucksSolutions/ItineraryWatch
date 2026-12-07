"""Tests of the two stacks, over their synthesized templates."""

import json
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import App, Stack
from aws_cdk import aws_apigateway as apigateway
from aws_cdk import aws_apigatewayv2 as apigatewayv2
from aws_cdk import aws_certificatemanager as acm
from aws_cdk import aws_iam as iam
from aws_cdk import aws_ses as ses
from aws_cdk.assertions import Match, Template

from itinerarywatch_infra.config import environment
from tests.instance import QUALIFIER, REGION, build_with, instance

if TYPE_CHECKING:
    from collections.abc import Mapping

ACCOUNT = "123456789012"
APP = "itinerarywatch-app"
DEPLOY_ROLE = "itinerarywatch-deploy-role"
# GitHub's immutable subject: the owner and the repository each carry their numeric id. These are
# the example's, `example-owner/itinerarywatch`.
SUBJECT = "repo:example-owner@999999990001/itinerarywatch@999999990002:ref:refs/heads/main"
OIDC_HOST = "token.actions.githubusercontent.com"
BOOTSTRAP_ROLE_KINDS = ("deploy", "file-publishing", "image-publishing")
ONE_HOUR_IN_SECONDS = 3600
BOUNDARY = "itinerarywatch-boundary"
BOUNDARY_ARN = f"arn:aws:iam::{ACCOUNT}:policy/{BOUNDARY}"


def build(settings: Mapping[str, object] | None = None) -> App:
    """Build the app as `app.py` does, with no asset bundled: `cdk synth` in CI builds them."""
    return build_with(settings)


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _stack(app: App, name: str) -> Stack:
    stack = app.node.find_child(name)
    assert isinstance(stack, Stack)
    return stack


def _template(name: str, context: Mapping[str, object] | None = None) -> Template:
    return Template.from_stack(_stack(build(context), name))


def _stacks(app: App) -> list[Stack]:
    return [child for child in app.node.children if isinstance(child, Stack)]


def _resolved(value: object) -> str:
    # The synthesizer writes the boundary as a join of the partition and account pseudo
    # parameters; this renders it as the ARN CloudFormation resolves it to.
    if isinstance(value, str):
        return value
    assert isinstance(value, dict)
    if "Ref" in value:
        return {"AWS::Partition": "aws", "AWS::AccountId": ACCOUNT}[value["Ref"]]
    separator, parts = value["Fn::Join"]
    return str(separator).join(_resolved(part) for part in parts)


def _role_properties(template: Template) -> dict[str, Any]:
    roles = template.find_resources("AWS::IAM::Role")
    assert len(roles) == 1
    properties: dict[str, Any] = next(iter(roles.values()))["Properties"]
    return properties


def test_app_has_exactly_the_two_stacks() -> None:
    """No other stack exists."""
    assert sorted(stack.node.id for stack in _stacks(build())) == [APP, DEPLOY_ROLE]


@pytest.mark.parametrize("name", [APP, DEPLOY_ROLE])
def test_stacks_use_the_instances_bootstrap_only(name: str) -> None:
    """Each stack is bootstrapped with the instance's own qualifier, never the default (D46)."""
    stack = _stack(build(), name)
    template = json.dumps(Template.from_stack(stack).to_json())
    assert f"/cdk-bootstrap/{QUALIFIER}/version" in template
    assert "hnb659fds" not in template


def test_the_bootstrap_resources_in_the_assembly_are_the_instances_only() -> None:
    """The cloud assembly's role, bucket and parameter names never name the default qualifier."""
    assembly = build().synth()
    for name in (APP, DEPLOY_ROLE):
        artifact = assembly.get_stack_artifact(name)
        assert f"cdk-{QUALIFIER}-deploy-role-" in (artifact.assume_role_arn or "")
        assert (
            artifact.bootstrap_stack_version_ssm_parameter == f"/cdk-bootstrap/{QUALIFIER}/version"
        )
        assert f"cdk-{QUALIFIER}-cfn-exec-role-" in (
            artifact.cloud_formation_execution_role_arn or ""
        )
        assets = Path(assembly.directory, f"{name}.assets.json").read_text()
        assert f"cdk-{QUALIFIER}-assets-" in assets
        assert f"cdk-{QUALIFIER}-file-publishing-role-" in assets
    manifests = list(Path(assembly.directory).glob("*.json"))
    assert manifests
    assert all("hnb659fds" not in path.read_text() for path in manifests)


@pytest.mark.parametrize("name", [APP, DEPLOY_ROLE])
def test_stacks_carry_the_project_tag(name: str) -> None:
    """Each stack carries the project tag itself, for CloudFormation to pass on (D46)."""
    assert _stack(build(), name).tags.tag_values() == {"project": "itinerarywatch"}


def test_the_role_and_provider_carry_the_project_tag() -> None:
    """The role and the OIDC provider carry the project tag in the template (D46)."""
    template = _template(DEPLOY_ROLE)
    tag = Match.array_with([{"Key": "project", "Value": "itinerarywatch"}])
    template.has_resource_properties("AWS::IAM::Role", {"Tags": tag})
    template.has_resource_properties("AWS::IAM::OIDCProvider", {"Tags": tag})


def test_the_role_name_has_the_project_prefix() -> None:
    """The one name the app sets starts with the project's prefix (D46)."""
    assert _role_properties(_template(DEPLOY_ROLE))["RoleName"] == "itinerarywatch-github-deploy"


@pytest.mark.parametrize("name", [APP, DEPLOY_ROLE])
def test_stacks_are_in_the_instances_region_only(name: str) -> None:
    """Both stacks use the instance's region, and no other region appears (D147, 6)."""
    stack = _stack(build(), name)
    assert stack.region == REGION
    assert stack.account == ACCOUNT
    text = json.dumps(Template.from_stack(stack).to_json())
    assert "us-east-1" not in text
    assert "us-east-2" not in text


@pytest.mark.parametrize("region", ["us-west-2", "ap-southeast-1", "us-gov-west-1"])
def test_the_region_follows_the_instance(region: str) -> None:
    """The region is a value (D147, 6): both stacks and the bootstrap roles' ARNs follow it."""
    app = build({"awsRegion": region})
    for name in (APP, DEPLOY_ROLE):
        assert _stack(app, name).region == region
    policies = _role_properties(Template.from_stack(_stack(app, DEPLOY_ROLE)))["Policies"]
    resources = policies[0]["PolicyDocument"]["Statement"][0]["Resource"]
    assert all(resource.endswith(f"-{region}") for resource in resources)


def test_synthesis_needs_no_account(monkeypatch: pytest.MonkeyPatch) -> None:
    """With no account set, synthesis still works and the template uses the pseudo parameter."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    template = _template(DEPLOY_ROLE)
    assert "AWS::AccountId" in json.dumps(template.to_json())


def test_the_application_stack_holds_the_functions_the_tables_and_nothing_else() -> None:
    """The resources of the application stack, by type, and no OIDC provider (D51).

    The two tables (E0.4-T01-S03) are checked by `test_tables.py`; the checker's function, its
    asynchronous invocation's settings, its log group and its role, the checks queue, its
    dead-letter queue and the queue's trigger of the checker, and the dispatcher's function, its
    asynchronous invocation's settings, its log group, its role, its schedule and that schedule's
    role (E0.7-T04-S01) by `test_checker.py`; the rehearsal's function, its asynchronous
    invocation's settings, its log group and its role, the history function, its log group and its
    role, and the role GitHub assumes to invoke them, the checker and the notifier (E0.4-T03-S02)
    by `test_rehearsal_and_history.py`; SES's domain identity, the notifier's function, its
    asynchronous invocation's settings, its log group, its role, its schedule and that schedule's
    role (E0.6-T03-S01) by `test_notifier.py`; and the API's HTTP API, integration, route and
    stage, its function, its permission for API Gateway, its log group and its role, with no custom
    domain while no certificate id is given (E0.7-T04-S02), and its asynchronous invocation's
    settings, its warming schedule and that schedule's role (E0.8-T02-S03) by `test_api.py`.
    """
    template = _template(APP, {"apiCertificateId": None})
    resources = template.to_json()["Resources"].values()
    assert sorted(resource["Type"] for resource in resources) == [
        "AWS::ApiGatewayV2::Api",
        "AWS::ApiGatewayV2::Integration",
        "AWS::ApiGatewayV2::Route",
        "AWS::ApiGatewayV2::Stage",
        "AWS::DynamoDB::Table",
        "AWS::DynamoDB::Table",
        *["AWS::IAM::Role"] * 10,
        *["AWS::Lambda::EventInvokeConfig"] * 5,
        "AWS::Lambda::EventSourceMapping",
        *["AWS::Lambda::Function"] * 6,
        "AWS::Lambda::Permission",
        *["AWS::Logs::LogGroup"] * 6,
        "AWS::SES::EmailIdentity",
        *["AWS::SQS::Queue"] * 2,
        *["AWS::Scheduler::Schedule"] * 3,
    ]
    assert "Custom::AWSCDKOpenIdConnectProvider" not in json.dumps(template.to_json())


def test_deploy_role_stack_has_one_provider_and_one_role_and_nothing_else() -> None:
    """The stack holds the OIDC provider and the role only."""
    template = _template(DEPLOY_ROLE)
    template.resource_count_is("AWS::IAM::OIDCProvider", 1)
    template.resource_count_is("AWS::IAM::Role", 1)
    types = sorted(resource["Type"] for resource in template.to_json()["Resources"].values())
    assert types == ["AWS::IAM::OIDCProvider", "AWS::IAM::Role"]


def test_oidc_provider_is_githubs_with_the_sts_audience() -> None:
    """The provider is GitHub's, for the audience sts.amazonaws.com."""
    _template(DEPLOY_ROLE).has_resource_properties(
        "AWS::IAM::OIDCProvider",
        {"Url": f"https://{OIDC_HOST}", "ClientIdList": ["sts.amazonaws.com"]},
    )


def test_trust_policy_allows_only_the_main_branch_of_the_repository() -> None:
    """The trust policy names the audience and the exact subject, with StringEquals."""
    trust = _role_properties(_template(DEPLOY_ROLE))["AssumeRolePolicyDocument"]
    assert len(trust["Statement"]) == 1
    statement = trust["Statement"][0]
    assert statement["Effect"] == "Allow"
    assert statement["Action"] == "sts:AssumeRoleWithWebIdentity"
    assert statement["Condition"] == {
        "StringEquals": {
            f"{OIDC_HOST}:aud": "sts.amazonaws.com",
            f"{OIDC_HOST}:sub": SUBJECT,
        },
    }
    provider = next(iter(_template(DEPLOY_ROLE).find_resources("AWS::IAM::OIDCProvider")))
    assert statement["Principal"] == {"Federated": {"Ref": provider}}


def test_session_lasts_one_hour() -> None:
    """The role's longest session is one hour."""
    properties = _role_properties(_template(DEPLOY_ROLE))
    assert properties["MaxSessionDuration"] == ONE_HOUR_IN_SECONDS


def test_only_permission_is_assuming_the_three_bootstrap_roles() -> None:
    """The role's one policy lets it assume the bootstrap's three roles, listed one by one."""
    policies = _role_properties(_template(DEPLOY_ROLE))["Policies"]
    assert len(policies) == 1
    statements = policies[0]["PolicyDocument"]["Statement"]
    assert len(statements) == 1
    assert statements[0]["Effect"] == "Allow"
    assert statements[0]["Action"] == "sts:AssumeRole"
    assert statements[0]["Resource"] == [
        f"arn:aws:iam::{ACCOUNT}:role/cdk-{QUALIFIER}-{kind}-role-{ACCOUNT}-{REGION}"
        for kind in BOOTSTRAP_ROLE_KINDS
    ]


def test_output_gives_the_role_arn() -> None:
    """The one output is the role's ARN, for the repository variable."""
    template = _template(DEPLOY_ROLE)
    assert list(template.to_json()["Outputs"]) == ["DeployRoleArn"]
    template.has_output(
        "DeployRoleArn",
        {"Value": {"Fn::GetAtt": [Match.string_like_regexp("^DeployRole"), "Arn"]}},
    )


def test_repository_and_qualifier_come_from_the_instance_and_the_branch_from_context() -> None:
    """An instance's repository, its ids and its qualifier, and a branch given as context."""
    template = _template(
        DEPLOY_ROLE,
        {
            "githubRepository": "example/their-fork",
            "githubOwnerId": "1234",
            "githubRepositoryId": 56789,
            "githubBranch": "release/1",
            "bootstrapQualifier": "custom1",
        },
    )
    text = json.dumps(template.to_json())
    assert "repo:example@1234/their-fork@56789:ref:refs/heads/release/1" in text
    assert "cdk-custom1-deploy-role-" in text
    assert "example-owner" not in text


@pytest.mark.parametrize("flag", [True, "true"])
def test_an_existing_provider_is_used_instead_of_created(flag: object) -> None:
    """An account that already has GitHub's provider uses it, and none is created."""
    template = _template(DEPLOY_ROLE, {"githubOidcProviderExists": flag})
    template.resource_count_is("AWS::IAM::OIDCProvider", 0)
    template.resource_count_is("AWS::IAM::Role", 1)
    trust = _role_properties(template)["AssumeRolePolicyDocument"]
    arn = f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}"
    assert trust["Statement"][0]["Principal"] == {"Federated": arn}


@pytest.mark.parametrize("flag", [False, "false"])
def test_a_provider_is_created_unless_told_otherwise(flag: object) -> None:
    """The stack creates GitHub's provider when the flag is false."""
    _template(DEPLOY_ROLE, {"githubOidcProviderExists": flag}).resource_count_is(
        "AWS::IAM::OIDCProvider",
        1,
    )


def test_synthesis_without_an_account_still_names_only_the_instances_region(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """CI synthesizes with no account; the bootstrap role ARNs then use the pseudo parameter."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    policies = _role_properties(_template(DEPLOY_ROLE))["Policies"]
    resources = json.dumps(policies[0]["PolicyDocument"]["Statement"][0]["Resource"])
    assert resources.count(f"-{REGION}") == len(BOOTSTRAP_ROLE_KINDS)
    assert "us-east-1" not in resources
    assert "*" not in resources


@pytest.mark.parametrize(
    ("key", "value"),
    [
        ("githubRepository", "owner/*"),
        ("githubRepository", "no-slash"),
        ("githubOwnerId", "999999990001*"),
        ("githubOwnerId", "0"),
        ("githubOwnerId", True),
        ("githubRepositoryId", ""),
        ("githubRepositoryId", "12a"),
        ("githubBranch", "ma*n"),
        ("githubBranch", ""),
        ("bootstrapQualifier", "has-dash"),
        ("githubOidcProviderExists", "yes"),
        ("githubOidcProviderExists", 1),
    ],
)
def test_bad_context_is_refused(key: str, value: object) -> None:
    """A value that is not a plain name stops synthesis, naming it."""
    with pytest.raises(ValueError, match=f"{key} is not valid"):
        build({key: value})


@pytest.mark.parametrize("exists", [False, True])
def test_every_role_in_every_stack_carries_the_boundary(exists: object) -> None:
    """Each IAM role the app makes carries the `itinerarywatch-boundary` policy (D47)."""
    roles = 0
    for stack in _stacks(build({"githubOidcProviderExists": exists})):
        for role in Template.from_stack(stack).find_resources("AWS::IAM::Role").values():
            roles += 1
            boundary = _resolved(role["Properties"]["PermissionsBoundary"])
            assert boundary == BOUNDARY_ARN
    # The deploy role and the application stack's ten roles are there in both cases, so the loop
    # above has checked something: the notifier's (E0.6-T03-S01), the dispatcher's (E0.7-T04-S01)
    # and the API's (E0.7-T04-S02, and its warming schedule's, E0.8-T02-S03) two each, the
    # checker's one, and the rehearsal's, the history function's and their GitHub role
    # (E0.4-T03-S02).
    assert roles == 11  # noqa: PLR2004 - The deploy role and the application stack's ten.


def test_a_role_a_later_story_adds_carries_the_boundary_too() -> None:
    """The boundary reaches a role added to any stack, whether a CDK role or a raw CfnRole."""
    app = build()
    stack = _stack(app, APP)
    principal = iam.ServicePrincipal("lambda.amazonaws.com")
    iam.Role(stack, "LaterRole", assumed_by=principal)
    iam.CfnRole(
        stack,
        "LaterRawRole",
        assume_role_policy_document=iam.PolicyDocument(
            statements=[iam.PolicyStatement(actions=["sts:AssumeRole"], principals=[principal])],
        ),
    )
    roles = {
        logical_id: role
        for logical_id, role in Template.from_stack(stack).find_resources("AWS::IAM::Role").items()
        if logical_id.startswith("LaterR")
    }
    assert len(roles) == 2  # noqa: PLR2004 - The two roles made just above.
    for role in roles.values():
        assert _resolved(role["Properties"]["PermissionsBoundary"]) == BOUNDARY_ARN


def test_the_boundary_needs_no_account(monkeypatch: pytest.MonkeyPatch) -> None:
    """With no account set, the boundary's ARN uses CloudFormation's account pseudo parameter."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    boundary = _role_properties(_template(DEPLOY_ROLE))["PermissionsBoundary"]
    assert {"Ref": "AWS::AccountId"} in boundary["Fn::Join"][1]
    assert _resolved(boundary) == BOUNDARY_ARN


def test_every_stack_name_has_the_project_prefix() -> None:
    """Each stack's name starts with `itinerarywatch`, so CDK's generated names do too (D47)."""
    stacks = _stacks(build())
    assert stacks
    for stack in stacks:
        assert stack.stack_name.startswith("itinerarywatch-")
        assert stack.node.id == stack.stack_name


def test_the_deploy_role_cannot_assume_the_lookup_role() -> None:
    """The lookup role holds ReadOnlyAccess across the shared account, so it is left out (D46)."""
    text = json.dumps(_role_properties(_template(DEPLOY_ROLE))["Policies"])
    assert f"cdk-{QUALIFIER}-deploy-role-" in text
    assert "lookup" not in text


def _project_tagged(properties: dict[str, Any]) -> bool:
    # CloudFormation writes tags as a list of Key and Value for most types, and as a map for
    # API Gateway V2's.
    tags = properties.get("Tags")
    if isinstance(tags, dict):
        return tags.get("project") == "itinerarywatch"
    return {"Key": "project", "Value": "itinerarywatch"} in (tags or [])


def test_apis_and_email_resources_carry_the_project_tag() -> None:
    """The app's tag reaches the resources whose create and change the policy ties to it (D47)."""
    app = build()
    stack = Stack(app, "itinerarywatch-tag-probe", env=environment(instance()))
    rest = apigateway.RestApi(stack, "Rest")
    rest.root.add_method("GET")
    apigatewayv2.HttpApi(stack, "Http")
    certificate = acm.Certificate.from_certificate_arn(
        stack,
        "Certificate",
        f"arn:aws:acm:{REGION}:{ACCOUNT}:certificate/example",
    )
    apigateway.DomainName(
        stack,
        "Domain",
        domain_name="api.example.com",
        certificate=certificate,
    )
    ses.EmailIdentity(stack, "Identity", identity=ses.Identity.domain("example.com"))
    ses.ConfigurationSet(stack, "Mail", configuration_set_name="itinerarywatch-mail")
    template = Template.from_stack(stack)
    for kind in (
        "AWS::ApiGateway::RestApi",
        "AWS::ApiGateway::Stage",
        "AWS::ApiGateway::DomainName",
        "AWS::ApiGatewayV2::Api",
        "AWS::ApiGatewayV2::Stage",
        "AWS::SES::EmailIdentity",
        "AWS::SES::ConfigurationSet",
    ):
        resources = template.find_resources(kind)
        assert resources, kind
        for resource in resources.values():
            assert _project_tagged(resource["Properties"]), kind


def test_the_subject_is_the_immutable_one() -> None:
    """The trust policy names GitHub's immutable subject, with no plain-name form beside it."""
    trust = _role_properties(_template(DEPLOY_ROLE))["AssumeRolePolicyDocument"]
    condition = trust["Statement"][0]["Condition"]["StringEquals"]
    assert condition[f"{OIDC_HOST}:sub"] == SUBJECT
    assert "repo:example-owner/itinerarywatch:" not in json.dumps(trust)
