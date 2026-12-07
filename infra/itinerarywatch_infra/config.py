"""Settings an instance's owner MAY change, read from CDK context (D3)."""

import json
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

# The checker (E0.4-T03-S01): its function and its execution role. Since E0.7-T04-S01 it is the
# checks queue's consumer, one message a search (D104), and has no schedule of its own.
CHECKER_FUNCTION_NAME = f"{NAME_PREFIX}-checker"
CHECKER_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-checker-execution"
# The checks queue (E0.7-T04-S01, D104): a FIFO queue the dispatcher and the API send one message a
# search to, grouped by cruise line, and its dead-letter queue, which a message that failed its one
# receive moves to. SQS requires a FIFO queue's name to end in `.fifo`, and its dead-letter queue to
# be FIFO too.
CHECKS_QUEUE_NAME = f"{NAME_PREFIX}-checks.fifo"
CHECKS_DEAD_LETTER_QUEUE_NAME = f"{NAME_PREFIX}-checks-dlq.fifo"
# The dispatcher (E0.7-T04-S01): its function, its execution role, and its one daily schedule with
# a role of its own, which MAY invoke the dispatcher and nothing else.
DISPATCHER_FUNCTION_NAME = f"{NAME_PREFIX}-dispatcher"
DISPATCHER_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-dispatcher-execution"
DISPATCHER_SCHEDULE_NAME = f"{NAME_PREFIX}-dispatcher-daily"
DISPATCHER_SCHEDULE_ROLE_NAME = f"{NAME_PREFIX}-dispatcher-schedule"
# The rehearsal and the history function (E0.4-T03-S02), each with its own execution role, and the
# role `rehearsal-run.yml`, `history-show.yml`, `check-run.yml`, `summary-run.yml` and
# `deploy.yml`'s `sailing-ids` job assume, which MAY invoke the checker, the rehearsal, the history
# function, the notifier and the sailing ids' backfill and nothing else (D50, D51, D66,
# E0.6-T03-S01, D143).
REHEARSAL_FUNCTION_NAME = f"{NAME_PREFIX}-rehearsal"
REHEARSAL_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-rehearsal-execution"
HISTORY_FUNCTION_NAME = f"{NAME_PREFIX}-history"
HISTORY_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-history-execution"
HISTORY_INVOKER_ROLE_NAME = f"{NAME_PREFIX}-github-history"
# The sailing ids' backfill (E0.8-T06-S01, D143, 4): its function, which gives every sailing in the
# data table its id, and its own execution role. `deploy.yml`'s `sailing-ids` job invokes it after
# each deploy through the history invoker's role.
SAILING_IDS_FUNCTION_NAME = f"{NAME_PREFIX}-sailing-ids"
SAILING_IDS_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-sailing-ids-execution"
# The variable every function that reads the table is told its name by, which
# `crates/checker-lambda` reads for the checker, the dispatcher, the notifier and the history
# function alike.
CHECKER_TABLE_VARIABLE = "ITINERARYWATCH_TABLE"
# The checker's second variable, which `crates/checker-lambda` reads: the notifier's function name,
# which the check that finds the day done invokes (D112). It MUST be the name, not the ARN.
CHECKER_NOTIFIER_VARIABLE = "ITINERARYWATCH_NOTIFIER"
# The dispatcher's second variable, which `crates/dispatcher-lambda` reads: the checks queue's URL.
DISPATCHER_QUEUE_VARIABLE = "ITINERARYWATCH_QUEUE_URL"
# The checker's third variable, the same queue's URL, through which a failed invocation sets its
# message's visibility to 0 (D117), so that its line's FIFO group is free at once.
CHECKER_QUEUE_VARIABLE = DISPATCHER_QUEUE_VARIABLE
# The notifier (E0.6-T03-S01): its function, its execution role, and its one daily schedule with a
# role of its own, which MAY invoke the notifier and nothing else. Since E0.7-T04-S01 the schedule
# is the backstop (D104): the check that finds the day done starts the notifier, and the schedule
# runs it at `NOTIFIER_BACKSTOP_TIME` in case no check does.
NOTIFIER_FUNCTION_NAME = f"{NAME_PREFIX}-notifier"
NOTIFIER_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-notifier-execution"
NOTIFIER_SCHEDULE_NAME = f"{NAME_PREFIX}-notifier-daily"
NOTIFIER_SCHEDULE_ROLE_NAME = f"{NAME_PREFIX}-notifier-schedule"
# The notifier's third variable, which `crates/notifier-lambda` reads: the address every email is
# sent from (D100). Its value is the configured sender (`email_config`).
NOTIFIER_SENDER_VARIABLE = "ITINERARYWATCH_SENDER"
# The notifier's fourth variable (E0.8-T01-S03, E0.8-T03-S02): the web app's origin, under which
# each summary links every sailing to its history page (D120, 7; D124). Its value is the checked
# `webOrigin` (`api_config`), so that the links name the page the web app serves.
NOTIFIER_WEB_ORIGIN_VARIABLE = "ITINERARYWATCH_WEB_ORIGIN"
# SES's domain identity the stack creates, with Easy DKIM, and the sender, which MUST be an address
# at that domain (D3, D96). Terry's instance sends from `summaries@itinerarywatch.com`; a
# self-hoster sets both through context (`emailDomain`, `emailSender`).
DEFAULT_EMAIL_DOMAIN = "itinerarywatch.com"
DEFAULT_EMAIL_SENDER = "summaries@itinerarywatch.com"
# When the dispatcher queues the day's searches each day, as `HH:MM` in UTC (D66, D104). The
# context key keeps its name, `checkerScheduleTime`, from when it timed the checker's own schedules.
DEFAULT_CHECKER_SCHEDULE_TIME = "10:00"
# The notifier's backstop, 12:00 UTC (docs/epics/v0.7.md), in minutes after midnight UTC. It is not
# a setting: every check and the notifier's run MUST fall in one UTC day (D101), and noon leaves
# the dispatcher's morning and the checks well inside it.
NOTIFIER_BACKSTOP_MINUTES = 12 * 60
# The least time the dispatcher's run MUST leave before the backstop: one check's longest, the
# checker's 900-second timeout, so that each line's first search can be checked before the notifier
# decides the day (`checker_config`).
CHECKS_BEFORE_BACKSTOP_MINUTES = 15
# The minutes in a UTC day.
MINUTES_A_DAY = 24 * 60

