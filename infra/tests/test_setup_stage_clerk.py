"""Tests of the `clerk` stage, with a fake of Clerk's pinned CLI (E0.10-T02-S04).

RFC 2119 keywords; the capitals are load-bearing. No test runs Clerk's CLI or `npx`, signs in or
reaches Clerk (D116, D165): every call of `npx --yes clerk@4.7.1` is answered by `ClerkWorld`
below, a small stateful stand-in for one Clerk account, through the `FakeRunner`. Each answer's
shape is written from Clerk's public documentation, cited beside it:

- CLI: the CLI's repository at 6bb1add, CLI 4.7.1, https://github.com/clerk/cli (its README and
  `packages/cli-core/src/commands/{apps,api,config,deploy}/README.md`; the agent-mode error,
  `packages/cli-core/src/cli-program.ts`, `outputJsonError`).
- PAPI: Clerk's Platform API specification, `platform/beta.yml` at `b6cf4ee`,
  https://github.com/clerk/openapi-specs/blob/main/platform/beta.yml.
- SCHEMA: Clerk's configuration schema, `$id` https://clerk.com/schemas/platform-config/2025-01-01,
  which Terry's `clerk config schema` gave (D180); only the fragment below is held here.

Every value is `example.com`'s or plainly false: the ids are made up, and the JWKS is made from a
key generated in the test.
"""

import base64
import copy
import io
import json
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any

import httpx
import pytest
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa

from itinerarywatch_setup.clerk_keys import publishable_key
from itinerarywatch_setup.errors import (
    CheckRefused,
    CommandError,
    ProviderRefused,
    WaitingOnOwner,
    WaitingOnWorld,
)
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import (
    CLERK_CLI_VERSION,
    CLERK_SIGN_IN,
    Aws,
    Cdk,
    Clerk,
    CommandResult,
    Gh,
    Providers,
    clerk_failure,
    http_client,
)
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stage_clerk import (
    CERTIFICATE_START_GRACE_SECONDS,
    POLL_SECONDS,
    STAGE,
    WAIT_LIMIT_SECONDS,
    WANTED_CONFIG,
    Application,
    config_patch,
    describe_instances,
    extra_claims,
)
from itinerarywatch_setup.stages import TOOLS, Context, StageState, load_stage
from tests.setup_fakes import FakeAws, FakeClock, FakeDnsWriter, FakeRunner, RecordedCall
from tests.setup_rig import assert_lines_capitalized, owner_values

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path

    from itinerarywatch_setup.providers import Cloudflare

DOMAIN = "example.com"
APP_ID = "app_example0000000000000000"
DEV_INSTANCE_ID = "ins_development00000000000000"
PROD_INSTANCE_ID = "ins_production000000000000000"
DOMAIN_ID = "dmn_example000000000000000000"
APP_NAME = f"ItineraryWatch {DOMAIN}"
ORIGIN = f"https://clerk.{DOMAIN}"
JWKS_URL = f"{ORIGIN}/.well-known/jwks.json"
# The pinned command line every call starts with (D182), and the mode the stage asks for.
PINNED = ("npx", "--yes", f"clerk@{CLERK_CLI_VERSION}")
AGENT = (*PINNED, "--mode", "agent")
# A plainly false secret key, which the creation's answer holds (PAPI, `PlatformCreateInstance`,
# `secret_key`): it MUST NOT reach the output or the record.
FAKE_SECRET_KEY = "sk_live_not-a-real-secret-key-0000"  # noqa: S105 - A placeholder.
# What `npx` writes about itself, echoing the command line with `--app` (D180).
NPM_NOTICE = f"npm notice Running clerk@{CLERK_CLI_VERSION} with --app {APP_ID}"
# The CLI's error when it is not signed in, as agent mode prints it on standard error (CLI,
# `src/lib/plapi.ts`, `getAuthToken`, and `cli-program.ts`, `outputJsonError`).
NOT_SIGNED_IN = json.dumps(
    {
        "error": {
            "code": "auth_required",
            "message": "Not authenticated. Run `clerk auth login` or set CLERK_PLATFORM_API_KEY",
        }
    }
)

# SCHEMA: the property definitions of the four keys the stage patches, trimmed to their types, from
# https://clerk.com/schemas/platform-config/2025-01-01 (D180). It is a fragment, never the whole.
SCHEMA_FRAGMENT: dict[str, dict[str, str]] = {
    "auth_access_control": {"sign_up_mode": "string"},
    "auth_email": {
        "immutable": "boolean",
        "required_for_sign_up": "boolean",
        "sign_in_strategies": "array",
        "used_for_sign_in": "boolean",
        "used_for_sign_up": "boolean",
        "verification_strategies": "array",
        "verify_at_sign_up": "boolean",
    },
    "auth_password": {
        "device_trust": "object",
        "enabled": "boolean",
        "min_length": "integer",
        "max_length": "integer",
        "required": "boolean",
    },
    "session": {"allowed_clock_skew": "integer", "claims": "object", "lifetime": "integer"},
}


