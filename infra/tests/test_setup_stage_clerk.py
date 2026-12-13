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
    config_patch,
)
from itinerarywatch_setup.stages import TOOLS, Context, StageState, load_stage
from tests.setup_fakes import FakeAws, FakeClock, FakeDnsWriter, FakeRunner, RecordedCall
from tests.setup_rig import assert_lines_capitalized, owner_values

if TYPE_CHECKING:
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
    """The records Clerk asks for on a production domain (docs/setup.md 5.1, PAPI `DNSStatus`)."""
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


def _merge(into: dict[str, Any], patch: dict[str, Any]) -> None:
    # CLI, `config patch`: "Only the fields you include in the payload are modified".
    for key, value in patch.items():
        if isinstance(value, dict) and isinstance(into.get(key), dict) and key != "claims":
            _merge(into[key], value)
        else:
            into[key] = copy.deepcopy(value)


def _ok(payload: object, *, stderr: str = NPM_NOTICE) -> CommandResult:
    return CommandResult(0, json.dumps(payload, indent=2), stderr)


@dataclass
class ClerkWorld:
    """One Clerk account as the pinned CLI shows it, answering the fake runner, keeping state.

    Attributes:
        signed_in: Whether `clerk auth login` was run.
        apps: The applications, as `apps list --json` gives them.
        targets: The domain's `dns_targets`, read on each `GET .../domains`.
        dmarc_again: The `_dmarc` disposition on the second and later reads, if it changes.
        statuses: The domain's DNS and certificate states, one per status read; the last repeats.
        dns_check_status: The HTTP status `dns_check` answers.
        config: The production instance's configuration.
        patch_sticks: Whether a patch changes the configuration.
        patch_refusal: The CLI's error JSON a patch is refused with, if any.
        frontend_api_url: The domain's `frontend_api_url`.
        publishable: The production instance's publishable key.
        domain_reads: How many times the domains were read.
    """

    signed_in: bool = True
    apps: list[dict[str, Any]] = field(default_factory=list)
    targets: list[dict[str, object]] = field(default_factory=default_targets)
    dmarc_again: str | None = None
    statuses: list[tuple[str, str]] = field(default_factory=lambda: [("complete", "complete")])
    dns_check_status: int = 200
    config: dict[str, Any] = field(default_factory=default_config)
    patch_sticks: bool = True
    patch_refusal: dict[str, object] | None = None
    frontend_api_url: str = ORIGIN
    publishable: str = field(default_factory=lambda: publishable_key(f"clerk.{DOMAIN}"))
    domain_reads: int = 0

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
            return self._api(args, call.stdin)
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
            domains = [self._domain()] if self.production() is not None else []
            return _ok({"data": domains, "total_count": len(domains)})
        if (method, path) == ("POST", f"{base}/domains/{DOMAIN_ID}/dns_check"):
            # CLI, api/README.md: `--include` shows the status; PAPI, `PlatformTriggerDNSCheck`:
            # 409 while a check runs or ran recently, with a `ClerkErrors` body.
            assert "--include" in args
            status = self.dns_check_status
            if status == 200:  # noqa: PLR2004 - HTTP's OK.
                return CommandResult(0, "{}", f"{NPM_NOTICE}\nHTTP 200\n")
            body = {"errors": [{"code": "conflict", "message": "A check is running"}]}
            return CommandResult(1, json.dumps(body), f"{NPM_NOTICE}\nHTTP {status}\n")
        if (method, path) == ("GET", f"{base}/domains/{DOMAIN_ID}/status"):
            return _ok(self._status())
        message = f"ClerkWorld has no API answer for {method} {path}."
        raise AssertionError(message)

    def _create_instance(self, stdin: str | None) -> CommandResult:
        assert stdin is not None
        body = json.loads(stdin)
        assert body == {"domain": DOMAIN, "environment_type": "production"}
        if self.production() is not None:
            # The deploy command's README, "PLAPI Lifecycle": 409 `production_instance_exists`.
            error = {"errors": [{"code": "production_instance_exists", "message": "Exists"}]}
            return CommandResult(1, json.dumps(error), NPM_NOTICE)
        self.apps[0]["instances"].append(
            {
                "instance_id": PROD_INSTANCE_ID,
                "environment_type": "production",
                "publishable_key": self.publishable,
            }
        )
        # PAPI, `PlatformCreateInstance`'s 201: the instance, its domain, and its secret key.
        return _ok(
            {
                "object": "instance",
                "id": PROD_INSTANCE_ID,
                "environment_type": "production",
                "active_domain": self._domain(),
                "secret_key": FAKE_SECRET_KEY,
                "publishable_key": self.publishable,
                "created_at": 1765000000000,
                "updated_at": 1765000000000,
            }
        )

    def _domain(self) -> dict[str, object]:
        # PAPI, `PlatformDomainResponse`.
        targets = copy.deepcopy(self.targets)
        if self.domain_reads > 1 and self.dmarc_again is not None:
            for target in targets:
                if str(target["host"]).startswith("_dmarc."):
                    target["automation_disposition"] = self.dmarc_again
        return {
            "object": "domain",
            "id": DOMAIN_ID,
            "name": DOMAIN,
            "is_satellite": False,
            "is_provider_domain": False,
            "frontend_api_url": self.frontend_api_url,
            "accounts_portal_url": f"https://accounts.{DOMAIN}",
            "development_origin": "",
            "dns_targets": targets,
            "created_at": "2026-12-13T00:00:00Z",
            "updated_at": "2026-12-13T00:00:00Z",
        }

    def _status(self) -> dict[str, object]:
        # PAPI, `PlatformDomainStatusResponse`: `dns` (`DNSStatus`), `ssl`, `mail`, `status`.
        dns, ssl = self.statuses.pop(0) if len(self.statuses) > 1 else self.statuses[0]
        hints = [{"code": "caa", "message": "A CAA record forbids the issuer."}]
        return {
            "status": "complete" if (dns, ssl) == ("complete", "complete") else "incomplete",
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
            "mail": {"status": "complete", "required": True},
        }

    def _patch(self, stdin: str | None) -> CommandResult:
        # CLI, config/README.md: `config patch` reads its JSON on standard input.
        assert stdin is not None
        if self.patch_refusal is not None:
            return CommandResult(1, "", f"{NPM_NOTICE}\n{json.dumps(self.patch_refusal)}\n")
        if self.patch_sticks:
            _merge(self.config, json.loads(stdin))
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
    assert APP_ID not in rig.output()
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
    """Every call of a first run, in order, with `--app`, telemetry off and no JSON argument."""
    rig = build(tmp_path)
    STAGE.run(rig.context)
    base = f"/v1/platform/applications/{APP_ID}"
    app = ("--platform", "--app", APP_ID)
    keys = "auth_access_control,auth_email,auth_password,session"
    prod = ("--app", APP_ID, "--instance", "prod")
    assert rig.clerk_args() == [
        ("apps", "list", "--json"),
        ("apps", "create", APP_NAME, "--json"),
        ("api", f"{base}/instances", *app, "-X", "POST", "--yes"),
        ("api", f"{base}/domains", *app),
        ("api", f"{base}/domains", *app),
        ("api", f"{base}/domains/{DOMAIN_ID}/dns_check", *app, "-X", "POST", "--yes", "--include"),
        ("api", f"{base}/domains/{DOMAIN_ID}/status", *app),
        ("config", "pull", *prod, "--keys", keys),
        ("config", "patch", *prod, "--yes"),
        ("config", "pull", *prod, "--keys", keys),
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
    assert "Account Portal" in line
    assert "Redirects" in line
    for fallback in ("after sign-up", "after sign-in", "after a logo click"):
        assert fallback in line
    assert f"https://{DOMAIN}/" in line


def test_a_run_again_with_everything_right_makes_and_patches_nothing(tmp_path: Path) -> None:
    """D167: run again, nothing is made or patched, and the record is the same."""
    rig = build(tmp_path)
    STAGE.run(rig.context)
    first = dict(rig.record())
    records = dict(rig.dns.records)
    rig.runner.calls.clear()
    STAGE.run(rig.context)
    args = rig.clerk_args()
    assert ("apps", "create", APP_NAME, "--json") not in args
    assert not any("-X" in each and "instances" in each[1] for each in args if len(each) > 1)
    assert not any(each[:2] == ("config", "patch") for each in args)
    assert rig.record() == first
    assert rig.dns.records == records
    assert "Clerk's configuration already holds what is wanted." in rig.output()
    _assert_quiet(rig)


def test_an_application_of_the_name_is_found_not_made(tmp_path: Path) -> None:
    """With no record, the one application named `ItineraryWatch <domain>` is taken."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    assert ("apps", "create", APP_NAME, "--json") not in rig.clerk_args()
    assert rig.record()["app_id"] == APP_ID


def test_two_applications_of_the_name_are_refused_naming_them(tmp_path: Path) -> None:
    """More than one application of the name: exit 3, naming each, and nothing made."""
    world = ClerkWorld()
    world._create_app(APP_NAME)  # noqa: SLF001 - The world's own set-up.
    world.apps.append({"application_id": "app_other", "name": APP_NAME, "instances": []})
    rig = build(tmp_path, world)
    stop = _stop(rig)
    assert isinstance(stop, CheckRefused)
    assert stop.code == ExitCode.REFUSED
    assert APP_ID in str(stop)
    assert "app_other" in str(stop)
    assert "app_id" not in rig.record()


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
    world.targets[1]["automation_disposition"] = "already_satisfied"
    world.targets[2]["automation_disposition"] = "manual_resolution_required"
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


def test_dmarc_is_fetched_again_and_written_only_on_safe_to_create(tmp_path: Path) -> None:
    """S1: before `_dmarc` is written its decision is read again; a changed one is kept."""
    world = ClerkWorld(dmarc_again="already_satisfied")
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    assert world.domain_reads == 2  # noqa: PLR2004 - The first read and the fresh one.
    assert f"_dmarc.{DOMAIN}" not in [write.name for write in rig.dns.writes]


def test_a_txt_with_no_decision_is_not_written(tmp_path: Path) -> None:
    """S1: "an absent decision does not authorize a write"; a CNAME with none is written."""
    world = ClerkWorld()
    del world.targets[5]["automation_disposition"]
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    written = [write.name for write in rig.dns.writes]
    assert f"_dmarc.{DOMAIN}" not in written
    assert f"clk._domainkey.{DOMAIN}" in written
    assert "not written, since Clerk gave no decision" in rig.output()


def test_a_record_outside_the_zone_is_refused(tmp_path: Path) -> None:
    """A record Clerk asks for outside the domain is never written: exit 6."""
    world = ClerkWorld()
    world.targets.append(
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
    assert "clerk" in str(stop)
    assert "config_patched" not in rig.record()


def test_the_wait_ends_when_dns_and_the_certificates_complete(tmp_path: Path) -> None:
    """The status is read until both are complete."""
    world = ClerkWorld(
        statuses=[
            ("in_progress", "not_started"),
            ("complete", "in_process"),
            ("complete", "complete"),
        ]
    )
    rig = build(tmp_path, world)
    STAGE.run(rig.context)
    assert rig.clock.sleeps == [POLL_SECONDS, POLL_SECONDS]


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


def test_config_patch_compares_leaves_and_claims_whole() -> None:
    """A sibling leaf is never sent; extra claims make the claims differ."""
    current = wanted_config()
    current["auth_password"]["min_length"] = 20
    assert config_patch(current) == {}
    claims = WANTED_CONFIG["session"]["claims"]
    assert isinstance(claims, dict)
    current["session"]["claims"] = {**claims, "extra": "x"}
    assert config_patch(current) == {"session": {"claims": WANTED_CONFIG["session"]["claims"]}}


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
    """S1: the domain's `frontend_api_url` MUST be `https://clerk.<domain>`."""
    rig = build(tmp_path, ClerkWorld(frontend_api_url="https://clerk.example.net"))
    stop = _stop(rig)
    assert stop.code == ExitCode.PROVIDER_REFUSED
    assert "https://clerk.example.net" in str(stop)
    assert ORIGIN in str(stop)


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


def test_check_refuses_a_recorded_application_that_is_gone(tmp_path: Path) -> None:
    """The record's application MUST still exist: exit 3, naming it and what to do."""
    saved = _saved()
    saved.stages["clerk"] = {"app_id": "app_gone"}
    rig = build(tmp_path, saved=saved)
    with pytest.raises(CheckRefused) as stop:
        STAGE.check(rig.context)
    assert "app_gone" in str(stop.value)
    assert_lines_capitalized(str(stop.value))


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
