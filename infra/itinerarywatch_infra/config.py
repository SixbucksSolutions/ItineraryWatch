"""An instance's settings: its values from `ITINERARYWATCH_INSTANCE` (D3, D147 6), and context.

RFC 2119 keywords; the capitals are load-bearing.

Every value that differs between instances and is not a secret comes from one JSON object, the
repository variable `ITINERARYWATCH_INSTANCE`, which the deploy puts in the CDK app's environment
under the same name. No value of any instance MAY be a default here: a missing or malformed value
stops synthesis, naming it. `instance.example.json`, at the repository's root, holds an example
with `example.com` values, which CI and the tests use.
"""

import base64
import binascii
import json
import os
import re
from dataclasses import dataclass
from typing import TYPE_CHECKING

from aws_cdk import Environment

if TYPE_CHECKING:
    from collections.abc import Mapping

    from constructs import Construct

# The environment variable the CDK app reads the instance's JSON from, named as the repository
# variable `deploy.yml` copies into it.
INSTANCE_VARIABLE = "ITINERARYWATCH_INSTANCE"

# The JSON's keys, each documented in infra/README.md ("The instance's values").
KEY_DOMAIN = "domain"
KEY_API_DOMAIN = "apiDomainName"
KEY_WEB_ORIGIN = "webOrigin"
KEY_CLERK_ISSUER = "clerkIssuer"
KEY_CLERK_PUBLIC_KEY = "clerkPublicKey"
KEY_CLERK_PUBLISHABLE_KEY = "clerkPublishableKey"
KEY_CLERK_FRONTEND_API_ORIGIN = "clerkFrontendApiOrigin"
KEY_EMAIL_DOMAIN = "emailDomain"
KEY_EMAIL_SENDER = "emailSender"
KEY_AWS_REGION = "awsRegion"
KEY_CHECKER_SCHEDULE_TIME = "checkerScheduleTime"
KEY_API_CERTIFICATE_ID = "apiCertificateId"
KEY_CLOUDFLARE_ZONE_ID = "cloudflareZoneId"
KEY_GITHUB_REPOSITORY = "githubRepository"
KEY_GITHUB_OWNER_ID = "githubOwnerId"
KEY_GITHUB_REPOSITORY_ID = "githubRepositoryId"
KEY_BOOTSTRAP_QUALIFIER = "bootstrapQualifier"
# The Worker's name, the one optional key (E0.10-T01-S03, D169): absent, it is
# `DEFAULT_WEB_WORKER_NAME`, so that an instance's variable written before the key existed, Terry's
# among them, needs no change. A present value MUST be a valid name, and `null` is refused: absence,
# not `null`, means the default. The CDK app does not use it; `web/` writes it into the Worker's
# configuration (`web/src/worker-config.ts`).
KEY_WEB_WORKER_NAME = "webWorkerName"
# The Worker's name when `webWorkerName` is absent: the name `web/wrangler.jsonc` holds.
DEFAULT_WEB_WORKER_NAME = "itinerarywatch-web"
# The 17 keys every instance MUST give (D150).
INSTANCE_KEYS = (
    KEY_DOMAIN,
    KEY_API_DOMAIN,
    KEY_WEB_ORIGIN,
    KEY_CLERK_ISSUER,
    KEY_CLERK_PUBLIC_KEY,
    KEY_CLERK_PUBLISHABLE_KEY,
    KEY_CLERK_FRONTEND_API_ORIGIN,
    KEY_EMAIL_DOMAIN,
    KEY_EMAIL_SENDER,
    KEY_AWS_REGION,
    KEY_CHECKER_SCHEDULE_TIME,
    KEY_API_CERTIFICATE_ID,
    KEY_CLOUDFLARE_ZONE_ID,
    KEY_GITHUB_REPOSITORY,
    KEY_GITHUB_OWNER_ID,
    KEY_GITHUB_REPOSITORY_ID,
    KEY_BOOTSTRAP_QUALIFIER,
)
# The keys an instance MAY leave out: `KEY_WEB_WORKER_NAME` alone, which `web/src/instance.ts`
# lists the same way.
OPTIONAL_INSTANCE_KEYS = (KEY_WEB_WORKER_NAME,)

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

# The branch every deploy runs from, which each role's trust names. It is not an instance's value:
# a fork deploys from its own `main` too. Context (`githubBranch`) MAY change it.
DEFAULT_GITHUB_BRANCH = "main"