def _base64url(number: int) -> str:
    # RFC 7518, 6.3.1.1: a big-endian integer in its fewest octets, base64url with no padding.
    octets = number.to_bytes((number.bit_length() + 7) // 8, "big")
    return base64.urlsafe_b64encode(octets).decode("ascii").rstrip("=")


_KEY = rsa.generate_private_key(public_exponent=65537, key_size=2048).public_key()
PEM = _KEY.public_bytes(
    serialization.Encoding.PEM, serialization.PublicFormat.SubjectPublicKeyInfo
).decode("ascii")
# The Frontend API's JWKS (https://clerk.com/docs/guides/sessions/manual-jwt-verification), made
# from the key generated above.
JWKS = {
    "keys": [
        {
            "kty": "RSA",
            "use": "sig",
            "alg": "RS256",
            "kid": "ins_test",
            "n": _base64url(_KEY.public_numbers().n),
            "e": _base64url(_KEY.public_numbers().e),
        }
    ]
}


def _target(
    host: str, value: str, record_type: str = "CNAME", disposition: str | None = None
) -> dict[str, object]:
    # PAPI, `PlatformDNSTarget`: `host` (the full name, as the CLI's BIND export writes it,
    # `commands/deploy/copy.ts`), `value`, `record_type`, `required` and, when available,
    # `automation_disposition`.
    target: dict[str, object] = {
        "host": host,
        "value": value,
        "record_type": record_type,
        "required": True,
    }
    if disposition is not None:
        target["automation_disposition"] = disposition
    return target


def default_targets() -> list[dict[str, object]]:
    """The records Clerk asks for on a production domain.

    As docs/setup-by-hand.md 5.1 lists them, and PAPI's `DNSStatus`.
    """
    return [
        _target(f"clerk.{DOMAIN}", "frontend-api.clerk.services", disposition="safe_to_create"),
        _target(f"accounts.{DOMAIN}", "accounts.clerk.services", disposition="safe_to_create"),
        _target(f"clkmail.{DOMAIN}", "mail.example.clerk.services", disposition="safe_to_create"),
        _target(f"clk._domainkey.{DOMAIN}", "dkim1.example.clerk.services"),
        _target(f"clk2._domainkey.{DOMAIN}", "dkim2.example.clerk.services"),
        _target(
            f"_dmarc.{DOMAIN}", "v=DMARC1; p=none;", record_type="TXT", disposition="safe_to_create"
        ),
    ]


def default_config() -> dict[str, Any]:
    """A new production instance's four keys at the SCHEMA's defaults, before the patch."""
    return {
        "auth_access_control": {"sign_up_mode": "public", "allowlist_enabled": False},
        "auth_email": {
            "used_for_sign_up": False,
            "used_for_sign_in": False,
            "required_for_sign_up": False,
            "verify_at_sign_up": False,
            "verification_strategies": [],
            "sign_in_strategies": ["email_code"],
            "immutable": False,
        },
        "auth_password": {
            "enabled": False,
            "required": False,
            "min_length": 15,
            "device_trust": {"enabled": True},
        },
        "session": {"claims": {}, "lifetime": 60, "allowed_clock_skew": 5},
    }


def wanted_config() -> dict[str, Any]:
    """The four keys once the patch holds: the defaults with D183's leaves over them."""
    config = default_config()
    for key, leaves in WANTED_CONFIG.items():
        config[key].update(copy.deepcopy(leaves))
    return config


def _changes(current: object, patch: object) -> bool:
    # CLI, `commands/config/push.ts`, `collectChanges` in patch mode: only the payload's own keys
    # are walked, so a key the configuration holds besides them is never a change.
    if isinstance(current, dict) and isinstance(patch, dict):
        return any(_changes(current.get(key), value) for key, value in patch.items())
    return current != patch


def _merge(into: dict[str, Any], patch: dict[str, Any]) -> None:
    # CLI, `config patch`: "Only the fields you include in the payload are modified": every object
    # is merged, `session.claims` too, so a claim the payload does not name stays.
    for key, value in patch.items():
        if isinstance(value, dict) and isinstance(into.get(key), dict):
            _merge(into[key], value)
        else:
            into[key] = copy.deepcopy(value)


def _ok(payload: object, *, stderr: str = NPM_NOTICE) -> CommandResult:
    return CommandResult(0, json.dumps(payload, indent=2), stderr)


def _api_ok(payload: object) -> CommandResult:
    # CLI, `commands/api/index.ts`, `printHeaders`: `--include` writes the status and the headers
    # on standard error; the body alone is on standard output.
    return _ok(payload, stderr=f"{NPM_NOTICE}\nHTTP 200\ncontent-type: application/json\n")


def _api_refused(status: int, code: str, message: str) -> CommandResult:
    # CLI, `commands/api/index.ts`: an `ApiError` prints the API's body (PAPI, `ClerkErrors`) on
    # standard output and exits 1; `--include` writes its status on standard error.
    body = {"errors": [{"code": code, "message": message}]}
    stderr = f"{NPM_NOTICE}\nHTTP {status}\ncontent-type: application/json\n"
    return CommandResult(1, json.dumps(body), stderr)


@dataclass
class ClerkWorld:
    """One Clerk account as the pinned CLI shows it, answering the fake runner, keeping state.

    Attributes:
        signed_in: Whether `clerk auth login` was run.
        apps: The applications, as `apps list --json` gives them.
        targets: The domain's `dns_targets`, read on each `GET .../domains`, or `None` to leave
            them out.
        domain_name: The production domain's name, or `None` for no domain listed.
        statuses: The domain's DNS and certificate states, one per status read; the last repeats.
        mail: Mail's state and whether Clerk requires it.
        overall: Clerk's overall status, if not the one DNS, the certificates and mail give.
        dns_check_status: The HTTP status `dns_check` answers.
        config: The production instance's configuration.
        patch_sticks: Whether a patch changes the configuration.
        patch_refusal: The CLI's error JSON a patch is refused with, if any.
        frontend_api_url: The domain's `frontend_api_url`.
        publishable: The production instance's publishable key.
        domain_reads: How many times the domains were read.
        encrypted: Whether the creation answers `encrypted_secret_key` in place of `secret_key`.
    """

    signed_in: bool = True
    apps: list[dict[str, Any]] = field(default_factory=list)
    targets: list[dict[str, object]] | None = field(default_factory=default_targets)
    domain_name: str | None = DOMAIN
    # A new domain starts not started; the check's first read finds it complete.
    statuses: list[tuple[str, str]] = field(
        default_factory=lambda: [("not_started", "not_started"), ("complete", "complete")]
    )
    mail: tuple[str, bool] = ("complete", True)
    overall: str | None = None
    dns_check_status: int = 200
    config: dict[str, Any] = field(default_factory=default_config)
    patch_sticks: bool = True
    patch_refusal: dict[str, object] | None = None
    frontend_api_url: str = ORIGIN
    publishable: str = field(default_factory=lambda: publishable_key(f"clerk.{DOMAIN}"))
    domain_reads: int = 0
    encrypted: bool = False

    def answer(self, call: RecordedCall) -> CommandResult:
        """Answer one call of `npx --yes clerk@4.7.1 --mode agent ...`."""
        assert call.args[: len(AGENT)] == AGENT, call.args
        args = list(call.args[len(AGENT) :])
        if not self.signed_in:
            return CommandResult(1, "", f"{NPM_NOTICE}\n{NOT_SIGNED_IN}\n")
        if args[:2] == ["apps", "list"]:
            # CLI, apps/README.md: `apps list --json`, each application with its secrets stripped.
            return _ok(self.apps)
        if args[:2] == ["apps", "create"]:
            return self._create_app(args[2])
        if args[0] == "api":
            assert args[-1] == "--include", args
            return self._api(args[:-1], call.stdin)
        if args[:2] == ["config", "pull"]:
            # CLI, config/README.md: `config pull --keys` gives those top-level keys as JSON.
            keys = args[args.index("--keys") + 1].split(",")
            return _ok({"config_version": 7, **{key: self.config[key] for key in keys}})
        if args[:2] == ["config", "patch"]:
            return self._patch(call.stdin)
        message = f"ClerkWorld has no answer for {args!r}."
        raise AssertionError(message)

    def production(self) -> dict[str, Any] | None:
        """Return the production instance, if there is one."""
        for app in self.apps:
            for instance in app["instances"]:
                if instance["environment_type"] == "production":
                    return dict(instance)
        return None

    def _create_app(self, name: str) -> CommandResult:
        # CLI, apps/README.md and `apps/create.ts`: the new application, fetched, secrets stripped
        # (PAPI, `PlatformApplicationResponse`); a new application has a development instance.
        app = {
            "application_id": APP_ID,
            "name": name,
            "instances": [
                {
                    "instance_id": DEV_INSTANCE_ID,
                    "environment_type": "development",
                    "publishable_key": "pk_test_ZXhhbXBsZS5hY2NvdW50cy5kZXYk",
                }
            ],
        }
        self.apps.append(app)
        return _ok(app)

    def _api(self, args: list[str], stdin: str | None) -> CommandResult:
        path = args[1]
        method = args[args.index("-X") + 1] if "-X" in args else "GET"
        base = f"/v1/platform/applications/{APP_ID}"
        if (method, path) == ("POST", f"{base}/instances"):
            return self._create_instance(stdin)
        if (method, path) == ("GET", f"{base}/domains"):
            self.domain_reads += 1
            # PAPI, `PlatformListApplicationDomainsResponse`: `data` and `total_count`.
            listed = self.production() is not None and self.domain_name is not None
            domains = [self._domain()] if listed else []
            return _api_ok({"data": domains, "total_count": len(domains)})
        if (method, path) == ("POST", f"{base}/domains/{DOMAIN_ID}/dns_check"):
            # PAPI, `PlatformTriggerDNSCheck`: 409 while a check runs or ran recently, with a
            # `ClerkErrors` body.
            status = self.dns_check_status
            if status == 200:  # noqa: PLR2004 - HTTP's OK.
                # PAPI, `PlatformDNSCheckResponse`: the status, the domain and the check's time.
                return _api_ok(
                    {**self._status(peek=True), "domain_id": DOMAIN_ID, "last_run_at": None}
                )
            return _api_refused(status, "conflict", "A check is running")
        if (method, path) == ("GET", f"{base}/domains/{DOMAIN_ID}/status"):
            return _api_ok(self._status())
        message = f"ClerkWorld has no API answer for {method} {path}."
        raise AssertionError(message)

    def _create_instance(self, stdin: str | None) -> CommandResult:
        assert stdin is not None
        body = json.loads(stdin)
        assert body == {"domain": DOMAIN, "environment_type": "production"}
        if self.production() is not None:
            # The deploy command's README, "PLAPI Lifecycle": 409 `production_instance_exists`.
            return _api_refused(409, "production_instance_exists", "Exists")
        self.apps[0]["instances"].append(
            {
                "instance_id": PROD_INSTANCE_ID,
                "environment_type": "production",
                "publishable_key": self.publishable,
            }
        )
        # PAPI, `PlatformCreateInstance`'s 201: the instance, its domain, and its secret key, or
        # the key encrypted (`PlatformEncryptedSecretKey`).
        secret = "encrypted_secret_key" if self.encrypted else "secret_key"
        return _api_ok(
            {
                "object": "instance",
                "id": PROD_INSTANCE_ID,
                "environment_type": "production",
                "active_domain": self._domain(),
                secret: FAKE_SECRET_KEY,
                "publishable_key": self.publishable,
                "created_at": 1765000000000,
                "updated_at": 1765000000000,
            }
        )

    def _domain(self) -> dict[str, object]:
        # PAPI, `PlatformDomainResponse`: `dns_targets` MAY be left out.
        domain: dict[str, object] = {
            "object": "domain",
            "id": DOMAIN_ID,
            "name": self.domain_name,
            "is_satellite": False,
            "is_provider_domain": False,
            "frontend_api_url": self.frontend_api_url,
            "accounts_portal_url": f"https://accounts.{DOMAIN}",
            "development_origin": "",
            "created_at": "2026-12-13T00:00:00Z",
            "updated_at": "2026-12-13T00:00:00Z",
        }
        if self.targets is not None:
            domain["dns_targets"] = copy.deepcopy(self.targets)
        return domain

    def _status(self, *, peek: bool = False) -> dict[str, object]:
        # PAPI, `PlatformDomainStatusResponse`: `dns` (`DNSStatus`), `ssl`, `mail`, `status`.
        if peek or len(self.statuses) == 1:
            dns, ssl = self.statuses[0]
        else:
            dns, ssl = self.statuses.pop(0)
        mail, mail_required = self.mail
        complete = (dns, ssl) == ("complete", "complete") and (
            mail == "complete" or not mail_required
        )
        hints = [{"code": "caa", "message": "A CAA record forbids the issuer."}]
        return {
            "status": self.overall or ("complete" if complete else "incomplete"),
            "dns": {
                "status": dns,
                "cnames": {
                    "clerk": {
                        "clerk_subdomain": "clerk",
                        "from": f"clerk.{DOMAIN}",
                        "to": "frontend-api.clerk.services",
                        "verified": dns == "complete",
                        "required": True,
                    }
                },
            },
            "ssl": {
                "status": ssl,
                "required": True,
                "failure_hints": hints if ssl == "failed" else None,
            },
            "mail": {"status": mail, "required": mail_required},
        }

    def _patch(self, stdin: str | None) -> CommandResult:
        # CLI, config/README.md: `config patch` reads its JSON on standard input.
        assert stdin is not None
        if self.patch_refusal is not None:
            return CommandResult(1, "", f"{NPM_NOTICE}\n{json.dumps(self.patch_refusal)}\n")
        patch = json.loads(stdin)
        if not _changes(self.config, patch):
            # CLI, `config/push.ts`: with nothing to change it sends nothing, says so on standard
            # error (`log.info`), and succeeds with no output.
            return CommandResult(0, "", f"{NPM_NOTICE}\nNo changes detected\n")
        if self.patch_sticks:
            _merge(self.config, patch)
        return _ok({"before": {}, "after": {}, "config_version": 8})


@dataclass
class Rig:
    """A context on the fakes, and what a test looks at."""

    world: ClerkWorld
    runner: FakeRunner
    dns: FakeDnsWriter
    clock: FakeClock
    context: Context
    stream: io.StringIO
    jwks_requests: list[httpx.Request]

    def output(self) -> str:
        """Return everything the stage printed."""
        return self.stream.getvalue()

    def clerk_args(self) -> list[tuple[str, ...]]:
        """Return each call's arguments after the pinned command line and the mode."""
        return [call.args[len(AGENT) :] for call in self.runner.calls]

    def record(self) -> dict[str, str | int | bool | None]:
        """Return the stage's record."""
        return self.context.record("clerk")


def _saved() -> SavedState:
    return SavedState(values=owner_values().to_json())


def _no_cloudflare() -> Cloudflare:
    message = "The clerk stage MUST NOT ask for the Cloudflare token itself."
    raise AssertionError(message)


def build(
    tmp_path: Path,
    world: ClerkWorld | None = None,
    *,
    jwks: httpx.Response | None = None,
    jwks_error: httpx.HTTPError | None = None,
    saved: SavedState | None = None,
) -> Rig:
    """Build a context whose Clerk is `world`, whose JWKS answers `jwks`, and fakes elsewhere."""
    world = world or ClerkWorld()
    runner = FakeRunner()
    runner.answer(AGENT, world.answer)
    requests: list[httpx.Request] = []

    def handle(request: httpx.Request) -> httpx.Response:
        requests.append(request)
        assert str(request.url) == JWKS_URL
        assert "authorization" not in request.headers
        if jwks_error is not None:
            raise jwks_error
        return jwks if jwks is not None else httpx.Response(200, json=JWKS)

    clock = FakeClock()
    dns = FakeDnsWriter()
    stream = io.StringIO()
    context = Context(
        values=owner_values(),
        saved=saved or _saved(),
        saved_path=tmp_path / ".itinerarywatch" / f"{DOMAIN}.json",
        providers=Providers(
            aws=Aws(None, "eu-west-1", FakeAws().session_factory),
            gh=Gh(runner),
            clerk=Clerk(runner),
            cdk=Cdk(runner),
            cloudflare=_no_cloudflare,
            http=http_client(httpx.MockTransport(handle)),
        ),
        dry_run=False,
        out=Reporter(stream),
        sleep=clock.sleep,
        monotonic=clock.monotonic,
        dns_writer_factory=dns.factory,
    )
    return Rig(world, runner, dns, clock, context, stream, requests)


def _stop(rig: Rig) -> CommandError:
    with pytest.raises(CommandError) as stop:
        STAGE.run(rig.context)
    return stop.value


def _assert_quiet(rig: Rig, extra: str = "") -> None:
    # D180: `npx`'s own lines, which echo `--app`, never reach the output; the secret key never.
    text = rig.output() + extra
    assert "npm notice" not in text
    for clerk_id in (APP_ID, DEV_INSTANCE_ID, PROD_INSTANCE_ID, DOMAIN_ID):
        assert clerk_id not in text, clerk_id
    assert FAKE_SECRET_KEY not in text
    assert FAKE_SECRET_KEY not in json.dumps(rig.record())
    assert_lines_capitalized(rig.output())


# ---- The pin, the tools and the frame ----------------------------------------------------------


def test_the_stage_is_found_by_the_runner_under_its_name() -> None:
    """`stages.py` finds `stage_clerk.STAGE` by name, in place of its placeholder."""
    assert load_stage("clerk", "A summary.", "E0.10-T02-S04") is STAGE
    assert STAGE.name == "clerk"


def test_clerk_is_not_a_tool_and_its_cli_is_pinned_through_npx() -> None:
    """D182: `clerk` leaves `TOOLS`; the CLI runs as `npx --yes clerk@4.7.1`, as Terry's schema."""
    assert TOOLS == ("aws", "gh", "node")
    assert CLERK_CLI_VERSION == "4.7.1"
    assert Clerk(FakeRunner()).command(["apps", "list"]) == [*PINNED, "apps", "list"]
    assert CLERK_SIGN_IN == "npx --yes clerk@4.7.1 auth login"


def test_the_description_names_the_pinned_sign_in() -> None:
    """D182: the stage's help names the sign-in in its pinned form."""
    assert CLERK_SIGN_IN in STAGE.description
    assert_lines_capitalized(STAGE.description)


def test_the_patch_holds_only_keys_the_schema_holds() -> None:
    """D180: no key the schema does not hold; D183: exactly the four keys' named leaves."""
    for key, leaves in WANTED_CONFIG.items():
        assert key in SCHEMA_FRAGMENT
        for leaf in leaves:
            assert leaf in SCHEMA_FRAGMENT[key], f"{key}.{leaf}"
    assert set(WANTED_CONFIG["session"]) == {"claims"}
    assert set(WANTED_CONFIG["auth_password"]) == {"enabled", "required"}
    assert "sign_in_strategies" not in WANTED_CONFIG["auth_email"]


# ---- `clerk_failure`: Clerk's words, never `npx`'s ---------------------------------------------


def test_a_failures_words_skip_npm_notice_lines() -> None:
    """D180: `npx` echoes the command line in `npm notice` lines; the last other line is used."""
    result = CommandResult(1, "", f"{NPM_NOTICE}\nerror: Something failed\n{NPM_NOTICE}\n")
    assert clerk_failure(result).words == "error: Something failed"
    assert clerk_failure(CommandResult(2, "", NPM_NOTICE)).words == "It exited with 2."


def test_a_failures_words_are_the_clis_json_error_first() -> None:
    """CLI, `outputJsonError`: `{"error": {"code", "message"}}` on standard error, in agent mode."""
    failure = clerk_failure(CommandResult(1, "", f"{NPM_NOTICE}\n{NOT_SIGNED_IN}\n"))
    assert failure.code == "auth_required"
    assert failure.words.startswith("Not authenticated.")


def test_a_failures_words_are_the_apis_error_body_from_clerk_api() -> None:
    """CLI, `commands/api/index.ts`: a refusal's body is on standard output (`ClerkErrors`)."""
    body = {"errors": [{"code": "c", "message": "Short", "long_message": "The long words."}]}
    failure = clerk_failure(CommandResult(1, json.dumps(body), NPM_NOTICE))
    assert (failure.code, failure.words) == ("c", "The long words.")


def test_the_frame_wrapper_refuses_with_clerks_words_only() -> None:
    """`Clerk.clerk` refuses with `clerk_failure`'s words, never `npx`'s lines."""
    runner = FakeRunner()
    runner.answer(PINNED, stderr=f"{NPM_NOTICE}\nerror: Nope\n", returncode=1)
    with pytest.raises(ProviderRefused) as stop:
        Clerk(runner).clerk(["whatever"])
    assert stop.value.words == "error: Nope"
    assert "npm notice" not in str(stop.value)


# ---- A first run, and runs again ---------------------------------------------------------------


def test_a_first_run_makes_everything_and_records_it(tmp_path: Path) -> None:
    """Every call of a first run, in order, with `--app`, telemetry off and no JSON argument.

    D184: the configuration is patched as soon as the instance is made, before any DNS write.
    """
    rig = build(tmp_path)
    STAGE.run(rig.context)
    base = f"/v1/platform/applications/{APP_ID}"
    app = ("--platform", "--app", APP_ID)
    post = ("-X", "POST", "--yes", "--include")
    keys = "auth_access_control,auth_email,auth_password,session"
    prod = ("--app", APP_ID, "--instance", "prod")
    assert rig.clerk_args() == [
        ("apps", "list", "--json"),
        ("apps", "create", APP_NAME, "--json"),
        ("api", f"{base}/instances", *app, *post),
        ("config", "pull", *prod, "--keys", keys),
        ("config", "patch", *prod, "--yes"),
        ("config", "pull", *prod, "--keys", keys),
        ("api", f"{base}/domains", *app, "--include"),
        ("api", f"{base}/domains/{DOMAIN_ID}/status", *app, "--include"),
        ("api", f"{base}/domains/{DOMAIN_ID}/dns_check", *app, *post),
        ("api", f"{base}/domains/{DOMAIN_ID}/status", *app, "--include"),
    ]
    for call in rig.runner.calls:
        assert call.args[: len(AGENT)] == AGENT
        assert call.env == {"CLERK_TELEMETRY_DISABLED": "1"}
        assert not any('"' in each or "{" in each for each in call.args)
        if call.args[len(AGENT) : len(AGENT) + 2] not in {("apps", "list"), ("apps", "create")}:
            assert "--app" in call.args
        assert "link" not in call.args
        assert "env" not in call.args
    assert rig.record() == {
        "app_id": APP_ID,
        "instance_id": PROD_INSTANCE_ID,
        "domain_id": DOMAIN_ID,
        "config_patched": True,
        "frontend_api_origin": ORIGIN,
        "publishable_key": publishable_key(f"clerk.{DOMAIN}"),
        "public_key_pem": PEM,
        "redirect_fallbacks_printed": True,
    }
    assert rig.world.config == wanted_config()
    assert [(write.name, write.record_type) for write in rig.dns.writes] == [
        (f"clerk.{DOMAIN}", "CNAME"),
        (f"accounts.{DOMAIN}", "CNAME"),
        (f"clkmail.{DOMAIN}", "CNAME"),
        (f"clk._domainkey.{DOMAIN}", "CNAME"),
        (f"clk2._domainkey.{DOMAIN}", "CNAME"),
        (f"_dmarc.{DOMAIN}", "TXT"),
    ]
    assert {write.step for write in rig.dns.writes} == {"clerk-dns"}
    assert rig.dns.reads == [(f"_dmarc.{DOMAIN}", "clerk-dns")]
    assert "DMARC policy written: TXT _dmarc.example.com." in rig.output()
    assert len(rig.jwks_requests) == 1
    _assert_quiet(rig)
    assert rig.context.saved_path.exists()


def test_the_first_patch_holds_only_the_leaves_that_differ(tmp_path: Path) -> None:
    """D183: the patch is exactly the differing leaves, nested; no sibling is ever sent."""
    rig = build(tmp_path)
    STAGE.run(rig.context)
    (patch_call,) = [call for call in rig.runner.calls if "patch" in call.args]
    assert patch_call.stdin is not None
    assert json.loads(patch_call.stdin) == WANTED_CONFIG


def test_the_redirect_fallbacks_are_printed_as_the_owners_step(tmp_path: Path) -> None:
    """D180: one "By hand:" line names the place and the three fallbacks, each the web app."""
    rig = build(tmp_path)
    STAGE.run(rig.context)
    (line,) = [line for line in rig.output().splitlines() if line.startswith("By hand:")]
    assert "Customization, then Account Portal, Redirects tab" in line
    assert "Redirects" in line
    for fallback in ("after sign-up", "after sign-in", "after a logo click"):
        assert fallback in line
    assert f"each to {DOMAIN}/ and without https://" in line
    assert "which each box already shows and refuses if typed." in line
    assert f"https://{DOMAIN}/" not in line


def test_a_run_again_with_everything_right_makes_and_patches_nothing(tmp_path: Path) -> None:
    """D167: run again, nothing is made, patched, written or checked, and the record is the same.

    A domain already complete has no DNS record written, read or checked, since the writer MAY
    mint a Cloudflare token to write.
    """
    rig = build(tmp_path)
    STAGE.run(rig.context)
    first = dict(rig.record())
    records = dict(rig.dns.records)
    writes, reads = len(rig.dns.writes), len(rig.dns.reads)
    rig.runner.calls.clear()
    STAGE.run(rig.context)
    args = rig.clerk_args()
    assert ("apps", "create", APP_NAME, "--json") not in args
    assert not any("-X" in each for each in args)
    assert not any(each[:2] == ("config", "patch") for each in args)
    assert rig.record() == first
    assert rig.dns.records == records
    assert (len(rig.dns.writes), len(rig.dns.reads)) == (writes, reads)
    assert "Clerk's configuration already holds what is wanted." in rig.output()
    assert "Clerk's domain is already complete; no DNS record is written." in rig.output()
    _assert_quiet(rig)


def test_an_application_of_the_name_is_found_not_made(tmp_path: Path) -> None:
    """With no record, the one application named `ItineraryWatch <domain>` is taken."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    assert ("apps", "create", APP_NAME, "--json") not in rig.clerk_args()
    assert rig.record()["app_id"] == APP_ID


def test_two_applications_of_the_name_are_refused_with_no_id(tmp_path: Path) -> None:
    """More than one application of the name: exit 3, each by its instances, never an id.

    D184: the owner renames all but one in Clerk's dashboard.
    """
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    world.apps[0]["instances"].append(
        {
            "instance_id": PROD_INSTANCE_ID,
            "environment_type": "production",
            "publishable_key": world.publishable,
        }
    )
    world.apps.append(
        {
            "application_id": "app_other",
            "name": APP_NAME,
            "instances": [
                {"instance_id": "ins_other", "environment_type": "development"},
            ],
        }
    )
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, CheckRefused)
    assert stop.code == ExitCode.REFUSED
    assert str(stop) == (
        f"2 Clerk applications are named {APP_NAME!r}: one with development and production"
        " instances, one with a development instance only. Rename all but one in Clerk's"
        " dashboard, then run the command again."
    )
    assert "app_other" not in str(stop)
    assert "ins_other" not in str(stop)
    assert "app_id" not in rig.record()
    _assert_quiet(rig, str(stop))
    assert_lines_capitalized(str(stop))


def test_an_application_is_described_by_its_instances_environments() -> None:
    """D184: development first, then production, then any other; none is said too.

    PAPI, `PlatformApplicationInstance`, documents only `development` and `production`; `staging`
    is made up, to show another would still be named.
    """

    def app(*environments: str) -> Application:
        instances = tuple((f"ins_{each}", each, None) for each in environments)
        return Application("app_example", APP_NAME, instances)

    assert describe_instances(app()) == "one with no instance"
    assert describe_instances(app("production")) == "one with a production instance only"
    assert describe_instances(app("production", "development")) == (
        "one with development and production instances"
    )
    assert describe_instances(app("staging", "production", "development")) == (
        "one with development, production and staging instances"
    )


def test_a_stopped_run_takes_up_from_the_record(tmp_path: Path) -> None:
    """A run stopped while waiting keeps its ids; the next one makes nothing again."""
    world = ClerkWorld(statuses=[("in_progress", "not_started")])
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert stop.code == ExitCode.WAITING_ON_WORLD
    assert rig.record()["app_id"] == APP_ID
    assert rig.record()["instance_id"] == PROD_INSTANCE_ID
    saved = SavedState.load(rig.context.saved_path)
    assert saved is not None
    assert saved.stages["clerk"]["app_id"] == APP_ID
    world.statuses = [("complete", "complete")]
    rig.runner.calls.clear()
    STAGE.run(rig.context)
    args = rig.clerk_args()
    assert ("apps", "create", APP_NAME, "--json") not in args
    assert not any("POST" in each and each[1].endswith("/instances") for each in args)
    assert rig.record()["config_patched"] is True


def test_an_instance_made_by_a_lost_answer_is_found_again(tmp_path: Path) -> None:
    """A 409 `production_instance_exists` on the create is not a failure: the list names it."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    rig = build(tmp_path, world)
    # The first list shows no production instance; by the create, one exists.
    world.apps[0]["instances"].append(
        {
            "instance_id": PROD_INSTANCE_ID,
            "environment_type": "production",
            "publishable_key": world.publishable,
        }
    )
    hidden = world.apps[0]["instances"].pop()
    original = world.answer

    def answer(call: RecordedCall) -> CommandResult:
        if "instances" in " ".join(call.args) and hidden not in world.apps[0]["instances"]:
            world.apps[0]["instances"].append(hidden)
        return original(call)

    rig.runner.answer(AGENT, answer)
    STAGE.run(rig.context)
    assert rig.record()["instance_id"] == PROD_INSTANCE_ID
    _assert_quiet(rig)


# ---- The DNS records ---------------------------------------------------------------------------


def test_each_disposition_is_kept(tmp_path: Path) -> None:
    """`already_satisfied` is left; `manual_resolution_required` stops with exit 5, naming it."""
    world = ClerkWorld()
    _targets(world)[1]["automation_disposition"] = "already_satisfied"
    _targets(world)[2]["automation_disposition"] = "manual_resolution_required"
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert stop.code == ExitCode.WAITING_ON_OWNER
    assert stop.step == "clerk-dns"
    assert f"clkmail.{DOMAIN}" in str(stop)
    assert "manual_resolution_required" in str(stop)
    written = [write.name for write in rig.dns.writes]
    assert f"accounts.{DOMAIN}" not in written
    assert f"clkmail.{DOMAIN}" not in written
    assert f"clerk.{DOMAIN}" in written
    assert f"already right, left as it is: accounts.{DOMAIN}" in rig.output()
    _assert_quiet(rig, str(stop))


DMARC_NAME = f"_dmarc.{DOMAIN}"


def _targets(world: ClerkWorld) -> list[dict[str, object]]:
    assert world.targets is not None
    return world.targets


def test_dmarc_with_none_in_the_zone_is_written_as_the_commands(tmp_path: Path) -> None:
    """D184: no `_dmarc` TXT in the zone, so Clerk's value is written, with no disposition too."""
    world = ClerkWorld()
    del _targets(world)[5]["automation_disposition"]
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    (write,) = [write for write in rig.dns.writes if write.name == DMARC_NAME]
    assert (write.record_type, write.content) == ("TXT", "v=DMARC1; p=none;")
    # Written through `ensure_record`, which marks it as the instance's: teardown removes it.
    assert (DMARC_NAME, "TXT") in rig.dns.records
    rig.dns.delete_own_records(step="teardown")
    assert rig.dns.txt_records(DMARC_NAME, step="teardown") == ()


def test_a_dmarc_policy_already_in_the_zone_is_left(tmp_path: Path) -> None:
    """D184: one `_dmarc` TXT starting `v=DMARC1`, whoever wrote it, is left as it is."""
    rig = build(tmp_path)
    rig.dns.others[DMARC_NAME] = ['"v=DMARC1; p=reject; rua=mailto:dmarc@example.com"']
    STAGE.run(rig.context)
    assert DMARC_NAME not in [write.name for write in rig.dns.writes]
    assert f"DMARC policy already in the zone, left as it is: {DMARC_NAME}." in rig.output()
    _assert_quiet(rig)


def test_another_txt_at_dmarc_is_exit_5_naming_it(tmp_path: Path) -> None:
    """D184: a `_dmarc` TXT that is not a DMARC policy stops the run, naming it; nothing written."""
    rig = build(tmp_path)
    rig.dns.others[DMARC_NAME] = ["some-verification=example"]
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert stop.code == ExitCode.WAITING_ON_OWNER
    assert stop.step == "clerk-dns"
    assert f"TXT {DMARC_NAME} some-verification=example" in str(stop)
    assert DMARC_NAME not in [write.name for write in rig.dns.writes]
    assert_lines_capitalized(str(stop))


def test_two_dmarc_policies_are_exit_5(tmp_path: Path) -> None:
    """RFC 7489, 6.6.3: with two policies a receiver applies neither, so the owner keeps one."""
    rig = build(tmp_path)
    rig.dns.others[DMARC_NAME] = ["v=DMARC1; p=none", "v=DMARC1; p=reject"]
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert "2 DMARC policies" in str(stop)


def test_a_txt_with_no_decision_is_not_written(tmp_path: Path) -> None:
    """S1: "an absent decision does not authorize a write"; a CNAME with none is written.

    The TXT record is made up: Clerk documents no TXT record but `_dmarc`.
    """
    world = ClerkWorld()
    _targets(world).append(_target(f"_made-up.{DOMAIN}", "made-up", record_type="TXT"))
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    written = [write.name for write in rig.dns.writes]
    assert f"_made-up.{DOMAIN}" not in written
    assert f"clk._domainkey.{DOMAIN}" in written
    assert "not written, since Clerk gave no decision" in rig.output()


def test_an_undocumented_disposition_is_exit_6(tmp_path: Path) -> None:
    """PAPI, `PlatformDNSTarget`: three dispositions; any other is refused, naming the record."""
    world = ClerkWorld()
    _targets(world)[0]["automation_disposition"] = "made_up_disposition"
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.step == "clerk-dns"
    assert "made_up_disposition" in str(stop)


@pytest.mark.parametrize("targets", [None, []], ids=["missing", "empty"])
def test_dns_targets_missing_or_empty_are_exit_4(
    tmp_path: Path, targets: list[dict[str, object]] | None
) -> None:
    """PAPI, `PlatformDomainResponse`: `dns_targets` MAY be left out; neither it nor [] is done."""
    rig = build(tmp_path, ClerkWorld(targets=targets))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert stop.step == "clerk-dns"
    assert rig.dns.writes == []


def test_no_domain_listed_is_exit_4(tmp_path: Path) -> None:
    """A production instance whose domain Clerk does not list yet: wait on the world."""
    rig = build(tmp_path, ClerkWorld(domain_name=None))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert stop.step == "clerk-dns"


def test_another_domain_is_exit_3(tmp_path: Path) -> None:
    """An application whose production domain is another one is refused, naming both."""
    rig = build(tmp_path, ClerkWorld(domain_name="example.net"))
    stop = _stop(rig)
    assert isinstance(stop, CheckRefused)
    assert "example.net" in str(stop)
    assert DOMAIN in str(stop)
    assert rig.dns.writes == []


def test_a_record_outside_the_zone_is_refused(tmp_path: Path) -> None:
    """A record Clerk asks for outside the domain is never written: exit 6."""
    world = ClerkWorld()
    _targets(world).append(
        _target("clerk.example.net", "x.clerk.services", disposition="safe_to_create")
    )
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert "clerk.example.net" in str(stop)


# ---- The wait ----------------------------------------------------------------------------------


def test_the_wait_past_its_limit_is_exit_4(tmp_path: Path) -> None:
    """Every 15 seconds for 20 minutes, then `WaitingOnWorld`, naming what is not verified."""
    world = ClerkWorld(statuses=[("in_progress", "not_started")])
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert stop.step == "clerk-certificates"
    assert set(rig.clock.sleeps) == {POLL_SECONDS}
    assert rig.clock.now >= WAIT_LIMIT_SECONDS
    assert rig.clock.now < WAIT_LIMIT_SECONDS + POLL_SECONDS
    assert "records not yet verified: clerk" in str(stop)
    assert "DNS (in_progress)" in str(stop)
    # D184: the configuration was patched before the wait, so sign-up is not left public.
    assert rig.record()["config_patched"] is True
    assert rig.world.config == wanted_config()
    args = rig.clerk_args()
    patched = args.index(next(each for each in args if each[:2] == ("config", "patch")))
    assert all(each[0] != "api" or "/domains" not in each[1] for each in args[:patched])


def test_the_wait_needs_the_overall_status_complete(tmp_path: Path) -> None:
    """D184: DNS and the certificates complete are not enough while Clerk's status is not."""
    rig = build(tmp_path, ClerkWorld(overall="incomplete"))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert "still pending: the overall status (incomplete)" in str(stop)


def test_the_wait_needs_mail_when_clerk_requires_it(tmp_path: Path) -> None:
    """D184: the invitation and the email code at sign-up need mail verified."""
    rig = build(tmp_path, ClerkWorld(mail=("in_progress", True), overall="incomplete"))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert "mail (in_progress)" in str(stop)
    done = build(tmp_path / "done", ClerkWorld(mail=("in_progress", False)))
    STAGE.run(done.context)
    assert done.record()["public_key_pem"] == PEM


def test_the_wait_ends_when_dns_and_the_certificates_complete(tmp_path: Path) -> None:
    """The status is read until both are complete."""
    world = ClerkWorld(
        statuses=[
            ("not_started", "not_started"),
            ("in_progress", "not_started"),
            ("complete", "in_process"),
            ("complete", "complete"),
        ]
    )
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    assert rig.clock.sleeps == [POLL_SECONDS, POLL_SECONDS]
    assert "Clerk's domain is complete: DNS, the certificates and mail." in rig.output()


def test_failed_certificates_are_exit_6_with_clerks_hints(tmp_path: Path) -> None:
    """A `failed` certificate state stops with Clerk's words."""
    world = ClerkWorld(statuses=[("complete", "failed")])
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert "A CAA record forbids the issuer." in str(stop)


def test_certificates_that_never_start_send_the_owner_to_the_dashboard(tmp_path: Path) -> None:
    """Research, "What stays by hand": no documented call starts them; exit 5."""
    world = ClerkWorld(statuses=[("complete", "not_started")])
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert "Deploy certificates" in str(stop)
    assert rig.clock.now >= CERTIFICATE_START_GRACE_SECONDS
    assert rig.clock.now < WAIT_LIMIT_SECONDS


def test_the_certificates_grace_restarts_when_their_state_moves(tmp_path: Path) -> None:
    """The 5 minutes count from when DNS is complete and the certificates not started, again."""
    reads = int(CERTIFICATE_START_GRACE_SECONDS // POLL_SECONDS)
    statuses = [("not_started", "not_started")]
    statuses += [("complete", "not_started")] * reads
    statuses += [("in_progress", "not_started"), ("complete", "not_started")]
    rig = build(tmp_path, ClerkWorld(statuses=statuses))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    # The run reads at 0, 15 and on; DNS leaves complete at 300, and is complete again at 315.
    restarted = CERTIFICATE_START_GRACE_SECONDS + POLL_SECONDS
    assert rig.clock.now == restarted + CERTIFICATE_START_GRACE_SECONDS


def test_a_dns_check_already_running_is_not_a_failure(tmp_path: Path) -> None:
    """PAPI, `PlatformTriggerDNSCheck`: a 409 means a check runs or ran recently."""
    rig = build(tmp_path, ClerkWorld(dns_check_status=409))
    STAGE.run(rig.context)
    assert "already running" in rig.output()
    _assert_quiet(rig)


def test_a_dns_check_refused_otherwise_is_exit_6(tmp_path: Path) -> None:
    """Any other status is Clerk's refusal, in its words."""
    rig = build(tmp_path, ClerkWorld(dns_check_status=400))
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert "A check is running" in str(stop)


# ---- The configuration -------------------------------------------------------------------------


def test_a_config_differing_in_one_key_is_patched_in_that_key_only(tmp_path: Path) -> None:
    """Only `auth_access_control.sign_up_mode` is sent when it alone differs."""
    world = ClerkWorld(config=wanted_config())
    world.config["auth_access_control"]["sign_up_mode"] = "public"
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    (patch_call,) = [call for call in rig.runner.calls if "patch" in call.args]
    assert patch_call.stdin is not None
    assert json.loads(patch_call.stdin) == {"auth_access_control": {"sign_up_mode": "restricted"}}
    assert world.config == wanted_config()


def test_a_patch_read_back_wrong_is_exit_6(tmp_path: Path) -> None:
    """A leaf that does not hold what was asked once read back stops the run, naming it."""
    rig = build(tmp_path, ClerkWorld(patch_sticks=False))
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.step == "clerk-config"
    assert "auth_access_control.sign_up_mode" in str(stop)
    assert rig.record().get("config_patched") is None


def test_a_plan_refusal_stops_with_clerks_words(tmp_path: Path) -> None:
    """D171: a 402 is Clerk's words and the step, with no fallback, and no `npm notice` line."""
    refusal: dict[str, object] = {
        "error": {
            "code": "unsupported_subscription_plan_features",
            "message": "Failed to push config (402): Your plan does not include this feature.",
        }
    }
    rig = build(tmp_path, ClerkWorld(patch_refusal=refusal))
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.words == "Failed to push config (402): Your plan does not include this feature."
    _assert_quiet(rig, str(stop))


def _claims() -> dict[str, object]:
    claims = WANTED_CONFIG["session"]["claims"]
    assert isinstance(claims, dict)
    return dict(claims)


def test_config_patch_compares_leaves_and_each_wanted_claim() -> None:
    """A sibling leaf is never sent; the claims are sent whole when a wanted one differs."""
    current = wanted_config()
    current["auth_password"]["min_length"] = 20
    assert config_patch(current) == {}
    current["session"]["claims"] = {**_claims(), "extra": "x"}
    assert config_patch(current) == {}
    assert extra_claims(current) == ["extra"]
    current["session"]["claims"] = {"email": "{{user.id}}", "extra": "x"}
    assert config_patch(current) == {"session": {"claims": _claims()}}


def test_the_fake_patch_merges_as_the_cli_does() -> None:
    """CLI, `collectChanges` and "only modifies the fields you include": a claim stays."""
    config = wanted_config()
    config["session"]["claims"] = {"email": "{{user.id}}", "extra": "x"}
    patch = {"session": {"claims": _claims()}}
    assert _changes(config, patch)
    _merge(config, patch)
    assert config["session"]["claims"] == {**_claims(), "extra": "x"}
    assert not _changes(config, patch)


def test_an_extra_claim_is_exit_5_naming_it_not_its_value(tmp_path: Path) -> None:
    """A patch cannot remove a claim: the owner removes it in the dashboard; nothing else waits."""
    world = ClerkWorld(config=wanted_config())
    world.config["session"]["claims"] = {**_claims(), "zeta": "{{user.zz}}", "alpha": "{{x.y}}"}
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert stop.code == ExitCode.WAITING_ON_OWNER
    assert stop.step == "clerk-config"
    assert "alpha, zeta" in str(stop)
    assert "{{user.zz}}" not in str(stop)
    assert "{{x.y}}" not in str(stop)
    assert "Sessions" in str(stop)
    assert "Customize session token" in str(stop)
    assert "refused" not in str(stop)
    assert not any(each[:2] == ("config", "patch") for each in rig.clerk_args())
    assert rig.dns.writes == []
    assert "config_patched" not in rig.record()
    assert_lines_capitalized(str(stop))


def test_an_extra_claim_waits_only_once_the_other_leaves_are_patched(tmp_path: Path) -> None:
    """D184: sign-up is made invite-only before the run stops for the claim."""
    world = ClerkWorld()
    world.config["session"]["claims"] = {"extra": "x"}
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert world.config["auth_access_control"]["sign_up_mode"] == "restricted"
    assert world.config["session"]["claims"] == {"extra": "x", **_claims()}
    assert "extra" in str(stop)


# ---- The values --------------------------------------------------------------------------------


def test_a_publishable_key_that_differs_is_exit_6_naming_both(tmp_path: Path) -> None:
    """The derived key and Clerk's MUST agree; both are public, so both are named."""
    other = publishable_key("clerk.example.net")
    rig = build(tmp_path, ClerkWorld(publishable=other))
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert other in str(stop)
    assert publishable_key(f"clerk.{DOMAIN}") in str(stop)


def test_a_frontend_api_url_that_differs_is_exit_6_naming_both(tmp_path: Path) -> None:
    """S1: the domain's `frontend_api_url` MUST be `https://clerk.<domain>`, checked before DNS."""
    rig = build(tmp_path, ClerkWorld(frontend_api_url="https://clerk.example.net"))
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert "https://clerk.example.net" in str(stop)
    assert ORIGIN in str(stop)
    assert rig.dns.writes == []
    assert rig.dns.reads == []
    assert not any("dns_check" in " ".join(each) for each in rig.clerk_args())


def test_a_jwks_not_served_yet_is_exit_4_with_the_status(tmp_path: Path) -> None:
    """A new domain's JWKS MAY not answer yet: wait on the world, naming the HTTP status."""
    rig = build(tmp_path, jwks=httpx.Response(404))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert stop.step == "clerk-jwks"
    assert "404" in str(stop)


def test_a_jwks_redirect_is_not_followed(tmp_path: Path) -> None:
    """The plain client follows no redirect: a 302 is not the key."""
    rig = build(tmp_path, jwks=httpx.Response(302, headers={"Location": "https://example.net/"}))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert "302" in str(stop)
    assert len(rig.jwks_requests) == 1


def test_a_jwks_not_reached_is_exit_4(tmp_path: Path) -> None:
    """A transport error is the world's: run again later, naming the error's kind only."""
    rig = build(tmp_path, jwks_error=httpx.ConnectError("Made up."))
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert "ConnectError" in str(stop)


@pytest.mark.parametrize(
    "response",
    [httpx.Response(200, text="<html>Not JSON</html>"), httpx.Response(200, json=[JWKS])],
    ids=["not-json", "not-an-object"],
)
def test_a_jwks_that_is_not_a_json_object_is_exit_6(
    tmp_path: Path, response: httpx.Response
) -> None:
    """The JWKS MUST be a JSON object; anything else is refused."""
    rig = build(tmp_path, jwks=response)
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.step == "clerk-jwks"


def test_a_jwks_with_two_keys_is_exit_6(tmp_path: Path) -> None:
    """A JWKS that is not one RSA signing key is refused."""
    two = {"keys": [JWKS["keys"][0], JWKS["keys"][0]]}
    rig = build(tmp_path, jwks=httpx.Response(200, json=two))
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED


# ---- The sign-in, `check`, `plan` and `state` -------------------------------------------------


def test_a_cli_not_signed_in_is_exit_5_naming_the_pinned_sign_in(tmp_path: Path) -> None:
    """D182: at once, exit 5, `npx --yes clerk@4.7.1 auth login`, and no `npm notice` line."""
    rig = build(tmp_path, ClerkWorld(signed_in=False))
    with pytest.raises(WaitingOnOwner) as stop:
        STAGE.check(rig.context)
    assert stop.value.code == ExitCode.WAITING_ON_OWNER
    assert stop.value.step == "clerk-sign-in"
    assert CLERK_SIGN_IN in str(stop.value)
    assert "npm notice" not in str(stop.value)
    # Only the pinned sign-in is named, never the CLI's own advice.
    assert "CLERK_PLATFORM_API_KEY" not in str(stop.value)
    assert "Run `clerk auth login`" not in str(stop.value)
    run_stop = _stop(build(tmp_path / "run", ClerkWorld(signed_in=False)))
    assert run_stop.code == ExitCode.WAITING_ON_OWNER
    assert len(rig.runner.calls) == 1


def test_check_reads_only(tmp_path: Path) -> None:
    """`check` lists the applications, and makes, patches and writes nothing."""
    rig = build(tmp_path)
    STAGE.check(rig.context)
    assert rig.clerk_args() == [("apps", "list", "--json")]
    assert rig.dns.writes == []
    assert not rig.context.saved_path.exists()


def _gone(tmp_path: Path, world: ClerkWorld | None = None) -> Rig:
    saved = _saved()
    saved.stages["clerk"] = {"app_id": "app_gone"}
    return build(tmp_path, world, saved=saved)


def test_check_refuses_a_recorded_application_that_is_gone(tmp_path: Path) -> None:
    """The record's application MUST still exist: exit 3, naming the saved file, never the id."""
    rig = _gone(tmp_path)
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(rig.context)
    assert "app_gone" not in str(stop.value)
    assert f"the saved file {rig.context.saved_path} records" in str(stop.value)
    assert_lines_capitalized(str(stop.value))


def test_a_run_whose_recorded_application_is_gone_is_exit_3(tmp_path: Path) -> None:
    """`run` finds it gone too, and makes nothing in its place."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - Another application, of the same name.
    rig = _gone(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, CheckRefused)
    assert "app_gone" not in str(stop)
    assert str(rig.context.saved_path) in str(stop)
    assert ("apps", "create", APP_NAME, "--json") not in rig.clerk_args()
    assert rig.record()["app_id"] == "app_gone"
    _assert_quiet(rig, str(stop))


# ---- A sign-in that expired, and answers that are not what Clerk documents --------------------


def _answering(rig: Rig, special: Callable[[list[str]], CommandResult | None]) -> None:
    # Answer a call by `special`, or else as the world does.
    original = rig.world.answer

    def answer(call: RecordedCall) -> CommandResult:
        found = special(list(call.args[len(AGENT) :]))
        return found if found is not None else original(call)

    rig.runner.answer(AGENT, answer)


def test_an_api_401_is_exit_5_naming_the_pinned_sign_in(tmp_path: Path) -> None:
    """`src/lib/errors.ts`, `isAuthError`: a 401 is the sign-in; `--include` shows `HTTP 401`.

    PAPI, `AuthenticationInvalid`: a `ClerkErrors` body; its code here is made up, since the
    specification names none.
    """
    rig = build(tmp_path)

    def special(args: list[str]) -> CommandResult | None:
        if args[0] == "api":
            return _api_refused(401, "made_up_code", "Unauthorized")
        return None

    _answering(rig, special)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert stop.step == "clerk-sign-in"
    assert CLERK_SIGN_IN in str(stop)
    _assert_quiet(rig, str(stop))


def test_a_cli_error_naming_401_is_exit_5(tmp_path: Path) -> None:
    """CLI, `outputJsonError`: an `ApiError` in agent mode names its status as "(401)"."""
    rig = build(tmp_path)
    error = {
        "error": {"code": "api_error", "message": "Failed to fetch config (401): Unauthorized"}
    }

    def special(args: list[str]) -> CommandResult | None:
        if args[:2] == ["config", "pull"]:
            return CommandResult(1, "", f"{NPM_NOTICE}\n{json.dumps(error)}\n")
        return None

    _answering(rig, special)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnOwner)
    assert stop.step == "clerk-sign-in"
    assert "(401)" not in str(stop)


def test_a_refusal_under_include_with_no_clerk_words_names_the_status(tmp_path: Path) -> None:
    """A body that is not `ClerkErrors` leaves a header last on standard error: name the status."""
    rig = build(tmp_path)

    def special(args: list[str]) -> CommandResult | None:
        if args[0] == "api" and args[1].endswith("/instances"):
            return CommandResult(1, "Bad gateway", f"{NPM_NOTICE}\nHTTP 502\nserver: made-up\n")
        return None

    _answering(rig, special)
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert stop.words == "It answered HTTP 502."


def test_an_instance_said_to_exist_but_not_listed_is_exit_4(tmp_path: Path) -> None:
    """A 409 `production_instance_exists` while the list still shows none: wait on the world."""
    rig = build(tmp_path)

    def special(args: list[str]) -> CommandResult | None:
        if args[0] == "api" and args[1].endswith("/instances"):
            return _api_refused(409, "production_instance_exists", "Exists")
        return None

    _answering(rig, special)
    stop = _stop(rig)
    assert isinstance(stop, WaitingOnWorld)
    assert stop.step == "clerk-instance"
    assert "instance_id" not in rig.record()


def test_cli_output_that_is_not_json_is_exit_6_and_not_repeated(tmp_path: Path) -> None:
    """An answer that is not JSON is refused, and never repeated, since it MAY hold a secret."""
    rig = build(tmp_path)

    def special(args: list[str]) -> CommandResult | None:
        if args[:2] == ["apps", "list"]:
            return CommandResult(0, f"Not JSON {FAKE_SECRET_KEY}", NPM_NOTICE)
        return None

    _answering(rig, special)
    stop = _stop(rig)
    assert isinstance(stop, ProviderRefused)
    assert "is not JSON" in str(stop)
    _assert_quiet(rig, str(stop))


def test_an_encrypted_secret_key_is_dropped_too(tmp_path: Path) -> None:
    """PAPI, `PlatformEncryptedSecretKey`: it is dropped as the secret key is (D168)."""
    rig = build(tmp_path, ClerkWorld(encrypted=True))
    STAGE.run(rig.context)
    _assert_quiet(rig)


def test_plan_calls_nothing(tmp_path: Path) -> None:
    """`plan` calls no provider and writes nothing."""
    rig = build(tmp_path)
    lines = STAGE.plan(rig.context)
    assert rig.runner.calls == []
    assert rig.jwks_requests == []
    assert any(CLERK_CLI_VERSION in line for line in lines)
    assert_lines_capitalized("\n".join(lines))


def test_state_is_done_after_a_run_and_reads_only(tmp_path: Path) -> None:
    """`state` reads the application, the domain's status and the configuration."""
    rig = build(tmp_path)
    assert STAGE.state(rig.context).state == StageState.NOT_DONE
    STAGE.run(rig.context)
    rig.runner.calls.clear()
    writes = len(rig.dns.writes)
    assert STAGE.state(rig.context).state == StageState.DONE
    args = rig.clerk_args()
    assert not any("-X" in each for each in args)
    assert not any(each[:2] == ("config", "patch") for each in args)
    assert len(rig.dns.writes) == writes


def test_state_names_the_first_thing_not_done(tmp_path: Path) -> None:
    """A configuration that no longer holds is named."""
    rig = build(tmp_path)
    STAGE.run(rig.context)
    rig.world.config["auth_password"]["enabled"] = False
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "auth_password.enabled" in report.detail


def test_state_when_not_signed_in_is_not_done_naming_the_sign_in(tmp_path: Path) -> None:
    """`state` changes nothing and does not stop `status`: it says what to do."""
    saved = _saved()
    saved.stages["clerk"] = {"app_id": APP_ID}
    rig = build(tmp_path, ClerkWorld(signed_in=False), saved=saved)
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert CLERK_SIGN_IN in report.detail


def test_state_after_a_run_stopped_at_the_jwks_is_not_done(tmp_path: Path) -> None:
    """A run stopped before the values are recorded is not done, though Clerk is."""
    rig = build(tmp_path, jwks=httpx.Response(404))
    _stop(rig)
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "public_key_pem" in report.detail


def test_state_for_an_application_gone_is_not_done_naming_the_file(tmp_path: Path) -> None:
    """The recorded application is gone: not done, naming the saved file and no id."""
    rig = _gone(tmp_path)
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert str(rig.context.saved_path) in report.detail
    assert "app_gone" not in report.detail


def test_state_with_no_production_instance_is_not_done(tmp_path: Path) -> None:
    """An application with a development instance only is not done."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    saved = _saved()
    saved.stages["clerk"] = {"app_id": APP_ID}
    report = STAGE.state(build(tmp_path, world, saved=saved).context)
    assert report.state == StageState.NOT_DONE
    assert "no production instance" in report.detail


def _made(tmp_path: Path, world: ClerkWorld) -> Rig:
    # A world whose application and production instance a run made, and a record naming them.
    rig = build(tmp_path, world)
    with pytest.raises(CommandError):
        STAGE.run(rig.context)
    return rig


def test_state_for_a_domain_not_ready_is_not_done(tmp_path: Path) -> None:
    """A domain whose DNS is not complete is not done, naming what is still pending."""
    rig = _made(tmp_path, ClerkWorld(statuses=[("in_progress", "not_started")]))
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "DNS (in_progress)" in report.detail


def test_state_for_a_domain_not_listed_yet_is_not_done(tmp_path: Path) -> None:
    """A domain Clerk does not list yet is not done, not unknown."""
    rig = _made(tmp_path, ClerkWorld(domain_name=None))
    report = STAGE.state(rig.context)
    assert report.state == StageState.NOT_DONE
    assert "no domain" in report.detail