# The API (E0.7-T04-S02, D104, D106, D115): its function, built from `crates/api-lambda`, its
# execution role, and the HTTP API in front of it, which has its own name too.
API_FUNCTION_NAME = f"{NAME_PREFIX}-api"
API_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-api-execution"
API_NAME = f"{NAME_PREFIX}-api"
# The API's warming schedule (E0.8-T02-S03, D129, #74), which invokes the API function every 3
# minutes so that one execution environment stays warm, and the role of its own it invokes with,
# which MAY invoke the API function and nothing else.
API_WARMING_SCHEDULE_NAME = f"{NAME_PREFIX}-api-warming"
API_WARMING_SCHEDULE_ROLE_NAME = f"{NAME_PREFIX}-api-warming-schedule"
# The API function's variables, which `crates/api-lambda` reads (`src/config.rs`): the table's is
# the checker's, and the queue's the dispatcher's (`dispatcher_lambda::QUEUE_VARIABLE`).
API_ISSUER_VARIABLE = "ITINERARYWATCH_CLERK_ISSUER"
API_PUBLIC_KEY_VARIABLE = "ITINERARYWATCH_CLERK_PUBLIC_KEY"
API_AUTHORIZED_PARTIES_VARIABLE = "ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES"
API_QUEUE_VARIABLE = "ITINERARYWATCH_QUEUE_URL"
# The API's custom domain (D105, D115). Its ACM certificate is the owner's, made before the deploy
# and imported by its id (`apiCertificateId`), which has no default: with none, the API is made
# with no custom domain, and is unreachable, since its default endpoint is off.
DEFAULT_API_DOMAIN = "api.itinerarywatch.com"
# Clerk's production instance for Terry's (D114). These are configuration, not secrets (D3, D106):
# the issuer and the PEM public key, which MUST reach the function with its newlines (D111),
# exactly as D114 and `fixtures/clerk/public-key.pem` hold it. The function holds no publishable
# key since E0.8-T04-S01 (D139): only the demo page read it. The authorized parties default to the
# web app's origin alone, `webOrigin`: the API serves no page since E0.8-T04-S01 removed v0.7's
# demo page (D106, D120 9, D139), so no page of its own asks Clerk for a token.
DEFAULT_CLERK_ISSUER = "https://clerk.itinerarywatch.com"
# The web app's origin (D40, E0.8-T01-S01): the one origin API Gateway's CORS allows, and the
# authorized parties' default. `web/instance.json` names the API's origin from the other side.
DEFAULT_WEB_ORIGIN = "https://itinerarywatch.com"
DEFAULT_CLERK_PUBLIC_KEY = (
    "-----BEGIN PUBLIC KEY-----\n"
    "MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEA2kyq6lXQeWjHxPc4j8RR\n"
    "auIsurTpJkWiCAIfoQKdce/ypf1riBoftEQXr6Tj+BkIbMp8YEoHIYJ3DZ+oEjV0\n"
    "NtKu1L5Uv3xsXTicOadSkvE4FO/mTMWNqt/+UZpt/hkkfxFxf/YS8paDdvQCskJu\n"
    "OAnVJl+9sD8v8KQ8WN/mcn1SwhZD9uI9dXwdHJPPnxv3bMvdayFLOxsWS+xCottK\n"
    "eU+aoCp0l7rLLPwslEoFrm6prUFiuxi9AWvRrECu0pvzSSPEkn0s4CLSKID/Yt70\n"
    "jzUJ+xZxtwcG5elU1OhgviVdT3eBQSbQmmVGUovxkdk1dSHTUN/V/pCuywmheTBr\n"
    "cs3s9KoD1gcSJazNuLNlb4bKnGMxTe9akurNKUxbHDgcIPXwz2O8bY71KZrkYz8N\n"
    "hZ2T8e3k0u++pBdSNnDnmCMqqQ/FyxOQeoLm3mDKPXBQY3AXmvMs4pA6oEJPNzf/\n"
    "ezZ9kxWdc4/btPE7mvNHKPd5sMyo3yeRTOswdiWvhxQBAgMBAAE=\n"
    "-----END PUBLIC KEY-----\n"
)

