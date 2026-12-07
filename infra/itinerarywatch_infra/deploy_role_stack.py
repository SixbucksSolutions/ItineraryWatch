"""The stack holding GitHub's OIDC provider and the role a deploy assumes (D43, D44)."""

from typing import TYPE_CHECKING

from aws_cdk import CfnOutput, Duration, Environment, IStackSynthesizer, Stack
from aws_cdk import aws_iam as iam

from itinerarywatch_infra.config import (
    GITHUB_OIDC_AUDIENCE,
    GITHUB_OIDC_HOST,
    NAME_PREFIX,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
    DeployRoleConfig,
)

if TYPE_CHECKING:
    from constructs import Construct

_OIDC_HOST = GITHUB_OIDC_HOST
_OIDC_AUDIENCE = GITHUB_OIDC_AUDIENCE

# The roles `cdk bootstrap` creates, which `cdk deploy` assumes. The deploy role gets these three
# and nothing else: the bootstrap's own deploy role holds the permissions to change resources.
# The lookup role is left out: it holds ReadOnlyAccess across the shared account (D46), and the app
# makes no context lookup. An app that adds one, such as a `from_lookup`, needs it back, with
# Terry's word.
_BOOTSTRAP_ROLE_KINDS = ("deploy", "file-publishing", "image-publishing")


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
        synthesizer: IStackSynthesizer,
        config: DeployRoleConfig,
    ) -> None:
        """Create the stack in `env`, for the repository and branch in `config`."""
        super().__init__(
            scope,
            construct_id,
            env=env,
            synthesizer=synthesizer,
            tags={PROJECT_TAG_KEY: PROJECT_TAG_VALUE},
        )

        if not config.oidc_provider_exists:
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
            # An account holds one provider per URL, so an account that already has GitHub's,
            # such as one shared with another project (D46), names it here instead of creating a
            # second. Its ARN is fixed by the URL, so no account id is written down, and the trust
            # policy's principal is then that provider.
            provider_arn = f"arn:aws:iam::{self.account}:oidc-provider/{_OIDC_HOST}"

        role = iam.Role(
            self,
            "DeployRole",
            role_name=f"{NAME_PREFIX}-github-deploy",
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
                            # No sts:TagSession: the CDK CLI passes session tags only when
                            # the synthesizer sets them, and this app's synthesizer sets none.
                            actions=["sts:AssumeRole"],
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
        # The bootstrap's names are fixed: cdk-<qualifier>-<kind>-role-<account>-<region>, in the
        # instance's region. The partition is `aws`, as every policy here and in `policies/` has it.
        return (
            f"arn:aws:iam::{self.account}:role/cdk-{qualifier}-{kind}-role-{self.account}"
            f"-{self.region}"
        )
