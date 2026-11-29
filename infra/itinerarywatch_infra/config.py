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

# ItineraryWatch's own bootstrap qualifier, so that its bootstrap roles and assets bucket never
# mix with anything else in a shared account (D46). `cdk bootstrap` MUST be given the same one.
DEFAULT_BOOTSTRAP_QUALIFIER = "itinwatch"

# The tag every resource carries, and the prefix of every name that is set (D46).
PROJECT_TAG_KEY = "project"
PROJECT_TAG_VALUE = "itinerarywatch"
NAME_PREFIX = "itinerarywatch"

# The two customer-managed policies Terry creates before `cdk bootstrap` (D47), whose documents are
# in `policies/`. Every role the app makes carries the boundary; the bootstrap's CloudFormation
# execution role holds the execution policy, and MAY create a role only with the boundary on it.
PERMISSIONS_BOUNDARY_NAME = f"{NAME_PREFIX}-boundary"
CFN_EXEC_POLICY_NAME = f"{NAME_PREFIX}-cfn-exec"
# The execution policy's second half: IAM refuses a managed policy over 6,144 characters.
CFN_EXEC_2_POLICY_NAME = f"{NAME_PREFIX}-cfn-exec-2"

# Terry's own instance; a self-hoster changes these through context (`-c key=value`).
DEFAULT_GITHUB_REPOSITORY = "SixbucksSolutions/ItineraryWatch"
DEFAULT_GITHUB_BRANCH = "main"

CONTEXT_GITHUB_REPOSITORY = "githubRepository"
CONTEXT_GITHUB_BRANCH = "githubBranch"
# CDK's own key: the stack synthesizer and `cdk bootstrap` both read it.
CONTEXT_BOOTSTRAP_QUALIFIER = "@aws-cdk/core:bootstrapQualifier"
# CDK's own key too: each stack applies the boundary it names to every IAM role in it.
CONTEXT_PERMISSIONS_BOUNDARY = "@aws-cdk/core:permissionsBoundary"
CONTEXT_OIDC_PROVIDER_EXISTS = "githubOidcProviderExists"

_REPOSITORY_PATTERN = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
_BRANCH_PATTERN = re.compile(r"[A-Za-z0-9_./-]+")
_QUALIFIER_PATTERN = re.compile(r"[A-Za-z0-9]{1,10}")


@dataclass(frozen=True)
class DeployRoleConfig:
    """What the deploy-role stack needs to know about an instance."""

    github_repository: str
    github_branch: str
    bootstrap_qualifier: str
    oidc_provider_exists: bool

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


def _context_flag(scope: Construct, key: str) -> bool:
    # cdk.json gives a JSON boolean; `-c key=value` on the command line gives a string.
    value = scope.node.try_get_context(key)
    if value is None or value is False or value == "false":
        return False
    if value is True or value == "true":
        return True
    message = f"Context value {key} is not valid: {value!r}; it MUST be true or false."
    raise ValueError(message)


def _checked(key: str, value: str, pattern: re.Pattern[str]) -> str:
    # The trust policy matches with StringEquals, so a wildcard would only match itself, but a
    # value that is not a plain name is a mistake worth stopping at synthesis.
    if pattern.fullmatch(value) is None:
        message = f"Context value {key} is not valid: {value!r}."
        raise ValueError(message)
    return value


def bootstrap_qualifier(scope: Construct) -> str:
    """Read the bootstrap qualifier, which every stack's synthesizer and the deploy role use."""
    return _checked(
        CONTEXT_BOOTSTRAP_QUALIFIER,
        _context_text(scope, CONTEXT_BOOTSTRAP_QUALIFIER, DEFAULT_BOOTSTRAP_QUALIFIER),
        _QUALIFIER_PATTERN,
    )


def deploy_role_config(scope: Construct) -> DeployRoleConfig:
    """Read the deploy-role stack's settings from the app's context."""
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
        bootstrap_qualifier=bootstrap_qualifier(scope),
        oidc_provider_exists=_context_flag(scope, CONTEXT_OIDC_PROVIDER_EXISTS),
    )