CONTEXT_GITHUB_REPOSITORY = "githubRepository"
CONTEXT_GITHUB_BRANCH = "githubBranch"
CONTEXT_GITHUB_OWNER_ID = "githubOwnerId"
CONTEXT_GITHUB_REPOSITORY_ID = "githubRepositoryId"
# CDK's own key: the stack synthesizer and `cdk bootstrap` both read it.
CONTEXT_BOOTSTRAP_QUALIFIER = "@aws-cdk/core:bootstrapQualifier"
# CDK's own key too: each stack applies the boundary it names to every IAM role in it.
CONTEXT_PERMISSIONS_BOUNDARY = "@aws-cdk/core:permissionsBoundary"
CONTEXT_OIDC_PROVIDER_EXISTS = "githubOidcProviderExists"
CONTEXT_CHECKER_SCHEDULE_TIME = "checkerScheduleTime"
CONTEXT_EMAIL_DOMAIN = "emailDomain"
CONTEXT_EMAIL_SENDER = "emailSender"
CONTEXT_API_DOMAIN = "apiDomainName"
CONTEXT_API_CERTIFICATE_ID = "apiCertificateId"
CONTEXT_CLERK_ISSUER = "clerkIssuer"
CONTEXT_CLERK_PUBLIC_KEY = "clerkPublicKey"
CONTEXT_CLERK_AUTHORIZED_PARTIES = "clerkAuthorizedParties"
CONTEXT_WEB_ORIGIN = "webOrigin"