# GitHub's OIDC provider, which the deploy-role stack holds (D43) and the application stack's
# history role trusts through a reference (D51), and the audience every trust policy requires.
GITHUB_OIDC_HOST = "token.actions.githubusercontent.com"
GITHUB_OIDC_AUDIENCE = "sts.amazonaws.com"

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
# role `rehearsal-run.yml`, `history-show.yml`, `check-run.yml` and `summary-run.yml` assume, which
# MAY invoke the checker, the rehearsal, the history function and the notifier and nothing else
# (D50, D51, D66, E0.6-T03-S01).
REHEARSAL_FUNCTION_NAME = f"{NAME_PREFIX}-rehearsal"
REHEARSAL_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-rehearsal-execution"
HISTORY_FUNCTION_NAME = f"{NAME_PREFIX}-history"
HISTORY_EXECUTION_ROLE_NAME = f"{NAME_PREFIX}-history-execution"
HISTORY_INVOKER_ROLE_NAME = f"{NAME_PREFIX}-github-history"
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
# at that domain (D3, D96): the instance's `emailDomain` and `emailSender`.
# The dispatcher's daily time, `HH:MM` in UTC (D66, D104), is the instance's `checkerScheduleTime`,
# which keeps its name from when it timed the checker's own schedules.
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
# The API's custom domain (D105, D115) is the instance's `apiDomainName`. Its ACM certificate is the
# owner's, made before the deploy and imported by its id, the instance's `apiCertificateId`: with
# `null` there, the API is made with no custom domain, and is unreachable, since its default
# endpoint is off. Clerk's issuer and PEM public key are the instance's too, configuration and not
# secrets (D3, D106); the key MUST reach the function with its newlines (D111). The function holds
# no publishable key since E0.8-T04-S01 (D139): only the demo page read it. The authorized parties
# default to the web app's origin alone, `webOrigin`: the API serves no page since E0.8-T04-S01
# removed v0.7's demo page (D106, D120 9, D139), so no page of its own asks Clerk for a token. The
# web app's origin (D40, E0.8-T01-S01) is the one origin API Gateway's CORS allows.

# Context keys, which are not an instance's values: the branch, the OIDC provider's flag and the
# authorized parties, each with a default that is no instance's.
CONTEXT_GITHUB_BRANCH = "githubBranch"
# CDK's own key: each stack applies the boundary it names to every IAM role in it.
CONTEXT_PERMISSIONS_BOUNDARY = "@aws-cdk/core:permissionsBoundary"
CONTEXT_OIDC_PROVIDER_EXISTS = "githubOidcProviderExists"
CONTEXT_CLERK_AUTHORIZED_PARTIES = "clerkAuthorizedParties"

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
# A Worker's name, as this project accepts one: 1 to 63 lowercase ASCII letters, digits and
# hyphens, not starting or ending with a hyphen (D169). Cloudflare's Wrangler configuration page,
# on `name`, allows alphanumeric characters and dashes, no underscores, up to 255 characters, and,
# for a Worker with a `workers.dev` subdomain, 63 characters or less, not starting or ending with a
# dash; its `workers.dev` page lists `a-z`, `A-Z` and `0-9`
# (https://developers.cloudflare.com/workers/wrangler/configuration/,
# https://developers.cloudflare.com/workers/configuration/routing/workers-dev/). This Worker has
# `workers_dev` off, so the rule here is narrower on purpose: the `workers.dev` limits, so that the
# name stays a DNS label whatever `workers_dev` is set to, and lowercase only, as the instance's
# other names are.
_WORKER_NAME_PATTERN = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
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

# An AWS Region's name, such as `eu-west-1` or `us-gov-west-1`: a two-letter area, one or more
# lowercase words and a number, each after a hyphen.
_REGION_PATTERN = re.compile(r"[a-z]{2}(?:-[a-z]+)+-[1-9][0-9]?")
# A Cloudflare zone's id: 32 lowercase hexadecimal characters, as `scripts/api_cname.py` takes one.
_ZONE_ID_PATTERN = re.compile(r"[0-9a-f]{32}")
# Clerk's publishable key: its kind, then the base64 of its Frontend API's host and a `$`, as the
# web build checks it (`web/src/instance.ts`).
_PUBLISHABLE_KEY_PATTERN = re.compile(r"pk_(?:live|test)_(?P<encoded>[A-Za-z0-9+/]+={0,2})")


class InstanceError(ValueError):
    """`ITINERARYWATCH_INSTANCE`, or one of its values, is missing or not valid."""


