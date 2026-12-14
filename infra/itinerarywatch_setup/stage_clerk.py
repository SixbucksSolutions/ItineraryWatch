"""The `clerk` stage: the application, its production instance, DNS, configuration and values.

RFC 2119 keywords; the capitals are load-bearing. E0.10-T02-S04, after docs/setup.md section 5 and
docs/research/clerk-setup.md, within D165, D168, D171, D180, D182, D183 and D184:

- **Every call goes through Clerk's CLI, pinned and run through `npx`** (`providers.Clerk`,
  D182), with `CLERK_TELEMETRY_DISABLED=1`, and with `--mode agent` so that it answers JSON and
  asks nothing. **Every call but the one that lists applications and the one that makes one
  passes `--app`**, and the command never runs `clerk link` (D180).
- **JSON goes on standard input, never as an argument** (D176).
- **A refusal's words are Clerk's** (`providers.clerk_failure`), never `npx`'s standard error
  whole, which echoes the command line (D180). A CLI that is not signed in, or whose sign-in has
  expired or is refused, stops at once with exit 5, naming `providers.CLERK_SIGN_IN` (D182).
- **No Clerk id is printed** (D92, D184): a refusal names an application by its name and
  creation time.
- **The command never asks for Clerk's secret key** (D168): no `env pull`, no
  `include_secret_keys`. The one answer that holds it unasked, the production instance's
  creation, has it dropped as it is parsed, before anything else reads the answer.
- **The configuration is patched in exactly D183's leaves**, and only those that differ, then read
  back. **No other key is ever sent** (D180). **It is patched as soon as the production instance
  is found or made**, before any DNS write or wait, so that a run stopped by a wait never leaves
  sign-up public (D184).
- **`_dmarc` is written only when the zone has no `_dmarc` TXT record** (D184): one that starts
  `v=DMARC1` is left as it is, and any other stops the run with exit 5, naming it.
- **The wait ends when Clerk's overall status, DNS, the certificates and, when it is required,
  mail are all complete** (D184).
- **`run` is safe to run again**: the application is found by the record or by its name, the
  instance and the domain by the application, and a DNS record through the DNS writer, which
  leaves a record that is already right.

Clerk's public documentation, for each command used (clerk/cli at 6bb1add, CLI 4.7.1, read
2026-12-13):

- The global `--mode agent`, which answers JSON and never prompts, and `CLERK_MODE`; JSON on
  standard output is the contract: https://github.com/clerk/cli/blob/6bb1add/README.md
- `apps list --json` and `apps create <name> --json`, each an application
  `{application_id, name, instances: [{instance_id, environment_type, publishable_key}]}` with the
  secret keys stripped:
  https://github.com/clerk/cli/blob/6bb1add/packages/cli-core/src/commands/apps/README.md
- `api <path> --platform`, which calls the Platform API with the sign-in's token, takes a body on
  standard input, prints the answer on standard output, and on a refusal prints the API's error
  body there and exits 1; `--include`, which every call passes, shows the status as an
  `HTTP <status>` line on standard error:
  https://github.com/clerk/cli/blob/6bb1add/packages/cli-core/src/commands/api/README.md
- `config pull` and `config patch`, with `--app`, `--instance prod`, `--keys` and `--yes`; a patch
  "only modifies the fields you include", and reads its JSON from standard input:
  https://github.com/clerk/cli/blob/6bb1add/packages/cli-core/src/commands/config/README.md
- The CLI's error in agent mode, `{"error": {"code", "message"}}` on standard error, `auth_required`
  when it is not signed in: `packages/cli-core/src/cli-program.ts` and `src/lib/errors.ts` at
  6bb1add.
- `clerk deploy` is not used: it takes no `--app`, and stops with `not_linked` in a folder that is
  not linked:
  https://github.com/clerk/cli/blob/6bb1add/packages/cli-core/src/commands/deploy/README.md

The Platform API's paths and shapes are Clerk's specification, `platform/beta.yml` at `b6cf4ee`
(https://github.com/clerk/openapi-specs/blob/main/platform/beta.yml): `POST
/platform/applications/{app}/instances` (`domain`, `environment_type`), `GET
/platform/applications/{app}/domains` (`data` of domains, each with `dns_targets`), `POST
.../domains/{d}/dns_check` (409 while a check runs or ran recently) and `GET
.../domains/{d}/status` (`status`, `dns.status`, `ssl.status`, `mail.status`, `mail.required`).
"""

import json
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import TYPE_CHECKING, cast

import httpx