_REPOSITORY_PATTERN = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
_BRANCH_PATTERN = re.compile(r"[A-Za-z0-9_./-]+")
_ID_PATTERN = re.compile(r"[1-9][0-9]{0,19}")
_QUALIFIER_PATTERN = re.compile(r"[A-Za-z0-9]{1,10}")
_SCHEDULE_TIME_PATTERN = re.compile(r"(?P<hour>[01][0-9]|2[0-3]):(?P<minute>[0-5][0-9])")
# A domain name in lowercase: two or more labels of `a-z`, `0-9` and inner hyphens, each 1 to 63
# characters, the last one starting with a letter, 253 characters at most in all (RFC 1123).
_DOMAIN_LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
_DOMAIN_PATTERN = re.compile(rf"(?:{_DOMAIN_LABEL}\.)+[a-z](?:[a-z0-9-]{{0,61}}[a-z0-9])?")
_DOMAIN_MAX_LENGTH = 253
# A sender's local part: the plain characters a mailbox name is made of, with dots only between
# them. It is narrower than RFC 5322 allows, which a sender the owner picks never needs.
_LOCAL_PART_PATTERN = re.compile(r"[a-z0-9_+-]+(?:\.[a-z0-9_+-]+)*")
_LOCAL_PART_MAX_LENGTH = 64
# An ACM certificate's id, the UUID after `certificate/` in its ARN, in lowercase (D115).
_CERTIFICATE_ID_PATTERN = re.compile(
    r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
)
# An origin as `crates/api-lambda` accepts one (`is_origin`), and a little stricter, by the labels'
# 63 characters: `https://` and a host in lowercase, with no path, port or trailing slash. The
# host is at most `_DOMAIN_MAX_LENGTH` characters, which `_is_origin` checks, as the function does.
_ORIGIN_PATTERN = re.compile(rf"https://{_DOMAIN_LABEL}(?:\.{_DOMAIN_LABEL})*")
_ORIGIN_SCHEME = "https://"
# The web app's origin, stricter still, since the notifier reads it too (D124, 2 and 3): `https://`
# and a lowercase domain name of two or more labels, the last starting with a letter, so that no IP
# address, no single label, no non-ASCII host, no whitespace, no port, path, query, fragment or
# trailing slash passes. It refuses everything `summary::WebOrigin::parse` refuses, and more.
_WEB_ORIGIN_PATTERN = re.compile(rf"https://(?P<host>{_DOMAIN_PATTERN.pattern})")
# An SPKI public key in PEM, as Clerk gives it: its label, base64 lines of at most 64
# characters, each ended by a newline, and the closing label with its newline.
_PUBLIC_KEY_PATTERN = re.compile(
    r"-----BEGIN PUBLIC KEY-----\n(?:[A-Za-z0-9+/=]{1,64}\n)+-----END PUBLIC KEY-----\n"
)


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


@dataclass(frozen=True)
class CheckerConfig:
    """When the dispatcher queues the day's searches, and when the notifier's backstop runs."""

    schedule_hour: int
    schedule_minute: int

    @property
    def dispatcher_minutes(self) -> int:
        """Return the minutes after midnight UTC of the dispatcher's daily schedule."""
        return self.schedule_hour * 60 + self.schedule_minute

    @property
    def dispatcher_expression(self) -> str:
        """Return EventBridge Scheduler's cron expression for the dispatcher, once a day.

        Its fields are minutes, hours, day of month, month, day of week and year; the schedule's
        time zone, UTC, is set beside it.
        """
        return daily_cron(self.dispatcher_minutes)

    @property
    def notifier_minutes(self) -> int:
        """Return the minutes after midnight UTC of the notifier's backstop, 12:00 (D104).

        It is in the same UTC day as the dispatcher's run (`checker_config`), since the notifier
        decides the UTC day its clock reads, and would otherwise decide a day before its checks.
        """
        return NOTIFIER_BACKSTOP_MINUTES

    @property
    def notifier_expression(self) -> str:
        """Return EventBridge Scheduler's cron expression for the notifier's backstop."""
        return daily_cron(self.notifier_minutes)


@dataclass(frozen=True)
class ApiConfig:
    """The API's domain, its certificate, if any, Clerk's settings and the web app's origin.

    D106, D114, D115, and E0.8-T01-S01 for the web origin.
    """

    domain: str
    certificate_id: str | None
    issuer: str
    public_key: str
    authorized_parties: tuple[str, ...]
    web_origin: str


@dataclass(frozen=True)
class EmailConfig:
    """SES's domain identity the stack creates, and the address every email is sent from."""

    domain: str
    sender: str


def daily_cron(minutes: int) -> str:
    """Return EventBridge Scheduler's cron expression for `minutes` after midnight, once a day."""
    hour, minute = divmod(minutes, 60)
    return f"cron({minute} {hour} * * ? *)"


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


def _invalid(key: str, why: str) -> ValueError:
    return ValueError(f"Context value {key} is not valid: {why}")