@dataclass(frozen=True)
class Instance:
    """An instance's values, from `ITINERARYWATCH_INSTANCE`, each one checked (D147, 6).

    infra/README.md ("The instance's values") documents each key.
    """

    domain: str
    api_domain: str
    web_origin: str
    clerk_issuer: str
    clerk_public_key: str
    clerk_publishable_key: str
    clerk_frontend_api_origin: str
    email_domain: str
    email_sender: str
    aws_region: str
    checker_schedule_time: str
    api_certificate_id: str | None
    cloudflare_zone_id: str | None
    github_repository: str
    github_owner_id: str
    github_repository_id: str
    bootstrap_qualifier: str
    # Optional in the JSON (`webWorkerName`): absent, the default, as `parse_instance` gives it.
    web_worker_name: str = DEFAULT_WEB_WORKER_NAME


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


def _invalid(key: str, why: str) -> InstanceError:
    return InstanceError(f"{INSTANCE_VARIABLE}'s {key} is not valid: {why}")


def _is_origin(text: str) -> bool:
    # The function's `is_origin`: the pattern, and a host of at most 253 characters.
    host_length = len(text) - len(_ORIGIN_SCHEME)
    return host_length <= _DOMAIN_MAX_LENGTH and _ORIGIN_PATTERN.fullmatch(text) is not None


def _is_domain(text: str) -> bool:
    return len(text) <= _DOMAIN_MAX_LENGTH and _DOMAIN_PATTERN.fullmatch(text) is not None


_NOT_A_DOMAIN = "is not a lowercase domain name of two or more labels."
_NOT_AN_ORIGIN = (
    "is not `https://` and a lowercase host of 253 characters at most, with no path or port."
)


class _Reader:
    """Reads the JSON object's values one key at a time, each checked, naming the key at fault."""

    def __init__(self, values: Mapping[str, object]) -> None:
        self._values = values

    def text(self, key: str) -> str:
        if key not in self._values:
            message = f"{INSTANCE_VARIABLE}'s {key} is missing."
            raise InstanceError(message)
        value = self._values[key]
        if not isinstance(value, str):
            raise _invalid(key, f"{value!r} is not a string.")
        return value

    def matching(self, key: str, pattern: re.Pattern[str]) -> str:
        # The trust policy matches with StringEquals, so a wildcard would only match itself, but a
        # value that is not a plain name is a mistake worth stopping at synthesis.
        value = self.text(key)
        if pattern.fullmatch(value) is None:
            raise _invalid(key, f"{value!r}.")
        return value

    def domain(self, key: str) -> str:
        value = self.text(key)
        if not _is_domain(value):
            raise _invalid(key, f"{value!r} {_NOT_A_DOMAIN}")
        return value

    def origin(self, key: str) -> str:
        value = self.text(key)
        if not _is_origin(value):
            raise _invalid(key, f"{value!r} {_NOT_AN_ORIGIN}")
        return value

    def github_id(self, key: str) -> str:
        # A JSON number is taken as well as a string of digits: GitHub's API gives them as numbers.
        if key in self._values:
            value = self._values[key]
            if isinstance(value, int) and not isinstance(value, bool):
                text = str(value)
                if _ID_PATTERN.fullmatch(text) is None:
                    raise _invalid(key, f"{value!r} is not a GitHub id.")
                return text
        value = self.text(key)
        if _ID_PATTERN.fullmatch(value) is None:
            raise _invalid(key, f"{value!r} is not a GitHub id, a number of digits.")
        return value

    def certificate_id(self) -> str | None:
        key = KEY_API_CERTIFICATE_ID
        if key not in self._values:
            message = (
                f"{INSTANCE_VARIABLE}'s {key} is missing; it is `null` for an API with no custom"
                " domain."
            )
            raise InstanceError(message)
        value = self._values[key]
        if value is None:
            return None
        if not isinstance(value, str) or _CERTIFICATE_ID_PATTERN.fullmatch(value) is None:
            why = (
                "it MUST be the certificate's id alone, the UUID after `certificate/` in its ARN,"
                " in lowercase, or `null`; never the ARN, which holds the account id (D92)."
            )
            raise _invalid(key, why)
        return value

    def optional_matching(self, key: str, pattern: re.Pattern[str], default: str, rule: str) -> str:
        # An optional key: absent, `default`; present, a string matching `pattern`, which `rule`
        # describes in the refusal, and `null` is refused, since absence is what means the default.
        if key not in self._values:
            return default
        value = self.text(key)
        if pattern.fullmatch(value) is None:
            raise _invalid(key, f"{value!r} is not {rule}.")
        return value

    def zone_id(self) -> str | None:
        # `null` when the instance's DNS is not on Cloudflare: the deploy's CNAME step then skips
        # with a notice (D116). A missing key is still refused, as the certificate's id is.
        key = KEY_CLOUDFLARE_ZONE_ID
        if key not in self._values:
            message = (
                f"{INSTANCE_VARIABLE}'s {key} is missing; it is `null` for an instance whose DNS is"
                " not on Cloudflare."
            )
            raise InstanceError(message)
        if self._values[key] is None:
            return None
        return self.matching(key, _ZONE_ID_PATTERN)


