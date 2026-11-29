"""Tests of the two stacks, over their synthesized templates."""

import json
from typing import TYPE_CHECKING, Any

import pytest
from aws_cdk import App, Stack
from aws_cdk.assertions import Match, Template

from app import build

if TYPE_CHECKING:
    from collections.abc import Mapping

ACCOUNT = "123456789012"
QUALIFIER = "hnb659fds"
SUBJECT = "repo:SixbucksSolutions/ItineraryWatch:ref:refs/heads/main"
OIDC_HOST = "token.actions.githubusercontent.com"
BOOTSTRAP_ROLE_KINDS = ("deploy", "file-publishing", "image-publishing", "lookup")
ONE_HOUR_IN_SECONDS = 3600


@pytest.fixture(autouse=True)
def _placeholder_account(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CDK_DEFAULT_ACCOUNT", ACCOUNT)


def _stack(app: App, name: str) -> Stack:
    stack = app.node.find_child(name)
    assert isinstance(stack, Stack)
    return stack


def _template(name: str, context: Mapping[str, object] | None = None) -> Template:
    return Template.from_stack(_stack(build(context), name))


def _role_properties(template: Template) -> dict[str, Any]:
    roles = template.find_resources("AWS::IAM::Role")
    assert len(roles) == 1
    properties: dict[str, Any] = next(iter(roles.values()))["Properties"]
    return properties


def test_app_stack_has_no_resources() -> None:
    """The application stack is empty until later stories fill it."""
    assert "Resources" not in _template("ItineraryWatchApp").to_json()


def test_app_has_exactly_the_two_stacks() -> None:
    """No other stack exists."""
    stacks = [child.node.id for child in build().node.children if isinstance(child, Stack)]
    assert sorted(stacks) == ["ItineraryWatchApp", "ItineraryWatchDeployRole"]


@pytest.mark.parametrize("name", ["ItineraryWatchApp", "ItineraryWatchDeployRole"])
def test_stacks_are_in_us_east_2_only(name: str) -> None:
    """Both stacks use us-east-2, and us-east-1 appears nowhere (D39)."""
    stack = _stack(build(), name)
    assert stack.region == "us-east-2"
    assert stack.account == ACCOUNT
    assert "us-east-1" not in json.dumps(Template.from_stack(stack).to_json())


def test_synthesis_needs_no_account(monkeypatch: pytest.MonkeyPatch) -> None:
    """With no account set, synthesis still works and the template uses the pseudo parameter."""
    monkeypatch.delenv("CDK_DEFAULT_ACCOUNT")
    template = _template("ItineraryWatchDeployRole")
    assert "AWS::AccountId" in json.dumps(template.to_json())


def test_deploy_role_stack_has_one_provider_and_one_role_and_nothing_else() -> None:
    """The stack holds the OIDC provider and the role only."""
    template = _template("ItineraryWatchDeployRole")
    template.resource_count_is("AWS::IAM::OIDCProvider", 1)
    template.resource_count_is("AWS::IAM::Role", 1)
    types = sorted(resource["Type"] for resource in template.to_json()["Resources"].values())
    assert types == ["AWS::IAM::OIDCProvider", "AWS::IAM::Role"]


def test_oidc_provider_is_githubs_with_the_sts_audience() -> None:
    """The provider is GitHub's, for the audience sts.amazonaws.com."""
    _template("ItineraryWatchDeployRole").has_resource_properties(
        "AWS::IAM::OIDCProvider",
        {"Url": f"https://{OIDC_HOST}", "ClientIdList": ["sts.amazonaws.com"]},
    )


def test_trust_policy_allows_only_the_main_branch_of_the_repository() -> None:
    """The trust policy names the audience and the exact subject, with StringEquals."""
    trust = _role_properties(_template("ItineraryWatchDeployRole"))["AssumeRolePolicyDocument"]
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
    assert list(statement["Principal"]) == ["Federated"]


def test_session_lasts_one_hour() -> None:
    """The role's longest session is one hour."""
    properties = _role_properties(_template("ItineraryWatchDeployRole"))
    assert properties["MaxSessionDuration"] == ONE_HOUR_IN_SECONDS


def test_only_permission_is_assuming_the_four_bootstrap_roles() -> None:
    """The role's one policy lets it assume the bootstrap's four roles, listed one by one."""
    policies = _role_properties(_template("ItineraryWatchDeployRole"))["Policies"]
    assert len(policies) == 1
    statements = policies[0]["PolicyDocument"]["Statement"]
    assert len(statements) == 1
    assert statements[0]["Effect"] == "Allow"
    assert statements[0]["Action"] == ["sts:AssumeRole", "sts:TagSession"]
    assert statements[0]["Resource"] == [
        f"arn:aws:iam::{ACCOUNT}:role/cdk-{QUALIFIER}-{kind}-role-{ACCOUNT}-us-east-2"
        for kind in BOOTSTRAP_ROLE_KINDS
    ]


def test_output_gives_the_role_arn() -> None:
    """The one output is the role's ARN, for the repository variable."""
    template = _template("ItineraryWatchDeployRole")
    assert list(template.to_json()["Outputs"]) == ["DeployRoleArn"]
    template.has_output(
        "DeployRoleArn",
        {"Value": {"Fn::GetAtt": [Match.string_like_regexp("^DeployRole"), "Arn"]}},
    )


def test_repository_branch_and_qualifier_come_from_context() -> None:
    """A self-hoster changes the repository, the branch and the qualifier through context."""
    template = _template(
        "ItineraryWatchDeployRole",
        {
            "githubRepository": "example/their-fork",
            "githubBranch": "release/1",
            "bootstrapQualifier": "custom1",
        },
    )
    text = json.dumps(template.to_json())
    assert "repo:example/their-fork:ref:refs/heads/release/1" in text
    assert "cdk-custom1-deploy-role-" in text
    assert "SixbucksSolutions" not in text


def test_an_existing_provider_is_imported_instead_of_created() -> None:
    """An account that already has GitHub's provider names it, and none is created."""
    arn = f"arn:aws:iam::{ACCOUNT}:oidc-provider/{OIDC_HOST}"
    template = _template("ItineraryWatchDeployRole", {"githubOidcProviderArn": arn})
    template.resource_count_is("AWS::IAM::OIDCProvider", 0)
    template.resource_count_is("AWS::IAM::Role", 1)
    assert arn in json.dumps(template.to_json())


@pytest.mark.parametrize(
    ("key", "value"),
    [
        ("githubRepository", "owner/*"),
        ("githubRepository", "no-slash"),
        ("githubBranch", "ma*n"),
        ("githubBranch", ""),
        ("bootstrapQualifier", "has-dash"),
    ],
)
def test_bad_context_is_refused(key: str, value: str) -> None:
    """A value that is not a plain name stops synthesis."""
    with pytest.raises(ValueError, match="is not valid"):
        build({key: value})