def checker_config(scope: Construct) -> CheckerConfig:
    """Read and check the dispatcher's schedule time from the app's context.

    Synthesis stops on a time that is not `HH:MM`, or one that leaves less than
    `CHECKS_BEFORE_BACKSTOP_MINUTES` before the notifier's backstop at 12:00 UTC (D101, D104):
    every check and the notifier's run MUST fall in one UTC day, and the checks MUST have time to
    run before the backstop decides the day. The searches are the watches', read each day by the
    dispatcher, and are no setting (D104).
    """
    time = _context_text(scope, CONTEXT_CHECKER_SCHEDULE_TIME, DEFAULT_CHECKER_SCHEDULE_TIME)
    match = _SCHEDULE_TIME_PATTERN.fullmatch(time)
    if match is None:
        raise _invalid(
            CONTEXT_CHECKER_SCHEDULE_TIME, f"{time!r} is not HH:MM, from 00:00 to 23:59."
        )
    config = CheckerConfig(schedule_hour=int(match["hour"]), schedule_minute=int(match["minute"]))
    if config.dispatcher_minutes + CHECKS_BEFORE_BACKSTOP_MINUTES > config.notifier_minutes:
        latest = config.notifier_minutes - CHECKS_BEFORE_BACKSTOP_MINUTES
        backstop = config.notifier_minutes
        why = (
            f"{time!r} leaves the day's checks less than {CHECKS_BEFORE_BACKSTOP_MINUTES} minutes"
            f" before the notifier's backstop at {backstop // 60:02}:{backstop % 60:02} UTC, or"
            " puts them after it; it MUST be"
            f" {latest // 60:02}:{latest % 60:02} or earlier."
        )
        raise _invalid(CONTEXT_CHECKER_SCHEDULE_TIME, why)
    return config


def email_config(scope: Construct) -> EmailConfig:
    """Read and check SES's domain and the sender from the app's context (D3, D96).

    Synthesis stops on a domain that is not a lowercase domain name of two or more labels, a sender
    that is not a plain lowercase address, or a sender at any domain but the identity's: SES
    sends from an address only through a verified identity, and the stack creates and the
    notifier's role allows this one alone.
    """
    domain = _context_text(scope, CONTEXT_EMAIL_DOMAIN, DEFAULT_EMAIL_DOMAIN)
    if len(domain) > _DOMAIN_MAX_LENGTH or _DOMAIN_PATTERN.fullmatch(domain) is None:
        why = f"{domain!r} is not a lowercase domain name of two or more labels."
        raise _invalid(CONTEXT_EMAIL_DOMAIN, why)
    sender = _context_text(scope, CONTEXT_EMAIL_SENDER, DEFAULT_EMAIL_SENDER)
    local, at, sender_domain = sender.rpartition("@")
    if (
        not at
        or len(local) > _LOCAL_PART_MAX_LENGTH
        or _LOCAL_PART_PATTERN.fullmatch(local) is None
    ):
        why = f"{sender!r} is not a plain lowercase email address, such as summaries@{domain}."
        raise _invalid(CONTEXT_EMAIL_SENDER, why)
    if sender_domain != domain:
        why = (
            f"{sender!r} is not at {domain}, the SES identity's domain ({CONTEXT_EMAIL_DOMAIN});"
            " the sender MUST be an address at that domain."
        )
        raise _invalid(CONTEXT_EMAIL_SENDER, why)
    return EmailConfig(domain=domain, sender=sender)


def _is_origin(text: str) -> bool:
    # The function's `is_origin`: the pattern, and a host of at most 253 characters.
    host_length = len(text) - len(_ORIGIN_SCHEME)
    return host_length <= _DOMAIN_MAX_LENGTH and _ORIGIN_PATTERN.fullmatch(text) is not None


def _context_origins(scope: Construct, default: list[str]) -> list[str]:
    # cdk.json MAY give a JSON list; `-c clerkAuthorizedParties='[...]'` gives a string holding one.
    value = scope.node.try_get_context(CONTEXT_CLERK_AUTHORIZED_PARTIES)
    if value is None:
        return default
    if isinstance(value, str):
        try:
            value = json.loads(value)
        except json.JSONDecodeError:
            raise _invalid(CONTEXT_CLERK_AUTHORIZED_PARTIES, "it is not a JSON list.") from None
    if not isinstance(value, list) or not all(isinstance(origin, str) for origin in value):
        raise _invalid(CONTEXT_CLERK_AUTHORIZED_PARTIES, "it MUST be a list of origins.")
    return value