def _web_origin(reader: _Reader, domain: str) -> str:
    # The web app's origin, which the notifier reads too (D124, D138), and the web app's own domain.
    web_origin = reader.text(KEY_WEB_ORIGIN)
    web_match = _WEB_ORIGIN_PATTERN.fullmatch(web_origin)
    if web_match is None or len(web_match["host"]) > _DOMAIN_MAX_LENGTH:
        why = (
            f"{web_origin!r} is not `https://` and a lowercase domain name of two or more labels,"
            " with no port, path, query, fragment or trailing slash."
        )
        raise _invalid(KEY_WEB_ORIGIN, why)
    if web_match["host"] != domain:
        why = (
            f"{web_origin!r} is not `https://` and the instance's {KEY_DOMAIN}, {domain!r}, where"
            " the web app is served."
        )
        raise _invalid(KEY_WEB_ORIGIN, why)
    return web_origin


def _public_key(reader: _Reader) -> str:
    public_key = reader.text(KEY_CLERK_PUBLIC_KEY)
    if _PUBLIC_KEY_PATTERN.fullmatch(public_key) is None:
        why = (
            "it is not a PEM public key, `-----BEGIN PUBLIC KEY-----`, its base64 lines and"
            " `-----END PUBLIC KEY-----`, each line ended by a newline."
        )
        raise _invalid(KEY_CLERK_PUBLIC_KEY, why)
    return public_key


def _publishable_key(reader: _Reader, frontend_api_origin: str) -> str:
    # The key names its Frontend API's host, so that a key from another Clerk instance is refused.
    key = reader.text(KEY_CLERK_PUBLISHABLE_KEY)
    match = _PUBLISHABLE_KEY_PATTERN.fullmatch(key)
    host = None
    if match is not None:
        try:
            decoded = base64.b64decode(match["encoded"] + "==", validate=False).decode("ascii")
        except binascii.Error, UnicodeDecodeError:
            decoded = ""
        if decoded.endswith("$"):
            host = decoded[:-1]
    if host is None:
        why = "it MUST be `pk_live_` or `pk_test_` and the base64 of a host and `$`."
        raise _invalid(KEY_CLERK_PUBLISHABLE_KEY, why)
    if f"{_ORIGIN_SCHEME}{host}" != frontend_api_origin:
        why = f"it names another Frontend API than {KEY_CLERK_FRONTEND_API_ORIGIN}."
        raise _invalid(KEY_CLERK_PUBLISHABLE_KEY, why)
    return key


def _email(reader: _Reader) -> tuple[str, str]:
    # SES sends from an address only through a verified identity, and the stack creates and the
    # notifier's role allows this one alone.
    domain = reader.domain(KEY_EMAIL_DOMAIN)
    sender = reader.text(KEY_EMAIL_SENDER)
    local, at, sender_domain = sender.rpartition("@")
    if (
        not at
        or len(local) > _LOCAL_PART_MAX_LENGTH
        or _LOCAL_PART_PATTERN.fullmatch(local) is None
    ):
        why = f"{sender!r} is not a plain lowercase email address, such as summaries@{domain}."
        raise _invalid(KEY_EMAIL_SENDER, why)
    if sender_domain != domain:
        why = (
            f"{sender!r} is not at {domain}, the SES identity's domain ({KEY_EMAIL_DOMAIN});"
            " the sender MUST be an address at that domain."
        )
        raise _invalid(KEY_EMAIL_SENDER, why)
    return domain, sender


def _schedule_time(reader: _Reader) -> str:
    # `checker_config_of` checks it, and is the one place its rules are written.
    time = reader.text(KEY_CHECKER_SCHEDULE_TIME)
    checker_config_of(time)
    return time