from itinerarywatch_setup import clerk_keys
from itinerarywatch_setup.dns import ensure_dmarc
from itinerarywatch_setup.errors import (
    CheckRefused,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.providers import (
    CLERK,
    CLERK_CLI_VERSION,
    CLERK_ENVIRONMENT,
    CLERK_SIGN_IN,
    CommandResult,
    clerk_failure,
)
from itinerarywatch_setup.stages import Context, StageReport, StageState

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from itinerarywatch_setup.providers import ClerkFailure

STAGE_NAME = "clerk"
# The steps a refusal names.
SIGN_IN_STEP = "clerk-sign-in"
APPLICATION_STEP = "clerk-application"
INSTANCE_STEP = "clerk-instance"
DNS_STEP = "clerk-dns"
CERTIFICATES_STEP = "clerk-certificates"
CONFIG_STEP = "clerk-config"
VALUES_STEP = "clerk-values"
JWKS_STEP = "clerk-jwks"
# The record's keys: ids and public values only (D106, D168).
RECORD_APP_ID = "app_id"
RECORD_INSTANCE_ID = "instance_id"
RECORD_DOMAIN_ID = "domain_id"
RECORD_FRONTEND_API_ORIGIN = "frontend_api_origin"
RECORD_PUBLISHABLE_KEY = "publishable_key"
RECORD_PUBLIC_KEY_PEM = "public_key_pem"
RECORD_CONFIG_PATCHED = "config_patched"
RECORD_REDIRECT_FALLBACKS_PRINTED = "redirect_fallbacks_printed"
# The application's name: one per instance, so the domain names it.
APPLICATION_NAME_PREFIX = "ItineraryWatch "
PRODUCTION = "production"
# How the CLI is asked to answer JSON and never prompt (the CLI's README, "Usage").
_AGENT_MODE = ("--mode", "agent")
# The CLI's code for a CLI that is not signed in (`src/lib/errors.ts`, `AUTH_REQUIRED`).
_AUTH_REQUIRED = "auth_required"
# The Platform API's code when an application already has a production instance (the deploy
# command's README, "PLAPI Lifecycle").
_INSTANCE_EXISTS = "production_instance_exists"
# The keys of the creation's answer that hold the production secret key, dropped on sight
# (Clerk's Platform API specification, `PlatformCreateInstance`).
_SECRET_FIELDS = ("secret_key", "encrypted_secret_key")
# How long the stage waits on DNS and the certificates, and how often it reads (the epic).
WAIT_LIMIT_SECONDS = 20 * 60
POLL_SECONDS = 15.0
# How long the certificates MAY stay `not_started` once DNS is complete before the owner is sent
# to the dashboard's "Deploy certificates" (docs/research/clerk-setup.md, "What stays by hand").
CERTIFICATE_START_GRACE_SECONDS = 5 * 60
_COMPLETE = "complete"
_FAILED = "failed"
_NOT_STARTED = "not_started"
_HTTP_CONFLICT = 409
_HTTP_UNAUTHORIZED = 401
_HTTP_OK = 200
# Clerk's DNS records' dispositions (Clerk's Platform API specification, `PlatformDNSTarget`).
SAFE_TO_CREATE = "safe_to_create"
ALREADY_SATISFIED = "already_satisfied"
MANUAL_RESOLUTION_REQUIRED = "manual_resolution_required"
_CNAME = "CNAME"
_TXT = "TXT"
_CLAIMS = "claims"
_DMARC_LABEL = "_dmarc"

# The configuration's leaves the stage sets, nested as the schema nests them (D180, D183), and no
# other. `session.claims`, the one leaf that is an object, is sent whole and compared claim by
# claim: a patch merges it, so a claim besides these two stays (`extra_claims`).
WANTED_CONFIG: dict[str, dict[str, object]] = {
    "auth_access_control": {"sign_up_mode": "restricted"},
    "auth_email": {
        "used_for_sign_up": True,
        "used_for_sign_in": True,
        "required_for_sign_up": True,
        "verify_at_sign_up": True,
        "verification_strategies": ["email_code"],
    },
    "auth_password": {"enabled": True, "required": True},
    "session": {
        "claims": {
            "email": "{{user.primary_email_address}}",
            "admin": "{{user.public_metadata.admin}}",
        }
    },
}


# ---- Calling the CLI -------------------------------------------------------------------------


def _sign_in_message() -> str:
    # Only the pinned sign-in is named: the CLI's own advice names a bare `clerk`, which is not the
    # pinned one, and a key this command never uses (D182).
    return (
        f"Clerk's CLI is not signed in, or its sign-in has expired. Run `{CLERK_SIGN_IN}`, sign in"
        " in the browser, then run the command again."
    )


def _signed_out(result: CommandResult, failure: ClerkFailure) -> bool:
    """Say whether a failed call failed for want of a sign-in that Clerk accepts.

    clerk/cli at 6bb1add, `src/lib/errors.ts`: `AuthError`'s code `auth_required` covers a CLI
    never signed in and a session expired, and `isAuthError` counts an `ApiError` with status 401
    as one. Such an `ApiError` shows as `HTTP 401` under `clerk api --include`, and in agent mode
    as its status in brackets, "(401)", in the error's message (`cli-program.ts`,
    `outputJsonError`).
    """
    return (
        failure.code == _AUTH_REQUIRED
        or _http_status(result) == _HTTP_UNAUTHORIZED
        or f"({_HTTP_UNAUTHORIZED})" in failure.words
    )


def _refusal(result: CommandResult, step: str) -> WaitingOnOwner | ProviderRefused:
    """Return what a failed call raises: the sign-in's wait, or Clerk's refusal in its words."""
    failure = clerk_failure(result)
    if _signed_out(result, failure):
        return WaitingOnOwner(SIGN_IN_STEP, _sign_in_message())
    status = _http_status(result)
    if status is not None and failure.words in _stderr_lines(result):
        # Under `--include` the last line of standard error is a response header, not Clerk's
        # words: the status is named instead.
        return ProviderRefused(CLERK, step, f"It answered HTTP {status}.")
    return ProviderRefused(CLERK, step, failure.words)


def _stderr_lines(result: CommandResult) -> set[str]:
    return {line.strip() for line in result.stderr.splitlines()}


def _call(
    context: Context, args: Sequence[str], *, step: str, stdin: str | None = None
) -> CommandResult:
    """Run the pinned CLI in agent mode, and return its answer once it succeeded.

    Raises:
        WaitingOnOwner: It is not signed in, or its sign-in expired (exit 5, naming the pinned
            sign-in).
        ProviderRefused: It refused; its words are `clerk_failure`'s.
    """
    clerk = context.providers.clerk
    result = clerk.runner.run(
        clerk.command([*_AGENT_MODE, *args]), stdin=stdin, env=CLERK_ENVIRONMENT
    )
    if result.returncode != 0:
        raise _refusal(result, step)
    return result


def _parse(result: CommandResult, *, step: str, what: str) -> object:
    try:
        return cast("object", json.loads(result.stdout))
    except json.JSONDecodeError:
        # Its output is never repeated: an answer MAY hold what MUST NOT be shown.
        message = f"Its output for {what} is not JSON."
        raise ProviderRefused(CLERK, step, message) from None


def _object(value: object, *, step: str, what: str) -> dict[str, object]:
    if not isinstance(value, dict):
        message = f"Its answer for {what} is not a JSON object."
        raise ProviderRefused(CLERK, step, message)
    return cast("dict[str, object]", value)


def _text(document: Mapping[str, object], key: str, *, step: str, what: str) -> str:
    value = document.get(key)
    if not isinstance(value, str) or not value:
        message = f"Its answer for {what} has no {key}."
        raise ProviderRefused(CLERK, step, message)
    return value


def _api_args(app_id: str, path: str, method: str = "GET") -> list[str]:
    """Return `clerk api`'s arguments for an application's Platform API path.

    `--include` writes the response's status as an `HTTP <status>` line on standard error, so that
    a 401 or a 409 is told from another refusal (the api command's README, and
    `commands/api/index.ts`, `printHeaders`, at 6bb1add); the body stays on standard output.
    """
    args = ["api", f"/v1/platform/applications/{app_id}{path}", "--platform", "--app", app_id]
    if method != "GET":
        args += ["-X", method, "--yes"]
    return [*args, "--include"]


def _platform_get(context: Context, app_id: str, path: str, *, step: str) -> CommandResult:
    """`GET` an application's Platform API path through `clerk api --platform`."""
    return _call(context, _api_args(app_id, path), step=step)


# ---- The application and its instance ---------------------------------------------------------


@dataclass(frozen=True)
class Application:
    """One application as `apps list --json` gives it: its id, name, instances and creation time.

    Attributes:
        created: When it was made, as `creation_time` writes it, or `None` when the answer does not
            say: Clerk's specification gives an application no `created_at`
            (`PlatformApplicationResponse`), so it is read only if Clerk adds one.
    """

    app_id: str
    name: str
    instances: tuple[tuple[str, str, str | None], ...]
    created: str | None = None

    def production(self) -> tuple[str, str | None] | None:
        """Return the production instance's id and publishable key, or `None`."""
        for instance_id, environment, publishable in self.instances:
            if environment == PRODUCTION:
                return instance_id, publishable
        return None


def _application(value: object, *, step: str) -> Application:
    document = _object(value, step=step, what="an application")
    app_id = _text(document, "application_id", step=step, what="an application")
    name = document.get("name")
    found = document.get("instances")
    instances: list[tuple[str, str, str | None]] = []
    for each in found if isinstance(found, list) else []:
        if not isinstance(each, dict):
            continue
        instance_id = each.get("instance_id")
        environment = each.get("environment_type")
        publishable = each.get("publishable_key")
        if isinstance(instance_id, str) and isinstance(environment, str):
            instances.append(
                (instance_id, environment, publishable if isinstance(publishable, str) else None)
            )
    return Application(
        app_id,
        name if isinstance(name, str) else "",
        tuple(instances),
        creation_time(document.get("created_at")),
    )


# A Unix time past this is in milliseconds, as Clerk's Platform API gives an instance's
# `created_at`; one below it is in seconds.
_MILLISECONDS_FROM = 10**11


def creation_time(value: object) -> str | None:
    """Write a creation time readably, in UTC, such as `2026-12-13 14:05 UTC`, or return `None`.

    Args:
        value: An ISO 8601 time, as Clerk's domains give `created_at`, or a Unix time in seconds or
            milliseconds, as its instances do.
    """
    try:
        if isinstance(value, str) and value:
            when = datetime.fromisoformat(value)
            when = when.replace(tzinfo=UTC) if when.tzinfo is None else when.astimezone(UTC)
        elif isinstance(value, int | float) and not isinstance(value, bool):
            seconds = value / 1000 if value >= _MILLISECONDS_FROM else value
            when = datetime.fromtimestamp(seconds, UTC)
        else:
            return None
    except ValueError, OverflowError, OSError:
        return None
    return when.strftime("%Y-%m-%d %H:%M UTC")


def list_applications(context: Context, *, step: str = APPLICATION_STEP) -> list[Application]:
    """Return the signed-in account's applications (`apps list --json`), which proves the sign-in.

    Raises:
        WaitingOnOwner: The CLI is not signed in.
        ProviderRefused: Clerk refused, or its answer is not a list of applications.
    """
    result = _call(context, ["apps", "list", "--json"], step=step)
    answer = _parse(result, step=step, what="apps list")
    if not isinstance(answer, list):
        message = "Its answer for apps list is not a JSON list."
        raise ProviderRefused(CLERK, step, message)
    return [_application(each, step=step) for each in answer]


def application_name(domain: str) -> str:
    """Return the application's name for the instance's domain."""
    return APPLICATION_NAME_PREFIX + domain


def _find_recorded(applications: Sequence[Application], app_id: str) -> Application | None:
    return next((app for app in applications if app.app_id == app_id), None)


def _gone_message(context: Context) -> str:
    # No id is named (D92, D184): the saved file holds it, for whoever needs it.
    return (
        f"The Clerk application the saved file {context.saved_path} records for"
        f" {context.values.domain} is not in the signed-in account. Sign in to the account that"
        " holds it, or, if it was deleted, remove the clerk part of that file, then run the command"
        " again."
    )


def _duplicates_message(name: str, named: Sequence[Application]) -> str:
    # Each is described by its creation time, never its id (D184).
    times = "; ".join(
        f"made {app.created}" if app.created else "made at a time Clerk does not give"
        for app in named
    )
    return (
        f"{len(named)} Clerk applications are named {name!r} ({times}). Keep one in Clerk's"
        " dashboard, deleting the others, then run the command again."
    )


def _ensure_application(context: Context) -> Application:
    record = context.record(STAGE_NAME)
    applications = list_applications(context)
    recorded = record.get(RECORD_APP_ID)
    if isinstance(recorded, str):
        found = _find_recorded(applications, recorded)
        if found is None:
            raise CheckRefused(_gone_message(context))
        return found
    name = application_name(context.values.domain)
    named = [app for app in applications if app.name == name]
    if len(named) > 1:
        raise CheckRefused(_duplicates_message(name, named))
    if named:
        app = named[0]
        context.out.line(f"Clerk application found: {name}.")
    else:
        result = _call(context, ["apps", "create", name, "--json"], step=APPLICATION_STEP)
        app = _application(
            _parse(result, step=APPLICATION_STEP, what="apps create"), step=APPLICATION_STEP
        )
        context.out.line(f"Clerk application made: {name}.")
    record[RECORD_APP_ID] = app.app_id
    context.save()
    return app


def _create_instance(context: Context, app: Application) -> tuple[str, str | None]:
    body = {"domain": context.values.domain, "environment_type": PRODUCTION}
    clerk = context.providers.clerk
    args = [*_AGENT_MODE, *_api_args(app.app_id, "/instances", "POST")]
    result = clerk.runner.run(clerk.command(args), stdin=json.dumps(body), env=CLERK_ENVIRONMENT)
    if result.returncode != 0:
        if clerk_failure(result).code != _INSTANCE_EXISTS:
            raise _refusal(result, INSTANCE_STEP)
        # Made by an earlier run whose answer was lost: the application's list names it.
        again = _find_recorded(list_applications(context), app.app_id)
        production = again.production() if again is not None else None
        if production is None:
            message = (
                "Clerk says the application has a production instance, but does not list it yet."
                " Run the command again in a few minutes."
            )
            raise WaitingOnWorld(INSTANCE_STEP, message)
        return production
    answer = _object(
        _parse(result, step=INSTANCE_STEP, what="the production instance"),
        step=INSTANCE_STEP,
        what="the production instance",
    )
    # D168: the answer holds the production secret key; it is dropped before anything reads it.
    for field in _SECRET_FIELDS:
        answer.pop(field, None)
    instance_id = _text(answer, "id", step=INSTANCE_STEP, what="the production instance")
    publishable = answer.get("publishable_key")
    context.out.line(f"Clerk production instance made on {context.values.domain}.")
    return instance_id, publishable if isinstance(publishable, str) else None


def _ensure_instance(context: Context, app: Application) -> tuple[str, str | None]:
    record = context.record(STAGE_NAME)
    production = app.production()
    if production is None:
        production = _create_instance(context, app)
    record[RECORD_INSTANCE_ID] = production[0]
    context.save()
    return production


# ---- The domain and its DNS records -----------------------------------------------------------


@dataclass(frozen=True)
class DnsTarget:
    """One record Clerk asks for (`PlatformDNSTarget`)."""

    host: str
    value: str
    record_type: str
    disposition: str | None
    required: bool

    def describe(self) -> str:
        """Name the record as Clerk gave it, with its disposition."""
        disposition = self.disposition or "no automation_disposition"
        return f"{self.record_type} {self.host} -> {self.value} ({disposition})"

    def is_dmarc(self) -> bool:
        """Say whether it is the `_dmarc` record, which the zone decides (D184)."""
        return self.host.split(".", 1)[0] == _DMARC_LABEL


@dataclass(frozen=True)
class Domain:
    """The production instance's domain, as `GET .../domains` gives it."""

    domain_id: str
    name: str
    frontend_api_url: str
    targets: tuple[DnsTarget, ...] | None


def _same_name(left: str, right: str) -> bool:
    return left.lower().rstrip(".") == right.lower().rstrip(".")


def _target(value: object) -> DnsTarget:
    document = _object(value, step=DNS_STEP, what="a DNS record")
    disposition = document.get("automation_disposition")
    return DnsTarget(
        host=_text(document, "host", step=DNS_STEP, what="a DNS record"),
        value=_text(document, "value", step=DNS_STEP, what="a DNS record"),
        record_type=_text(document, "record_type", step=DNS_STEP, what="a DNS record"),
        disposition=disposition if isinstance(disposition, str) else None,
        required=document.get("required") is True,
    )


def read_domain(context: Context, app_id: str) -> Domain:
    """Return the production instance's domain named `domain`, from `GET .../domains`.

    Raises:
        CheckRefused: The application's production domain is another one.
        WaitingOnWorld: Clerk lists no domain yet.
        ProviderRefused: Clerk refused, or its answer is not what its specification says.
    """
    step = DNS_STEP
    answer = _object(
        _parse(
            _platform_get(context, app_id, "/domains", step=step), step=step, what="the domains"
        ),
        step=step,
        what="the domains",
    )
    data = answer.get("data")
    if not isinstance(data, list):
        message = "Its answer for the domains has no data list."
        raise ProviderRefused(CLERK, step, message)
    documents = [_object(each, step=step, what="a domain") for each in data]
    wanted = context.values.domain
    matches = [each for each in documents if _same_name(str(each.get("name", "")), wanted)]
    if not matches:
        names = ", ".join(str(each.get("name")) for each in documents)
        if not names:
            message = "Clerk lists no domain for the production instance yet. Run again later."
            raise WaitingOnWorld(step, message)
        message = (
            f"The Clerk application's production domains are {names}, not {wanted}. An"
            " application has one production instance: use a new application for this domain."
        )
        raise CheckRefused(message)
    document = matches[0]
    found = document.get("dns_targets")
    targets = tuple(_target(each) for each in found) if isinstance(found, list) else None
    return Domain(
        domain_id=_text(document, "id", step=step, what="the domain"),
        name=_text(document, "name", step=step, what="the domain"),
        frontend_api_url=_text(document, "frontend_api_url", step=step, what="the domain"),
        targets=targets,
    )


def _in_zone(host: str, domain: str) -> bool:
    host = host.lower().rstrip(".")
    return host == domain or host.endswith("." + domain)


def _manual_message(targets: Sequence[DnsTarget]) -> str:
    named = "; ".join(target.describe() for target in targets)
    return (
        f"Clerk marks these DNS records manual_resolution_required: {named}. Resolve each in the"
        " zone's DNS by hand (a record already there is in the way), then run the command again."
    )


def _write(context: Context, target: DnsTarget) -> None:
    context.dns().ensure_record(target.host, target.record_type, target.value, step=DNS_STEP)
    context.out.line(f"DNS record for Clerk written: {target.record_type} {target.host}.")


def write_dns_records(context: Context, domain: Domain) -> None:
    """Write Clerk's records by their dispositions, through the DNS writer only.

    - `safe_to_create` is written; `already_satisfied` is left as it is, not written and not
      recorded; `manual_resolution_required` stops the run, once the others are written.
    - **A CNAME with no disposition is written**: Clerk's CLI says the disposition is given on
      the DMARC record only, and the writer itself never changes a record it did not write.
    - **A TXT with no disposition is not written**: "an absent decision does not authorize a
      write" (S1).
    - **`_dmarc` is decided by the zone, not by its disposition** (D184, `dns.ensure_dmarc`):
      written only when the zone has no `_dmarc` TXT record, left when it has a DMARC policy.

    Raises:
        WaitingOnOwner: A record is `manual_resolution_required`, or a `_dmarc` TXT record that
            is not a DMARC policy is in the way.
        WaitingOnWorld: Clerk has not listed the domain's records yet, or lists none.
        ProviderRefused: A record is outside the zone, or has a disposition Clerk does not
            document.
    """
    if not domain.targets:
        message = "Clerk has not listed the domain's DNS records yet. Run the command again later."
        raise WaitingOnWorld(DNS_STEP, message)
    zone = context.values.domain.lower()
    manual: list[DnsTarget] = []
    for target in domain.targets:
        if not _in_zone(target.host, zone):
            message = f"It asks for a DNS record outside {zone}: {target.describe()}."
            raise ProviderRefused(CLERK, DNS_STEP, message)
        if target.is_dmarc() and target.record_type == _TXT:
            ensure_dmarc(context, target.host, target.value, step=DNS_STEP)
        elif not _handle_target(context, target):
            manual.append(target)
    if manual:
        raise WaitingOnOwner(DNS_STEP, _manual_message(manual))


def _handle_target(context: Context, target: DnsTarget) -> bool:
    """Write or leave one record by its disposition; return `False` when it is the owner's."""
    if target.disposition == MANUAL_RESOLUTION_REQUIRED:
        return False
    if target.disposition == SAFE_TO_CREATE or (
        target.disposition is None and target.record_type == _CNAME
    ):
        _write(context, target)
    elif target.disposition == ALREADY_SATISFIED:
        context.out.line(f"DNS record for Clerk already right, left as it is: {target.host}.")
    elif target.disposition is None:
        context.out.line(
            "DNS record for Clerk not written, since Clerk gave no decision for it:"
            f" {target.describe()}."
        )
    else:
        message = f"It gives a DNS record a disposition it does not document: {target.describe()}."
        raise ProviderRefused(CLERK, DNS_STEP, message)
    return True


# ---- DNS and the certificates, waited on -----------------------------------------------------


def _trigger_dns_check(context: Context, app_id: str, domain_id: str) -> None:
    # `--include` shows the status, so that a 409, a check already running or run recently, is
    # told from a refusal (Clerk's Platform API specification, `PlatformTriggerDNSCheck`).
    clerk = context.providers.clerk
    args = [*_AGENT_MODE, *_api_args(app_id, f"/domains/{domain_id}/dns_check", "POST")]
    result = clerk.runner.run(clerk.command(args), env=CLERK_ENVIRONMENT)
    if result.returncode == 0:
        return
    if _http_status(result) == _HTTP_CONFLICT:
        context.out.line("Clerk's DNS check is already running, or ran a moment ago.")
        return
    raise _refusal(result, CERTIFICATES_STEP)


def _http_status(result: CommandResult) -> int | None:
    # `--include` writes it on standard error (`log.raw`); standard output is the body alone.
    for line in result.stderr.splitlines():
        parts = line.strip().split()
        if len(parts) >= 2 and parts[0] == "HTTP" and parts[1].isdigit():  # noqa: PLR2004
            return int(parts[1])
    return None


@dataclass(frozen=True)
class DomainStatus:
    """The domain's status: the overall state, DNS's, the certificates', mail's, and Clerk's hints.

    Attributes:
        overall: Clerk's overall `status`, `complete` or `incomplete`.
        dns: DNS's state.
        ssl: The certificates' state.
        mail: Mail's state.
        mail_required: Whether Clerk requires mail for the domain.
        hints: Clerk's failure hints.
        pending: The names of the records not yet verified.
    """

    overall: str
    dns: str
    ssl: str
    mail: str
    mail_required: bool
    hints: tuple[str, ...]
    pending: tuple[str, ...]

    def done(self) -> bool:
        """Say whether all is complete: overall, DNS, the certificates and mail when required.

        D184: the invitation and the email code at sign-up need mail verified.
        """
        return not self.still_pending()

    def still_pending(self) -> list[str]:
        """Name each part not yet complete, with its state."""
        parts = [
            ("DNS", self.dns, True),
            ("the certificates", self.ssl, True),
            ("mail", self.mail, self.mail_required),
            ("the overall status", self.overall, True),
        ]
        return [
            f"{what} ({state or 'unknown'})"
            for what, state, counted in parts
            if counted and state != _COMPLETE
        ]


def _status_part(document: Mapping[str, object], key: str) -> Mapping[str, object]:
    part = document.get(key)
    return cast("Mapping[str, object]", part) if isinstance(part, dict) else {}


def _hints(part: Mapping[str, object]) -> list[str]:
    found = part.get("failure_hints")
    return [
        str(hint["message"])
        for hint in (found if isinstance(found, list) else [])
        if isinstance(hint, dict) and isinstance(hint.get("message"), str)
    ]


def read_status(context: Context, app_id: str, domain_id: str) -> DomainStatus:
    """Read the domain's status (`GET .../domains/{d}/status`), changing nothing.

    Clerk's Platform API specification, `PlatformDomainStatusResponse`: `status`, `dns`, `ssl`, and
    `mail` with its `status` and `required`.
    """
    step = CERTIFICATES_STEP
    result = _platform_get(context, app_id, f"/domains/{domain_id}/status", step=step)
    document = _object(_parse(result, step=step, what="the status"), step=step, what="the status")
    dns = _status_part(document, "dns")
    ssl = _status_part(document, "ssl")
    mail = _status_part(document, "mail")
    hints = _hints(ssl)
    pending: list[str] = []
    cnames = dns.get("cnames")
    for name, entry in cnames.items() if isinstance(cnames, dict) else []:
        if isinstance(entry, dict):
            hints += _hints(entry)
            if entry.get("verified") is not True:
                pending.append(str(name))
    return DomainStatus(
        overall=str(document.get("status", "")),
        dns=str(dns.get("status", "")),
        ssl=str(ssl.get("status", "")),
        mail=str(mail.get("status", "")),
        mail_required=mail.get("required") is True,
        hints=tuple(hints),
        pending=tuple(pending),
    )


def _describe(status: DomainStatus) -> str:
    text = f"still pending: {', '.join(status.still_pending()) or 'nothing'}"
    if status.pending:
        text += f"; records not yet verified: {', '.join(status.pending)}"
    if status.hints:
        text += f"; Clerk says: {' '.join(status.hints)}"
    return text


def wait_for_domain(context: Context, app_id: str, domain_id: str) -> None:
    """Ask Clerk to check DNS, then read the status every 15 seconds for up to 20 minutes.

    It ends when `DomainStatus.done`: the overall status, DNS, the certificates and, when Clerk
    requires it, mail are all complete (D184).

    Raises:
        ProviderRefused: The certificates are `failed`, with Clerk's hints.
        WaitingOnOwner: DNS is complete and the certificates stay `not_started`: no documented
            call starts them, so the owner MAY need the dashboard's "Deploy certificates".
        WaitingOnWorld: The limit passed.
    """
    _trigger_dns_check(context, app_id, domain_id)
    start = context.monotonic()
    not_started_since: float | None = None
    while True:
        status = read_status(context, app_id, domain_id)
        if status.done():
            context.out.line("Clerk's domain is complete: DNS, the certificates and mail.")
            return
        now = context.monotonic()
        if status.ssl == _FAILED:
            message = f"The domain's certificates failed: {_describe(status)}."
            raise ProviderRefused(CLERK, CERTIFICATES_STEP, message)
        if status.dns == _COMPLETE and status.ssl == _NOT_STARTED:
            not_started_since = now if not_started_since is None else not_started_since
            if now - not_started_since >= CERTIFICATE_START_GRACE_SECONDS:
                message = (
                    "Clerk's DNS is complete, but its certificates have not started. No"
                    " documented call starts them: in Clerk's dashboard, the production"
                    " instance's Domains page, choose Deploy certificates if it is offered, then"
                    " run the command again."
                )
                raise WaitingOnOwner(CERTIFICATES_STEP, message)
        else:
            not_started_since = None
        if now - start >= WAIT_LIMIT_SECONDS:
            minutes = WAIT_LIMIT_SECONDS // 60
            message = (
                f"Clerk's domain is not ready after {minutes} minutes: {_describe(status)}. Run"
                " the command again later; it takes up from here."
            )
            raise WaitingOnWorld(CERTIFICATES_STEP, message)
        context.sleep(POLL_SECONDS)


# ---- The configuration ------------------------------------------------------------------------


def _config_args(app_id: str, verb: str) -> list[str]:
    return ["config", verb, "--app", app_id, "--instance", "prod"]


def pull_config(context: Context, app_id: str) -> dict[str, object]:
    """Pull the production instance's four keys (`config pull --keys`), changing nothing."""
    keys = ",".join(WANTED_CONFIG)
    result = _call(context, [*_config_args(app_id, "pull"), "--keys", keys], step=CONFIG_STEP)
    return _object(
        _parse(result, step=CONFIG_STEP, what="config pull"),
        step=CONFIG_STEP,
        what="config pull",
    )


def _held(current: Mapping[str, object], key: str) -> Mapping[str, object]:
    found = current.get(key)
    return cast("Mapping[str, object]", found) if isinstance(found, dict) else {}


def _holds(held: object, wanted: object) -> bool:
    # The claims hold what is wanted when each wanted claim does; any other leaf, when equal.
    if isinstance(wanted, dict) and isinstance(held, dict):
        return all(held.get(name) == value for name, value in wanted.items())
    return held == wanted


def config_patch(current: Mapping[str, object]) -> dict[str, dict[str, object]]:
    """Return the patch: only `WANTED_CONFIG`'s leaves that differ, nested as the schema nests them.

    Args:
        current: The pulled configuration.

    Returns:
        The patch, empty when every leaf already holds what is wanted.
    """
    patch: dict[str, dict[str, object]] = {}
    for key, leaves in WANTED_CONFIG.items():
        held = _held(current, key)
        for leaf, wanted in leaves.items():
            if not _holds(held.get(leaf), wanted):
                patch.setdefault(key, {})[leaf] = wanted
    return patch


def extra_claims(current: Mapping[str, object]) -> list[str]:
    """Return the names of the session token's claims besides the wanted ones, sorted.

    A patch cannot remove one: Clerk's CLI sends only what differs within the payload's own keys
    (clerk/cli at 6bb1add, `commands/config/push.ts`, `collectChanges` in patch mode), and a patch
    "only modifies the fields you include" (`commands/config/README.md`).
    """
    claims = _held(current, "session").get(_CLAIMS)
    wanted = cast("Mapping[str, object]", WANTED_CONFIG["session"][_CLAIMS])
    if not isinstance(claims, dict):
        return []
    return sorted(str(name) for name in claims if name not in wanted)


def _leaves(patch: Mapping[str, Mapping[str, object]]) -> str:
    return ", ".join(f"{key}.{leaf}" for key, leaves in patch.items() for leaf in leaves)


def _extra_claims_message(extras: Sequence[str]) -> str:
    # The claims' names only, never their values.
    return (
        f"The session token's claims hold {', '.join(extras)} besides email and admin, which a"
        " patch cannot remove. Remove them in Clerk's dashboard, the production instance's"
        " Sessions page, Customize session token, then run the command again."
    )


def ensure_config(context: Context, app_id: str) -> None:
    """Patch the leaves that differ, read them back, and record `config_patched`.

    Raises:
        WaitingOnOwner: The session token holds a claim besides the wanted ones, which the owner
            removes in the dashboard; the other leaves are patched first.
        ProviderRefused: Clerk refused the patch, such as for want of a plan (D171), or a leaf
            does not hold what was asked once read back.
    """
    record = context.record(STAGE_NAME)
    current = pull_config(context, app_id)
    patch = config_patch(current)
    if patch:
        args = [*_config_args(app_id, "patch"), "--yes"]
        _call(context, args, step=CONFIG_STEP, stdin=json.dumps(patch))
        current = pull_config(context, app_id)
        left = config_patch(current)
        if left:
            message = (
                f"After the patch, these do not hold what was asked: {_leaves(left)}. The patch"
                f" asked for {json.dumps(left, sort_keys=True)}."
            )
            raise ProviderRefused(CLERK, CONFIG_STEP, message)
        context.out.line(f"Clerk's configuration patched: {_leaves(patch)}.")
    extras = extra_claims(current)
    if extras:
        raise WaitingOnOwner(CONFIG_STEP, _extra_claims_message(extras))
    if not patch:
        context.out.line("Clerk's configuration already holds what is wanted.")
    record[RECORD_CONFIG_PATCHED] = True


# ---- The values -------------------------------------------------------------------------------


def frontend_api_origin(domain: str) -> str:
    """Return the Frontend API's origin the web build and the API check (S1, S11)."""
    return f"https://clerk.{domain}"


def _check_origin(context: Context, domain: Domain) -> str:
    wanted = frontend_api_origin(context.values.domain)
    given = domain.frontend_api_url.rstrip("/")
    if given != wanted:
        message = (
            f"Its domain's frontend_api_url is {given}, not {wanted}, which the web build and the"
            " API check."
        )
        raise ProviderRefused(CLERK, VALUES_STEP, message)
    return wanted


def _check_publishable(context: Context, clerks: str | None) -> str:
    derived = clerk_keys.publishable_key(f"clerk.{context.values.domain}")
    if clerks is not None and clerks != derived:
        message = (
            f"The production instance's publishable key is {clerks}, but Clerk's rule gives"
            f" {derived} for clerk.{context.values.domain}."
        )
        raise ProviderRefused(CLERK, VALUES_STEP, message)
    return derived


def read_public_key(context: Context, origin: str) -> str:
    """Read the Frontend API's JWKS, with no credential and no redirect, and return its PEM.

    Raises:
        WaitingOnWorld: It could not be read, as while the domain is new, with the HTTP status.
        ProviderRefused: It answered, but not with one RSA signing key.
    """
    url = f"{origin}/.well-known/jwks.json"
    try:
        response = context.providers.http.get(url)
    except httpx.HTTPError as error:
        message = f"{url} could not be read ({type(error).__name__}). Run the command again later."
        raise WaitingOnWorld(JWKS_STEP, message) from None
    if response.status_code != _HTTP_OK:
        message = (
            f"{url} answered HTTP {response.status_code}, not 200. A new domain MAY take some"
            " minutes; run the command again later."
        )
        raise WaitingOnWorld(JWKS_STEP, message)
    try:
        document = response.json()
        if not isinstance(document, dict):
            message = "It is not a JSON object."
            raise TypeError(message)  # noqa: TRY301 - One refusal for every malformed answer.
        return clerk_keys.pem_from_jwks(cast("dict[str, object]", document))
    except (ValueError, TypeError) as error:
        message = f"Its JWKS at {url} is not one RSA signing key: {error}"
        raise ProviderRefused(CLERK, JWKS_STEP, message) from None


def _redirect_line(domain: str) -> str:
    return (
        "By hand: in Clerk's dashboard, the production instance's Account Portal, Redirects tab,"
        f" set the three fallbacks (after sign-up, after sign-in and after a logo click) each to"
        f" https://{domain}/."
    )


# ---- The stage --------------------------------------------------------------------------------


@dataclass
class ClerkStage:
    """`clerk`: the application, its production instance, DNS, configuration and four values."""

    name: str = STAGE_NAME
    summary: str = "Make the Clerk application and its production instance, and configure it."
    description: str = (
        "Make or find the Clerk application named ItineraryWatch <domain>, and its production"
        " instance on the domain, through Clerk's CLI "
        f"{CLERK_CLI_VERSION}, run as npx --yes clerk@{CLERK_CLI_VERSION}.\n"
        "Patch its configuration at once: invite-only sign-up, email and password sign-in, and"
        " the session token's claims. Then write Clerk's DNS records through the DNS writer, and"
        " wait for its DNS check, its certificates and its mail.\n"
        "Read the Frontend API's origin, the publishable key and the public key, and print the"
        " Account Portal's redirect fallbacks, which the owner sets by hand.\n"
        f"The owner signs in first, once, with: {CLERK_SIGN_IN}"
    )

    def check(self, context: Context) -> None:
        """Check that the CLI is signed in, and that a recorded application still exists.

        Raises:
            WaitingOnOwner: The CLI is not signed in (exit 5).
            CheckRefused: The recorded application is not in the account.
            ProviderRefused: Clerk refused.
        """
        applications = list_applications(context, step=SIGN_IN_STEP)
        recorded = context.record(STAGE_NAME).get(RECORD_APP_ID)
        if isinstance(recorded, str) and _find_recorded(applications, recorded) is None:
            raise CheckRefused(_gone_message(context))

    def plan(self, context: Context) -> list[str]:
        """Say what `run` would do, calling nothing."""
        domain = context.values.domain
        return [
            f"Check that Clerk's CLI, npx --yes clerk@{CLERK_CLI_VERSION}, is signed in.",
            f"Find or make the Clerk application {application_name(domain)}.",
            f"Find or make its production instance on {domain}.",
            (
                "Patch, only where they differ, auth_access_control.sign_up_mode, auth_email,"
                " auth_password and session.claims, then read them back."
            ),
            (
                "Write Clerk's DNS records through the DNS writer, DNS only, leaving those Clerk"
                " marks already_satisfied and a DMARC policy already in the zone."
            ),
            (
                f"Wait up to {WAIT_LIMIT_SECONDS // 60} minutes for Clerk's DNS, certificates and"
                f" mail, reading every {int(POLL_SECONDS)} seconds."
            ),
            (
                f"Read the Frontend API's origin, {frontend_api_origin(domain)}, derive the"
                " publishable key, and read the public key from its JWKS."
            ),
            "Print the Account Portal's redirect fallbacks, which the owner sets by hand.",
        ]

    def run(self, context: Context) -> None:
        """Do the stage; each step finds what an earlier run made.

        The configuration is patched as soon as the instance is found or made (D184), and the
        origin checked before any DNS write. A domain already complete has no record written
        and no DNS check asked for, since the writer MAY need to mint a token to write.
        """
        record = context.record(STAGE_NAME)
        app = _ensure_application(context)
        _, publishable = _ensure_instance(context, app)
        ensure_config(context, app.app_id)
        context.save()
        domain = read_domain(context, app.app_id)
        record[RECORD_DOMAIN_ID] = domain.domain_id
        context.save()
        origin = _check_origin(context, domain)
        if read_status(context, app.app_id, domain.domain_id).done():
            context.out.line("Clerk's domain is already complete; no DNS record is written.")
        else:
            write_dns_records(context, domain)
            wait_for_domain(context, app.app_id, domain.domain_id)
        record[RECORD_FRONTEND_API_ORIGIN] = origin
        record[RECORD_PUBLISHABLE_KEY] = _check_publishable(context, publishable)
        record[RECORD_PUBLIC_KEY_PEM] = read_public_key(context, origin)
        context.save()
        context.out.line("Clerk's production instance is configured; its values are recorded.")
        context.out.line(_redirect_line(context.values.domain))
        record[RECORD_REDIRECT_FALLBACKS_PRINTED] = True

    def state(self, context: Context) -> StageReport:
        """Say whether the stage is done, changing nothing; else name the first thing not done."""
        try:
            missing = _first_not_done(context)
        except (WaitingOnOwner, WaitingOnWorld) as waiting:
            missing = str(waiting)
        if missing is not None:
            return StageReport(self.name, StageState.NOT_DONE, missing)
        return StageReport(self.name, StageState.DONE)


# The values a finished run records; a run stopped before them, as at the JWKS, is not done.
_RECORDED_VALUES = (RECORD_FRONTEND_API_ORIGIN, RECORD_PUBLISHABLE_KEY, RECORD_PUBLIC_KEY_PEM)


def _application_not_done(context: Context, app_id: str) -> str | None:
    app = _find_recorded(list_applications(context), app_id)
    if app is None:
        return _gone_message(context)
    if app.production() is None:
        return "The Clerk application has no production instance yet."
    return None


def _config_not_done(context: Context, app_id: str) -> str | None:
    current = pull_config(context, app_id)
    left = config_patch(current)
    if left:
        return f"Clerk's configuration does not hold: {_leaves(left)}."
    extras = extra_claims(current)
    return _extra_claims_message(extras) if extras else None


def _domain_not_done(context: Context, app_id: str) -> str | None:
    domain = read_domain(context, app_id)
    status = read_status(context, app_id, domain.domain_id)
    return None if status.done() else f"Clerk's domain is not ready: {_describe(status)}."


def _first_not_done(context: Context) -> str | None:
    """Return what is first not done, in the order `run` does it, by reads only, or `None`."""
    record = context.record(STAGE_NAME)
    app_id = record.get(RECORD_APP_ID)
    if not isinstance(app_id, str):
        return "No Clerk application is recorded yet."
    for check in (_application_not_done, _config_not_done, _domain_not_done):
        found = check(context, app_id)
        if found is not None:
            return found
    unrecorded = [key for key in _RECORDED_VALUES if not record.get(key)]
    if unrecorded:
        return f"Clerk's values are not all recorded yet: {', '.join(unrecorded)}."
    return None


STAGE = ClerkStage()