def api_config(scope: Construct) -> ApiConfig:
    """Read and check the API's domain, its certificate's id and Clerk's settings from context.

    Synthesis stops on a domain that is not a lowercase domain name, a certificate id that is
    not a lowercase UUID (D115), an issuer or an authorized party that is not `https://` and a
    lowercase host, a web origin that is not `https://` and a lowercase domain name of two or more
    labels, which the notifier reads too (D124), an empty list of parties, or a public key that is
    not an SPKI PEM key with its newlines (D111), so that a deploy never carries a configuration
    the function refuses. An issuer or a party counts only with a host of 253 characters at most,
    as in the function. With no `apiCertificateId`, the certificate is None, and the API has no
    custom domain. With no `clerkAuthorizedParties`, the parties are the web origin alone
    (E0.8-T04-S01, D139): the API's own origin is no longer one, since the API serves no page. A
    list that is not a JSON list of origins, or is empty, still stops synthesis, as the function
    refuses the same.
    """
    domain = _context_text(scope, CONTEXT_API_DOMAIN, DEFAULT_API_DOMAIN)
    if len(domain) > _DOMAIN_MAX_LENGTH or _DOMAIN_PATTERN.fullmatch(domain) is None:
        why = f"{domain!r} is not a lowercase domain name of two or more labels."
        raise _invalid(CONTEXT_API_DOMAIN, why)
    certificate_id = scope.node.try_get_context(CONTEXT_API_CERTIFICATE_ID)
    if certificate_id is not None and (
        not isinstance(certificate_id, str)
        or _CERTIFICATE_ID_PATTERN.fullmatch(certificate_id) is None
    ):
        why = (
            "it MUST be the certificate's id alone, the UUID after `certificate/` in its ARN, in"
            " lowercase; never the ARN, which holds the account id (D92)."
        )
        raise _invalid(CONTEXT_API_CERTIFICATE_ID, why)
    issuer = _context_text(scope, CONTEXT_CLERK_ISSUER, DEFAULT_CLERK_ISSUER)
    if not _is_origin(issuer):
        why = (
            f"{issuer!r} is not `https://` and a lowercase host of 253 characters at most,"
            " with no path or port."
        )
        raise _invalid(CONTEXT_CLERK_ISSUER, why)
    web_origin = _context_text(scope, CONTEXT_WEB_ORIGIN, DEFAULT_WEB_ORIGIN)
    web_match = _WEB_ORIGIN_PATTERN.fullmatch(web_origin)
    if web_match is None or len(web_match["host"]) > _DOMAIN_MAX_LENGTH:
        why = (
            f"{web_origin!r} is not `https://` and a lowercase domain name of two or more labels,"
            " with no port, path, query, fragment or trailing slash."
        )
        raise _invalid(CONTEXT_WEB_ORIGIN, why)
    parties = _context_origins(scope, [web_origin])
    if not parties:
        raise _invalid(CONTEXT_CLERK_AUTHORIZED_PARTIES, "it lists no origin.")
    for party in parties:
        if not _is_origin(party):
            why = (
                f"{party!r} is not `https://` and a lowercase host of 253 characters at most,"
                " with no path or port."
            )
            raise _invalid(CONTEXT_CLERK_AUTHORIZED_PARTIES, why)
    public_key = _context_text(scope, CONTEXT_CLERK_PUBLIC_KEY, DEFAULT_CLERK_PUBLIC_KEY)
    if _PUBLIC_KEY_PATTERN.fullmatch(public_key) is None:
        why = (
            "it is not a PEM public key, `-----BEGIN PUBLIC KEY-----`, its base64 lines and"
            " `-----END PUBLIC KEY-----`, each line ended by a newline."
        )
        raise _invalid(CONTEXT_CLERK_PUBLIC_KEY, why)
    return ApiConfig(
        domain=domain,
        certificate_id=certificate_id,
        issuer=issuer,
        public_key=public_key,
        authorized_parties=tuple(parties),
        web_origin=web_origin,
    )