def parse_instance(text: str | None) -> Instance:
    """Read and check the instance's JSON, `ITINERARYWATCH_INSTANCE`'s value.

    Synthesis stops, naming the variable, when it is not set or is not a JSON object; naming the
    key, when a key is unknown, so that a misspelt key or a secret put in by mistake is caught;
    and naming the key, when a value is missing or malformed. Each value's check is the one the
    stack's settings had before they moved here: D115's certificate id, D124's and D138's web
    origin, D111's PEM, and the checker's time no later than 11:45 UTC (D117).
    """
    if text is None or not text.strip():
        message = (
            f"{INSTANCE_VARIABLE} is not set: it MUST hold the instance's values as a JSON object,"
            " as instance.example.json does (infra/README.md)."
        )
        raise InstanceError(message)
    try:
        values = json.loads(text)
    except json.JSONDecodeError as error:
        message = f"{INSTANCE_VARIABLE} is not JSON: {error.msg}, at line {error.lineno}."
        raise InstanceError(message) from None
    if not isinstance(values, dict):
        message = f"{INSTANCE_VARIABLE} is not a JSON object."
        raise InstanceError(message)
    known = (*INSTANCE_KEYS, *OPTIONAL_INSTANCE_KEYS)
    unknown = sorted(key for key in values if key not in known)
    if unknown:
        message = f"{INSTANCE_VARIABLE} holds keys that are not known: {', '.join(unknown)}."
        raise InstanceError(message)
    reader = _Reader(values)
    domain = reader.domain(KEY_DOMAIN)
    api_domain = reader.domain(KEY_API_DOMAIN)
    web_origin = _web_origin(reader, domain)
    clerk_issuer = reader.origin(KEY_CLERK_ISSUER)
    clerk_public_key = _public_key(reader)
    clerk_frontend_api_origin = reader.origin(KEY_CLERK_FRONTEND_API_ORIGIN)
    clerk_publishable_key = _publishable_key(reader, clerk_frontend_api_origin)
    email_domain, email_sender = _email(reader)
    aws_region = reader.matching(KEY_AWS_REGION, _REGION_PATTERN)
    checker_schedule_time = _schedule_time(reader)
    api_certificate_id = reader.certificate_id()
    cloudflare_zone_id = reader.zone_id()
    github_repository = reader.matching(KEY_GITHUB_REPOSITORY, _REPOSITORY_PATTERN)
    github_owner_id = reader.github_id(KEY_GITHUB_OWNER_ID)
    github_repository_id = reader.github_id(KEY_GITHUB_REPOSITORY_ID)
    bootstrap_qualifier = reader.matching(KEY_BOOTSTRAP_QUALIFIER, _QUALIFIER_PATTERN)
    web_worker_name = reader.optional_matching(
        KEY_WEB_WORKER_NAME,
        _WORKER_NAME_PATTERN,
        DEFAULT_WEB_WORKER_NAME,
        "1 to 63 lowercase letters, digits and hyphens, not starting or ending with a hyphen",
    )
    return Instance(
        domain=domain,
        api_domain=api_domain,
        web_origin=web_origin,
        clerk_issuer=clerk_issuer,
        clerk_public_key=clerk_public_key,
        clerk_publishable_key=clerk_publishable_key,
        clerk_frontend_api_origin=clerk_frontend_api_origin,
        email_domain=email_domain,
        email_sender=email_sender,
        aws_region=aws_region,
        checker_schedule_time=checker_schedule_time,
        api_certificate_id=api_certificate_id,
        cloudflare_zone_id=cloudflare_zone_id,
        github_repository=github_repository,
        github_owner_id=github_owner_id,
        github_repository_id=github_repository_id,
        bootstrap_qualifier=bootstrap_qualifier,
        web_worker_name=web_worker_name,
    )


def instance_from_environment() -> Instance:
    """Read and check the instance's JSON from the `ITINERARYWATCH_INSTANCE` variable."""
    return parse_instance(os.environ.get(INSTANCE_VARIABLE))


def environment(instance: Instance) -> Environment:
    """Return the environment of every stack: the instance's region, and no fixed account.

    The account comes from `CDK_DEFAULT_ACCOUNT`, which the CDK CLI sets from the caller's
    credentials at deploy time. Synthesis needs no credential: with no account set, the
    templates use CloudFormation's own account pseudo parameter.
    """
    return Environment(
        account=os.environ.get("CDK_DEFAULT_ACCOUNT") or None, region=instance.aws_region
    )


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


