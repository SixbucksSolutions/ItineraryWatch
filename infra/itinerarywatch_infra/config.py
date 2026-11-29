"""Settings an instance's owner MAY change, read from CDK context (D3)."""

import os
import re
from dataclasses import dataclass
from typing import TYPE_CHECKING

from aws_cdk import Environment

if TYPE_CHECKING:
    from constructs import Construct

# Every AWS resource of an ItineraryWatch instance lives in this region (D39).
REGION = "us-east-2"

# The qualifier `cdk bootstrap` uses unless it is told another one.
DEFAULT_BOOTSTRAP_QUALIFIER = "hnb659fds"

# Terry's own instance; a self-hoster changes these through context (`-c key=value`).
DEFAULT_GITHUB_REPOSITORY = "SixbucksSolutions/ItineraryWatch"
DEFAULT_GITHUB_BRANCH = "main"

CONTEXT_GITHUB_REPOSITORY = "githubRepository"
CONTEXT_GITHUB_BRANCH = "githubBranch"
CONTEXT_BOOTSTRAP_QUALIFIER = "bootstrapQualifier"
CONTEXT_OIDC_PROVIDER_ARN = "githubOidcProviderArn"

_REPOSITORY_PATTERN = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
_BRANCH_PATTERN = re.compile(r"[A-Za-z0-9_./-]+")
_QUALIFIER_PATTERN = re.compile(r"[A-Za-z0-9]{1,10}")


@dataclass(frozen=True)
class DeployRoleConfig:
    """What the deploy-role stack needs to know about an instance."""

    github_repository: str
    github_branch: str
    bootstrap_qualifier: str
    existing_oidc_provider_arn: str | None

    @property
    def github_subject(self) -> str:
        """The `sub` claim GitHub gives a workflow run on the configured branch."""
        return f"repo:{self.github_repository}:ref:refs/heads/{self.github_branch}"


def environment() -> Environment:
    """Return the environment of every stack: the region is fixed, the account is not.

    The account comes from `CDK_DEFAULT_ACCOUNT`, which the CDK CLI sets from the caller's
    credentials at deploy time. Synthesis needs no credential: with no account set, the
    templates use CloudFormation's own account pseudo parameter.
    """
    return Environment(account=os.environ.get("CDK_DEFAULT_ACCOUNT") or None, region=REGION)


def _context_text(scope: Construct, key: str, default: str) -> str:
    value = scope.node.try_get_context(key)
    if value is None:
        return default
    if not isinstance(value, str):
        message = f"Context value {key} MUST be a string."
        raise TypeError(message)
    return value


def _checked(key: str, value: str, pattern: re.Pattern[str]) -> str:
    # The trust policy matches with StringEquals, so a wildcard would only match itself, but a
    # value that is not a plain name is a mistake worth stopping at synthesis.
    if pattern.fullmatch(value) is None:
        message = f"Context value {key} is not valid: {value!r}."
        raise ValueError(message)
    return value


def deploy_role_config(scope: Construct) -> DeployRoleConfig:
    """Read the deploy-role stack's settings from the app's context."""
    provider_arn = scope.node.try_get_context(CONTEXT_OIDC_PROVIDER_ARN)
    if provider_arn is not None and not isinstance(provider_arn, str):
        message = f"Context value {CONTEXT_OIDC_PROVIDER_ARN} MUST be a string."
        raise TypeError(message)
    return DeployRoleConfig(
        github_repository=_checked(
            CONTEXT_GITHUB_REPOSITORY,
            _context_text(scope, CONTEXT_GITHUB_REPOSITORY, DEFAULT_GITHUB_REPOSITORY),
            _REPOSITORY_PATTERN,
        ),
        github_branch=_checked(
            CONTEXT_GITHUB_BRANCH,
            _context_text(scope, CONTEXT_GITHUB_BRANCH, DEFAULT_GITHUB_BRANCH),
            _BRANCH_PATTERN,
        ),
        bootstrap_qualifier=_checked(
            CONTEXT_BOOTSTRAP_QUALIFIER,
            _context_text(scope, CONTEXT_BOOTSTRAP_QUALIFIER, DEFAULT_BOOTSTRAP_QUALIFIER),
            _QUALIFIER_PATTERN,
        ),
        existing_oidc_provider_arn=provider_arn or None,
    )
