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
# GitHub's own numeric ids of that repository's owner and of the repository, which its immutable
# OIDC subject carries (`gh api repos/<owner>/<name>/actions/oidc/customization/sub` prints them in
# `sub_claim_prefix`). They are public ids, not secrets.
DEFAULT_GITHUB_OWNER_ID = "45902113"
DEFAULT_GITHUB_REPOSITORY_ID = "1476226327"

# GitHub's OIDC provider, which the deploy-role stack holds (D43) and the application stack's probe
# role trusts through a reference (D51), and the audience every trust policy requires.
GITHUB_OIDC_HOST = "token.actions.githubusercontent.com"
GITHUB_OIDC_AUDIENCE = "sts.amazonaws.com"

# The probe (E0.2-T04-S01): its function, which `probe-run.yml` invokes by this name, and the role
# that workflow assumes, which MAY invoke that function and nothing else (D51).
PROBE_FUNCTION_NAME = f"{NAME_PREFIX}-probe"
PROBE_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-probe-execution"
PROBE_INVOKER_ROLE_NAME = f"{NAME_PREFIX}-github-probe"

# The tables (E0.4-T01-S03, D37, D66), whose item layout is in docs/history-table.md. The data
# table holds the history, which MUST NOT be discarded (D10); the rehearsal's has the same layout
# and MAY be destroyed with the stack. Both are keyed by two strings and have no index.
DATA_TABLE_NAME = f"{NAME_PREFIX}-data"
REHEARSAL_TABLE_NAME = f"{NAME_PREFIX}-rehearsal"
TABLE_PARTITION_KEY = "pk"
TABLE_SORT_KEY = "sk"

CONTEXT_GITHUB_REPOSITORY = "githubRepository"
CONTEXT_GITHUB_BRANCH = "githubBranch"
CONTEXT_GITHUB_OWNER_ID = "githubOwnerId"
CONTEXT_GITHUB_REPOSITORY_ID = "githubRepositoryId"
# CDK's own key: the stack synthesizer and `cdk bootstrap` both read it.
CONTEXT_BOOTSTRAP_QUALIFIER = "@aws-cdk/core:bootstrapQualifier"
# CDK's own key too: each stack applies the boundary it names to every IAM role in it.
CONTEXT_PERMISSIONS_BOUNDARY = "@aws-cdk/core:permissionsBoundary"
CONTEXT_OIDC_PROVIDER_EXISTS = "githubOidcProviderExists"

_REPOSITORY_PATTERN = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
_BRANCH_PATTERN = re.compile(r"[A-Za-z0-9_./-]+")
_ID_PATTERN = re.compile(r"[1-9][0-9]{0,19}")
_QUALIFIER_PATTERN = re.compile(r"[A-Za-z0-9]{1,10}")


@dataclass(frozen=True)
class DeployRoleConfig:
    """What the deploy-role stack needs to know about an instance."""

    github_repository: str
    github_owner_id: str
    github_repository_id: str
    github_branch: str
    bootstrap_qualifier: str
    oidc_provider_exists: bool

    @property
    def github_subject(self) -> str:
        """The `sub` claim GitHub gives a workflow run on the configured branch.

        It is GitHub's immutable subject, which the repository MUST have switched on: each of the
        owner and the repository is named with its numeric id after an `@`, so that a repository
        deleted and created again under the same name, which gets a new id, cannot match it.
        """
        owner, name = self.github_repository.split("/")
        return (
            f"repo:{owner}@{self.github_owner_id}/{name}@{self.github_repository_id}"
            f":ref:refs/heads/{self.github_branch}"
        )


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


def _context_id(scope: Construct, key: str, default: str) -> str:
    # `-c key=value` gives a string, and cdk.json MAY give a JSON number.
    value = scope.node.try_get_context(key)
    if value is None:
        return default
    if isinstance(value, str):
        return value
    if isinstance(value, int) and not isinstance(value, bool):
        return str(value)
    message = f"Context value {key} is not valid: {value!r}; it MUST be a number."
    raise ValueError(message)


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
        github_owner_id=_checked(
            CONTEXT_GITHUB_OWNER_ID,
            _context_id(scope, CONTEXT_GITHUB_OWNER_ID, DEFAULT_GITHUB_OWNER_ID),
            _ID_PATTERN,
        ),
        github_repository_id=_checked(
            CONTEXT_GITHUB_REPOSITORY_ID,
            _context_id(scope, CONTEXT_GITHUB_REPOSITORY_ID, DEFAULT_GITHUB_REPOSITORY_ID),
            _ID_PATTERN,
        ),
        github_branch=_checked(
            CONTEXT_GITHUB_BRANCH,
            _context_text(scope, CONTEXT_GITHUB_BRANCH, DEFAULT_GITHUB_BRANCH),
            _BRANCH_PATTERN,
        ),
        bootstrap_qualifier=bootstrap_qualifier(scope),
        oidc_provider_exists=_context_flag(scope, CONTEXT_OIDC_PROVIDER_EXISTS),
    )