def deploy_role_config(scope: Construct, instance: Instance) -> DeployRoleConfig:
    """Return the deploy-role stack's settings: the instance's, and the branch and flag given."""
    branch = _context_text(scope, CONTEXT_GITHUB_BRANCH, DEFAULT_GITHUB_BRANCH)
    if _BRANCH_PATTERN.fullmatch(branch) is None:
        message = f"Context value {CONTEXT_GITHUB_BRANCH} is not valid: {branch!r}."
        raise ValueError(message)
    return DeployRoleConfig(
        github_repository=instance.github_repository,
        github_owner_id=instance.github_owner_id,
        github_repository_id=instance.github_repository_id,
        github_branch=branch,
        bootstrap_qualifier=instance.bootstrap_qualifier,
        oidc_provider_exists=_context_flag(scope, CONTEXT_OIDC_PROVIDER_EXISTS),
    )


def checker_config_of(time: str) -> CheckerConfig:
    """Check the dispatcher's schedule time, `HH:MM` in UTC, and return its settings.

    It stops on a time that is not `HH:MM`, or one that leaves less than
    `CHECKS_BEFORE_BACKSTOP_MINUTES` before the notifier's backstop at 12:00 UTC (D101, D104):
    every check and the notifier's run MUST fall in one UTC day, and the checks MUST have time to
    run before the backstop decides the day. The searches are the watches', read each day by the
    dispatcher, and are no setting (D104).
    """
    match = _SCHEDULE_TIME_PATTERN.fullmatch(time)
    if match is None:
        raise _invalid(KEY_CHECKER_SCHEDULE_TIME, f"{time!r} is not HH:MM, from 00:00 to 23:59.")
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
        raise _invalid(KEY_CHECKER_SCHEDULE_TIME, why)
    return config


def checker_config(instance: Instance) -> CheckerConfig:
    """Return the dispatcher's and the notifier's schedules, from the instance's checked time."""
    return checker_config_of(instance.checker_schedule_time)


def email_config(instance: Instance) -> EmailConfig:
    """Return SES's domain and the sender (D3, D96), as `parse_instance` checked them.

    The domain is a lowercase domain name of two or more labels, and the sender a plain lowercase
    address at that domain.
    """
    return EmailConfig(domain=instance.email_domain, sender=instance.email_sender)


def _context_origins(scope: Construct, default: list[str]) -> list[str]:
    # cdk.json MAY give a JSON list; `-c clerkAuthorizedParties='[...]'` gives a string holding one.
    key = CONTEXT_CLERK_AUTHORIZED_PARTIES
    value = scope.node.try_get_context(key)
    if value is None:
        return default
    if isinstance(value, str):
        try:
            value = json.loads(value)
        except json.JSONDecodeError:
            message = f"Context value {key} is not valid: it is not a JSON list."
            raise ValueError(message) from None
    if not isinstance(value, list) or not all(isinstance(origin, str) for origin in value):
        message = f"Context value {key} is not valid: it MUST be a list of origins."
        raise ValueError(message)
    return value


def api_config(scope: Construct, instance: Instance) -> ApiConfig:
    """Return the API's domain, its certificate's id, Clerk's settings and the web origin.

    The instance's values were checked by `parse_instance`; the authorized parties come from
    context. With no `clerkAuthorizedParties`, the parties are the web origin alone (E0.8-T04-S01,
    D139): the API's own origin is no longer one, since the API serves no page. A list that is not
    a JSON list of origins, or is empty, or holds an origin that is not `https://` and a lowercase
    host of 253 characters at most, stops synthesis, as the function refuses the same.
    """
    parties = _context_origins(scope, [instance.web_origin])
    if not parties:
        message = f"Context value {CONTEXT_CLERK_AUTHORIZED_PARTIES} is not valid: no origin."
        raise ValueError(message)
    for party in parties:
        if not _is_origin(party):
            message = (
                f"Context value {CONTEXT_CLERK_AUTHORIZED_PARTIES} is not valid: {party!r}"
                f" {_NOT_AN_ORIGIN}"
            )
            raise ValueError(message)
    return ApiConfig(
        domain=instance.api_domain,
        certificate_id=instance.api_certificate_id,
        issuer=instance.clerk_issuer,
        public_key=instance.clerk_public_key,
        authorized_parties=tuple(parties),
        web_origin=instance.web_origin,
    )
