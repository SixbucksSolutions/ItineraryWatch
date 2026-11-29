"""The stack holding GitHub's OIDC provider and the role a deploy assumes (D43, D44)."""

from typing import TYPE_CHECKING

from aws_cdk import CfnOutput, Duration, Environment, Stack
from aws_cdk import aws_iam as iam

from itinerarywatch_infra.config import REGION, DeployRoleConfig

if TYPE_CHECKING:
    from constructs import Construct

_OIDC_HOST = "token.actions.githubusercontent.com"
_OIDC_AUDIENCE = "sts.amazonaws.com"

# The roles `cdk bootstrap` creates, which `cdk deploy` assumes. The deploy role gets these four
# and nothing else: the bootstrap's own deploy role holds the permissions to change resources.
_BOOTSTRAP_ROLE_KINDS = ("deploy", "file-publishing", "image-publishing", "lookup")


class DeployRoleStack(Stack):
    """GitHub's OIDC provider, and a role only one branch of one repository MAY assume.

    Terry deploys this stack once, from his laptop, after `cdk bootstrap`; every later deploy
    assumes the role through OIDC, with no stored AWS key.
    """

    def __init__(
        self,
        scope: Construct,
        construct_id: str,
        *,
        env: Environment,
        config: DeployRoleConfig,
    ) -> None:
        """Create the stack in `env`, for the repository and branch in `config`."""
        super().__init__(scope, construct_id, env=env)

        if config.existing_oidc_provider_arn is None:
            # The native resource needs no custom-resource Lambda function, and no thumbprint:
            # AWS verifies GitHub's provider against its own trusted certificate authorities.
            provider = iam.OidcProviderNative(
                self,
                "GitHubOidcProvider",
                url=f"https://{_OIDC_HOST}",
                client_ids=[_OIDC_AUDIENCE],
            )
            provider_arn = provider.oidc_provider_arn
        else:
            # An account holds one provider per URL, so a self-hoster whose account already has
            # GitHub's provider names it here instead of creating a second one.
            provider_arn = config.existing_oidc_provider_arn

        role = iam.Role(
            self,
            "DeployRole",
            role_name="itinerarywatch-github-deploy",
            description="Assumed by GitHub Actions through OIDC to deploy ItineraryWatch.",
            max_session_duration=Duration.hours(1),
            assumed_by=iam.FederatedPrincipal(
                provider_arn,
                conditions={
                    "StringEquals": {
                        f"{_OIDC_HOST}:aud": _OIDC_AUDIENCE,
                        f"{_OIDC_HOST}:sub": config.github_subject,
                    },
                },
                assume_role_action="sts:AssumeRoleWithWebIdentity",
            ),
            inline_policies={
                "AssumeCdkBootstrapRoles": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["sts:AssumeRole", "sts:TagSession"],
                            resources=[
                                self._bootstrap_role_arn(config.bootstrap_qualifier, kind)
                                for kind in _BOOTSTRAP_ROLE_KINDS
                            ],
                        ),
                    ],
                ),
            },
        )

        CfnOutput(
            self,
            "DeployRoleArn",
            value=role.role_arn,
            description="Set this as the repository variable AWS_DEPLOY_ROLE_ARN.",
        )

    def _bootstrap_role_arn(self, qualifier: str, kind: str) -> str:
        # The bootstrap's names are fixed: cdk-<qualifier>-<kind>-role-<account>-<region>. The
        # region is always us-east-2 (D39), so the partition is always `aws`.
        return (
            f"arn:aws:iam::{self.account}:role/cdk-{qualifier}-{kind}-role-{self.account}-{REGION}"
        )
