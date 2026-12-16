"""The providers the command calls, each behind a small wrapper that the stages use (D166, D168).

RFC 2119 keywords; the capitals are load-bearing. The command runs on the owner's computer with
the owner's own sign-ins (D116, D166): `aws` through boto3 and the owner's profile, `gh`, the
pinned CDK CLI, the pinned Clerk CLI, and Cloudflare's API with the token the owner gives.

- **No credential MAY pass through an argument list** (D168): a secret goes on a subprocess's
  standard input, and Cloudflare's token only into its request's `Authorization` header.
- **No secret MAY reach a message, a log or a repr** (D168).
- **A provider's refusal stops the command with its own words and the step** (D171), as
  `ProviderRefused`; no wrapper retries or falls back.
- **Every command runs with no shell**, so that no value is ever parsed by one.

The stages (E0.10-T02) fill in what they call through these; `tests/setup_fakes.py` holds the
fakes their tests build on.
"""

import json
import os
import re
import shutil
import subprocess
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Protocol, cast

import httpx
from boto3.session import Session

from itinerarywatch_setup.errors import CheckRefused, CommandError, ProviderRefused, UsageError

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence

    from botocore.client import BaseClient
    from mypy_boto3_acm import ACMClient
    from mypy_boto3_cloudformation import CloudFormationClient
    from mypy_boto3_dynamodb import DynamoDBClient
    from mypy_boto3_iam import IAMClient
    from mypy_boto3_lambda import LambdaClient
    from mypy_boto3_s3 import S3Client
    from mypy_boto3_service_quotas import ServiceQuotasClient
    from mypy_boto3_ses import SESClient
    from mypy_boto3_sesv2 import SESV2Client
    from mypy_boto3_sts import STSClient

# The CDK CLI's version, pinned. It MUST equal `CDK_CLI_VERSION` in `.github/workflows/deploy.yml`
# and `infra.yml`, and infra/README.md's "Pinned versions"; a test pins it.
CDK_CLI_VERSION = "2.1149.0"
# Clerk's CLI's version, pinned (D182), run through `npx` as the CDK CLI is: the version Terry's
# `clerk config schema` came from (D180). A change of it MUST come with `clerk config schema` run
# again and the `clerk` stage's patch checked against it, since the stage patches only keys that
# schema holds (D180, D183).
CLERK_CLI_VERSION = "4.7.1"
# How the owner signs Clerk's CLI in, at the same pin (D182); every message that asks for it
# names exactly this.
CLERK_SIGN_IN = f"npx --yes clerk@{CLERK_CLI_VERSION} auth login"
# The environment variable the owner MAY give the Cloudflare token in; else a hidden prompt (D168).
CLOUDFLARE_TOKEN_VARIABLE = "ITINERARYWATCH_CLOUDFLARE_TOKEN"  # noqa: S105 - A name, no token.
# Which token the owner makes by hand, and where Cloudflare's dashboard makes and deletes it, as
# Terry saw it (D220, D221; docs/research/cloudflare-tokens.md). Every message, plan line and
# prompt that names the token or the place MUST take them from here.
CLOUDFLARE_OWNER_TOKEN = "an Account API token holding only Account API Tokens, Edit"  # noqa: S105
CLOUDFLARE_TOKENS_PAGE = "Account settings, then Access management, then Account API tokens"
# Cloudflare's API's base (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/).
CLOUDFLARE_API_BASE = "https://api.cloudflare.com/client/v4"
# The account's id in a path, which a message has no need to print.
_ACCOUNT_IN_PATH = re.compile(r"^/accounts/[^/]+")
# Clerk's CLI sends no telemetry when this is set (docs/research/clerk-setup.md, S4).
CLERK_ENVIRONMENT = {"CLERK_TELEMETRY_DISABLED": "1"}
# `gh` asks nothing at a prompt, so that a run never hangs on one (D167).
GH_ENVIRONMENT = {"GH_PROMPT_DISABLED": "1"}
# The CDK CLI does not look for a newer version of itself.
CDK_ENVIRONMENT = {"CDK_DISABLE_VERSION_CHECK": "1"}
# The providers' names, as a refusal names them (D171).
GITHUB = "GitHub"
CLERK = "Clerk"
CLOUDFLARE = "Cloudflare"
CDK_CLI = "The CDK CLI"
# How long one request to Cloudflare, or the plain HTTP client's, MAY take, in seconds.
_HTTP_TIMEOUT = 30.0
_HTTP_OK_MIN = 200
_HTTP_OK_MAX = 299


@dataclass(frozen=True)
class CommandResult:
    """What a command gave back.

    Attributes:
        returncode: Its exit status.
        stdout: Its standard output, as text.
        stderr: Its standard error, as text.
    """

    returncode: int
    stdout: str
    stderr: str


class CommandRunner(Protocol):
    """Runs a command, with no shell; the tests' fakes take its place."""

    def run(
        self,
        args: Sequence[str],
        *,
        stdin: str | None = None,
        env: Mapping[str, str] | None = None,
    ) -> CommandResult:
        """Run `args`, give it `stdin`, with `env` over the process's environment."""
        ...

    def which(self, name: str) -> str | None:
        """Return the path of the command `name`, or `None` when it is not on the `PATH`."""
        ...


# The characters cmd.exe reads in a `.cmd` or `.bat` file's arguments, which Windows runs through
# it even with no shell: an argument holding one MUST NOT be passed (S2 of S01's review).
_CMD_SPECIAL_CHARACTERS = frozenset('%^&|<>"\r\n')
_CMD_SUFFIXES = (".cmd", ".bat")


def child_environment(env: Mapping[str, str] | None) -> dict[str, str]:
    """Return a command's environment: the process's, less the Cloudflare token, with `env` over it.

    The owner MAY give the token in `ITINERARYWATCH_CLOUDFLARE_TOKEN` (D168); it is the command's
    alone, and MUST NOT reach `gh`, `clerk`, `npx` or the CDK app.
    """
    inherited = {
        name: value for name, value in os.environ.items() if name != CLOUDFLARE_TOKEN_VARIABLE
    }
    return {**inherited, **(env or {})}


class SubprocessRunner:
    """The real runner: `subprocess.run` with no shell, in text mode (D168).

    - **A secret MUST be given as `stdin`, never in `args`.**
    - **The child never sees the Cloudflare token's variable** (`child_environment`).
    - **A command given no `stdin` reads an empty one**, so that a prompt never hangs a run.
    - **A `.cmd` or `.bat` file is refused an argument cmd.exe would read**, such as `%` or `"`:
      JSON and the like MUST go on standard input or in a file.
    """

    def run(
        self,
        args: Sequence[str],
        *,
        stdin: str | None = None,
        env: Mapping[str, str] | None = None,
    ) -> CommandResult:
        """Run `args` and return what it gave back; a non-zero status is not raised.

        The command's name is looked up on the `PATH` first, so that `npx` and `clerk`, which
        are `.cmd` files on Windows, run with no shell.

        Raises:
            CheckRefused: The command is not on the `PATH`.
            CommandError: An argument holds a character cmd.exe would read, for a `.cmd` or
                `.bat` file, or the command could not be started.
        """
        if not args:
            message = "No command was given to run."
            raise CommandError(message)
        executable = self.which(args[0])
        if executable is None:
            message = f"The command {args[0]} is not installed, or is not on the PATH."
            raise CheckRefused(message)
        if executable.lower().endswith(_CMD_SUFFIXES) and any(
            _CMD_SPECIAL_CHARACTERS.intersection(argument) for argument in args[1:]
        ):
            message = (
                f"An argument to {args[0]} holds a character that cmd.exe would read, such as % or"
                " a double quote; it MUST be given on standard input or in a file."
            )
            raise CommandError(message)
        try:
            completed = subprocess.run(  # noqa: S603 - No shell; the arguments are the command's own.
                [executable, *args[1:]],
                # With no `stdin`, the child reads an empty one; with one, `input` pipes it.
                stdin=subprocess.DEVNULL if stdin is None else None,
                input=stdin,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                env=child_environment(env),
                check=False,
            )
        except OSError as error:
            message = f"The command {args[0]} could not be started: {error.strerror or error}."
            raise CommandError(message) from None
        return CommandResult(
            returncode=completed.returncode, stdout=completed.stdout, stderr=completed.stderr
        )

    def which(self, name: str) -> str | None:
        """Return the path of the command `name`, or `None` when it is not on the `PATH`."""
        return shutil.which(name)


# The start of the lines `npx` writes about itself, which echo the whole command line, `--app`
# included (D180), and so MUST NOT reach the command's output (D184).
_NPM_NOTICE = "npm notice"


def _own_lines(text: str) -> list[str]:
    """Return the text's lines that are not `npx`'s own `npm notice` lines, stripped, none empty.

    The one place a refusal of a tool run through `npx` drops them (D184): `_words`, which the CDK
    CLI's refusals use, and `clerk_failure` both read through it.
    """
    lines = (line.strip() for line in text.splitlines())
    return [line for line in lines if line and not line.lower().startswith(_NPM_NOTICE)]


def _words(result: CommandResult) -> str:
    # What a command said when it failed: its standard error, else its output, else its status,
    # never a line of `npx`'s own.
    return (
        "\n".join(_own_lines(result.stderr))
        or "\n".join(_own_lines(result.stdout))
        or f"It exited with {result.returncode}."
    )


@dataclass(frozen=True)
class ClerkFailure:
    """What Clerk's CLI said when it failed: its error's code, if it gave one, and its words.

    Attributes:
        code: The CLI's or Clerk's error code, such as `auth_required`, or `None`.
        words: Clerk's message, which holds no line of `npx`'s own.
    """

    code: str | None
    words: str


def _clerk_error_line(line: str) -> ClerkFailure | None:
    # The CLI's own error in agent mode, one JSON line on standard error:
    # `{"error": {"code", "message", ...}}` (clerk/cli at 6bb1add, `cli-program.ts`,
    # `outputJsonError`).
    try:
        document = json.loads(line)
    except json.JSONDecodeError:
        return None
    error = document.get("error") if isinstance(document, dict) else None
    if not isinstance(error, dict) or not isinstance(error.get("message"), str):
        return None
    code = error.get("code")
    return ClerkFailure(code if isinstance(code, str) else None, error["message"])


def _clerk_api_errors(text: str) -> ClerkFailure | None:
    # A Clerk API's own error body, which `clerk api` prints on standard output when the API
    # refuses: `{"errors": [{"message", "long_message", "code"}]}` (Clerk's Platform API
    # specification, `ClerkErrors`; clerk/cli at 6bb1add, `commands/api/index.ts`).
    try:
        document = json.loads(text)
    except json.JSONDecodeError:
        return None
    errors = document.get("errors") if isinstance(document, dict) else None
    if not isinstance(errors, list) or not errors or not isinstance(errors[0], dict):
        return None
    first = errors[0]
    words = first.get("long_message") or first.get("message")
    if not isinstance(words, str) or not words:
        return None
    code = first.get("code")
    return ClerkFailure(code if isinstance(code, str) else None, words)


def clerk_failure(result: CommandResult) -> ClerkFailure:
    """Return Clerk's words for a failed call, never repeating a line of `npx`'s own (D180).

    In order: the CLI's JSON error on standard error; else the API's error body on standard
    output; else the last line of standard error that is not an `npm notice` line; else the exit
    status. `npx` echoes the whole command line in its `npm notice` lines, so standard error is
    never repeated whole.
    """
    lines = [line.strip() for line in result.stderr.splitlines() if line.strip()]
    for line in reversed(lines):
        found = _clerk_error_line(line)
        if found is not None:
            return found
    found = _clerk_api_errors(result.stdout.strip())
    if found is not None:
        return found
    own = _own_lines(result.stderr)
    if own:
        return ClerkFailure(None, own[-1])
    return ClerkFailure(None, f"It exited with {result.returncode}.")


class Gh:
    """GitHub's CLI, `gh`, with the owner's `gh auth login` (D168)."""

    def __init__(self, runner: CommandRunner) -> None:
        """Hold the runner every call goes through."""
        self.runner = runner

    def gh(
        self, args: Sequence[str], *, step: str = "github", stdin: str | None = None
    ) -> CommandResult:
        """Run `gh` with `args`.

        Raises:
            ProviderRefused: `gh` exited with a non-zero status; its words are the message.
        """
        result = self.runner.run(["gh", *args], stdin=stdin, env=GH_ENVIRONMENT)
        if result.returncode != 0:
            raise ProviderRefused(GITHUB, step, _words(result))
        return result

    def api(
        self,
        path: str,
        *,
        method: str = "GET",
        fields: Mapping[str, str] | None = None,
        body: object = None,
        step: str = "github",
    ) -> object:
        """Call GitHub's REST API through `gh api`, and return its JSON answer.

        Args:
            path: The endpoint, such as `repos/{owner}/{repo}`.
            method: The HTTP method.
            fields: String parameters, each given as `--raw-field key=value`.
            body: A JSON body, given on standard input with `--input -`, or `None`.
            step: The step, for a refusal's message.

        Returns:
            The answer's JSON, or `None` for an empty answer.

        Raises:
            ProviderRefused: `gh` refused, or its answer is not JSON.
        """
        args = ["api", "--method", method, path]
        for key, value in (fields or {}).items():
            args += ["--raw-field", f"{key}={value}"]
        stdin = None
        if body is not None:
            args += ["--input", "-"]
            stdin = json.dumps(body)
        result = self.gh(args, step=step, stdin=stdin)
        if not result.stdout.strip():
            return None
        try:
            return cast("object", json.loads(result.stdout))
        except json.JSONDecodeError:
            message = f"Its answer to {method} {path} is not JSON."
            raise ProviderRefused(GITHUB, step, message) from None

    def secret_set(self, name: str, value: str, repo: str, *, step: str = "github") -> None:
        """Set the repository secret `name` to `value`, given on standard input only (D168).

        `gh secret set` reads the value from standard input when no `--body` is given.
        """
        self.gh(["secret", "set", name, "--repo", repo], step=step, stdin=value)

    def __repr__(self) -> str:
        """Name the wrapper, and nothing it was given."""
        return "Gh()"


class Clerk:
    """Clerk's CLI at the pinned version, run through `npx`, with the owner's sign-in (D182).

    Every call has `CLERK_TELEMETRY_DISABLED=1` in its environment. The command never reads
    Clerk's secret key. **JSON and any other text with quotes MUST go on standard input or in a
    file, never as an argument**: on Windows `npx` is a `.cmd` file, whose arguments cmd.exe
    reads, and `SubprocessRunner` refuses such an argument. **A refusal's words are
    `clerk_failure`'s**, never `npx`'s standard error whole, which echoes the command line (D180).
    """

    def __init__(self, runner: CommandRunner) -> None:
        """Hold the runner every call goes through."""
        self.runner = runner

    def command(self, args: Sequence[str]) -> list[str]:
        """Return the whole command line for Clerk's CLI's `args`, at the pinned version."""
        return ["npx", "--yes", f"clerk@{CLERK_CLI_VERSION}", *args]

    def clerk(
        self, args: Sequence[str], *, step: str = "clerk", stdin: str | None = None
    ) -> CommandResult:
        """Run Clerk's CLI with `args`.

        Raises:
            ProviderRefused: It exited with a non-zero status; `clerk_failure`'s words are the
                message.
        """
        result = self.runner.run(self.command(args), stdin=stdin, env=CLERK_ENVIRONMENT)
        if result.returncode != 0:
            raise ProviderRefused(CLERK, step, clerk_failure(result).words)
        return result

    def json(self, args: Sequence[str], *, step: str = "clerk", stdin: str | None = None) -> object:
        """Run `clerk` with `args` and return its standard output's JSON.

        Raises:
            ProviderRefused: `clerk` refused, or its output is not JSON.
        """
        result = self.clerk(args, step=step, stdin=stdin)
        try:
            return cast("object", json.loads(result.stdout))
        except json.JSONDecodeError:
            message = "Its output is not JSON."
            raise ProviderRefused(CLERK, step, message) from None

    def __repr__(self) -> str:
        """Name the wrapper, and nothing it was given."""
        return "Clerk()"


class Cdk:
    """The CDK CLI at the pinned version, run through `npx` as the deploy runs it (D166).

    **JSON and any other text with quotes MUST go on standard input or in a file, never as an
    argument**: on Windows `npx` is a `.cmd` file, whose arguments cmd.exe reads, and
    `SubprocessRunner` refuses such an argument.
    """

    def __init__(self, runner: CommandRunner) -> None:
        """Hold the runner every call goes through."""
        self.runner = runner

    def command(self, args: Sequence[str]) -> list[str]:
        """Return the whole command line for the CDK CLI's `args`."""
        return ["npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}", *args]

    def cdk(
        self, args: Sequence[str], *, step: str = "cdk", env: Mapping[str, str] | None = None
    ) -> CommandResult:
        """Run the CDK CLI with `args`, with `env` over the process's environment.

        Raises:
            ProviderRefused: The CDK CLI exited with a non-zero status; its words are the message,
                without `npx`'s `npm notice` lines (D184).
        """
        result = self.runner.run(self.command(args), env={**CDK_ENVIRONMENT, **(env or {})})
        if result.returncode != 0:
            raise ProviderRefused(CDK_CLI, step, _words(result))
        return result

    def __repr__(self) -> str:
        """Name the wrapper, and nothing it was given."""
        return "Cdk()"


class Aws:
    """AWS through boto3, as the owner's profile (D168); the session is made on first use.

    The account guard (D168) is the `aws` stage's (E0.10-T02-S01), not this wrapper's.
    """

    def __init__(
        self,
        profile: str | None,
        region: str,
        session_factory: Callable[..., Session] = Session,
    ) -> None:
        """Hold the profile, the region and how to make a session; nothing is called yet."""
        self.profile = profile
        self.region = region
        self._session_factory = session_factory
        self._session: Session | None = None
        self._clients: dict[str, BaseClient] = {}

    @property
    def session(self) -> Session:
        """The boto3 session, made on first use with the profile and the region."""
        if self._session is None:
            self._session = self._session_factory(
                profile_name=self.profile, region_name=self.region
            )
        return self._session

    def client(self, name: str) -> BaseClient:
        """Return the client for the service `name` in the region, one per service."""
        if name not in self._clients:
            make: Callable[..., BaseClient] = self.session.client
            self._clients[name] = make(name, region_name=self.region)
        return self._clients[name]

    def acm(self) -> ACMClient:
        """Return ACM's client."""
        return cast("ACMClient", self.client("acm"))

    def cloudformation(self) -> CloudFormationClient:
        """Return CloudFormation's client."""
        return cast("CloudFormationClient", self.client("cloudformation"))

    def dynamodb(self) -> DynamoDBClient:
        """Return DynamoDB's client."""
        return cast("DynamoDBClient", self.client("dynamodb"))

    def iam(self) -> IAMClient:
        """Return IAM's client."""
        return cast("IAMClient", self.client("iam"))

    def lambda_(self) -> LambdaClient:
        """Return Lambda's client."""
        return cast("LambdaClient", self.client("lambda"))

    def s3(self) -> S3Client:
        """Return S3's client."""
        return cast("S3Client", self.client("s3"))

    def service_quotas(self) -> ServiceQuotasClient:
        """Return Service Quotas' client."""
        return cast("ServiceQuotasClient", self.client("service-quotas"))

    def ses(self) -> SESClient:
        """Return SES's client (its first API)."""
        return cast("SESClient", self.client("ses"))

    def sesv2(self) -> SESV2Client:
        """Return SES's client (its second API)."""
        return cast("SESV2Client", self.client("sesv2"))

    def sts(self) -> STSClient:
        """Return STS's client."""
        return cast("STSClient", self.client("sts"))

    def __repr__(self) -> str:
        """Name the profile and the region; a session holds no secret of its own here."""
        return f"Aws(profile={self.profile!r}, region={self.region!r})"


class Cloudflare:
    """Cloudflare's v4 API, with the token the owner gives, held in memory only (D168).

    Every answer is Cloudflare's envelope, `{"success", "errors", "messages", "result"}`
    (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/). The token is
    sent only as the bearer of each request's `Authorization` header, and never appears in a
    message or a repr.
    """

    def __init__(self, token: str, transport: httpx.BaseTransport | None = None) -> None:
        """Hold the token and make the HTTP client; nothing is called yet.

        Args:
            token: The owner's token.
            transport: The HTTP transport; the tests give a mock one, and `None` is the network.
        """
        self._token = token
        self._transport = transport
        self._client = httpx.Client(
            base_url=CLOUDFLARE_API_BASE,
            headers={"Authorization": f"Bearer {token}"},
            transport=transport,
            timeout=_HTTP_TIMEOUT,
        )

    def __repr__(self) -> str:
        """Name the API, and not the token."""
        return f"Cloudflare(base={CLOUDFLARE_API_BASE!r})"

    @property
    def transport(self) -> httpx.BaseTransport | None:
        """The HTTP transport this client was made with; `None` is the network."""
        return self._transport

    def with_token(self, token: str) -> Cloudflare:
        """Return a client for another token, over the same transport (E0.10-T02-S02, D181).

        The command's own tokens, which it mints with the owner's, are used through it, so that
        the tests' fake transport serves them too. The new token is held as this one is.
        """
        return Cloudflare(token, self._transport)

    def _scrubbed(self, text: str) -> str:
        # The token MUST NOT reach a message, even if an answer were to echo it.
        return text.replace(self._token, "<token>") if self._token else text

    def envelope(
        self,
        method: str,
        path: str,
        *,
        step: str,
        params: Mapping[str, str | int] | None = None,
        body: object = None,
    ) -> dict[str, object]:
        """Make one request and return Cloudflare's whole envelope, once it says success.

        Args:
            method: The HTTP method.
            path: The path under the API's base, such as `/zones`.
            step: The step, for a refusal's message.
            params: The query's parameters.
            body: A JSON body, or `None`.

        Returns:
            The envelope, with `result` and, for a list, `result_info`.

        Raises:
            ProviderRefused: Cloudflare answered with `success` false or a status that is not
                2xx, with its errors' messages; or an answer that is not its envelope.
            CommandError: Cloudflare's API could not be reached.
        """
        try:
            response = self._client.request(
                method, path, params=params, json=body if body is not None else None
            )
        except httpx.HTTPError as error:
            message = (
                f"Cloudflare's API could not be reached at the step {step}:"
                f" {type(error).__name__}: {self._scrubbed(str(error))}"
            )
            raise CommandError(message) from None
        try:
            document = response.json()
        except ValueError:
            document = None
        if not isinstance(document, dict):
            status = response.status_code
            shown = path_shown(path)
            words = f"Its answer to {method} {shown} is not its JSON envelope (HTTP {status})."
            raise ProviderRefused(CLOUDFLARE, step, words, status=status)
        ok = _HTTP_OK_MIN <= response.status_code <= _HTTP_OK_MAX
        if not ok or document.get("success") is not True:
            said = _cloudflare_messages(document)
            words = self._scrubbed(_cloudflare_words(document, response))
            raise ProviderRefused(
                CLOUDFLARE,
                step,
                words,
                status=response.status_code,
                said=self._scrubbed(said) if said else None,
            )
        return cast("dict[str, object]", document)

    def request(
        self,
        method: str,
        path: str,
        *,
        step: str,
        params: Mapping[str, str | int] | None = None,
        body: object = None,
    ) -> object:
        """Make one request and return the envelope's `result`; see `envelope`."""
        return self.envelope(method, path, step=step, params=params, body=body).get("result")

    def get(
        self, path: str, *, step: str = "cloudflare", params: Mapping[str, str | int] | None = None
    ) -> object:
        """`GET` `path` and return its `result`."""
        return self.request("GET", path, step=step, params=params)

    def post(self, path: str, *, step: str = "cloudflare", body: object = None) -> object:
        """`POST` `body` to `path` and return its `result`."""
        return self.request("POST", path, step=step, body=body)

    def put(self, path: str, *, step: str = "cloudflare", body: object = None) -> object:
        """`PUT` `body` to `path` and return its `result`."""
        return self.request("PUT", path, step=step, body=body)

    def patch(self, path: str, *, step: str = "cloudflare", body: object = None) -> object:
        """`PATCH` `path` with `body` and return its `result`."""
        return self.request("PATCH", path, step=step, body=body)

    def delete(self, path: str, *, step: str = "cloudflare") -> object:
        """`DELETE` `path` and return its `result`."""
        return self.request("DELETE", path, step=step)

    def close(self) -> None:
        """Close the HTTP client."""
        self._client.close()


def path_shown(path: str) -> str:
    """Return a Cloudflare path as a message gives it, its account's id replaced by a word (D92)."""
    return _ACCOUNT_IN_PATH.sub("/accounts/<account id>", path)


def _cloudflare_messages(document: Mapping[str, object]) -> str:
    # The errors' messages, joined, as Cloudflare wrote them; empty when it gave none.
    errors = document.get("errors")
    messages: list[str] = []
    if isinstance(errors, list):
        messages = [
            error["message"]
            for error in errors
            if isinstance(error, dict) and isinstance(error.get("message"), str)
        ]
    return "; ".join(messages)


def _cloudflare_words(document: Mapping[str, object], response: httpx.Response) -> str:
    # The errors' messages, joined, as Cloudflare wrote them; else the HTTP status.
    messages = _cloudflare_messages(document)
    if messages:
        return messages
    return f"HTTP {response.status_code} {response.reason_phrase}, with no error message."


def cloudflare_factory(
    environ: Mapping[str, str],
    prompt_secret: Callable[[str], str],
    transport: httpx.BaseTransport | None = None,
) -> Callable[[], Cloudflare]:
    """Return a function that gives the one Cloudflare client, asking for the token at first use.

    The token comes from `ITINERARYWATCH_CLOUDFLARE_TOKEN`, else a hidden prompt (D168), and is
    held in memory only.

    Raises:
        UsageError: (From the function returned.) No token was given.
    """
    made: list[Cloudflare] = []

    def cloudflare() -> Cloudflare:
        if not made:
            token = environ.get(CLOUDFLARE_TOKEN_VARIABLE) or prompt_secret(
                f"Cloudflare token ({CLOUDFLARE_OWNER_TOKEN}): "
            )
            token = token.strip()
            if not token:
                message = (
                    f"No Cloudflare token was given: set {CLOUDFLARE_TOKEN_VARIABLE}, or type it"
                    " at the prompt."
                )
                raise UsageError(message)
            made.append(Cloudflare(token, transport))
        return made[0]

    return cloudflare


def http_client(transport: httpx.BaseTransport | None) -> httpx.Client:
    """Return the plain HTTP client: no redirect followed, no credential, a timeout.

    Args:
        transport: The HTTP transport; the tests give a mock one, and `None` is the network.
    """
    return httpx.Client(transport=transport, follow_redirects=False, timeout=_HTTP_TIMEOUT)


@dataclass
class Providers:
    """Every provider a stage MAY call, made once for a run.

    Attributes:
        aws: AWS, through boto3.
        gh: GitHub's CLI.
        clerk: Clerk's CLI.
        cdk: The pinned CDK CLI.
        cloudflare: Cloudflare's API, made at first use, so that a run that needs no token asks
            for none.
        http: A plain HTTP client that follows no redirect, for public reads such as Clerk's
            JWKS (E0.10-T02-S04) and the deploy's 401 and 200 checks (E0.10-T03-S01). It MUST
            NOT be given a credential.
    """

    aws: Aws
    gh: Gh
    clerk: Clerk
    cdk: Cdk
    cloudflare: Callable[[], Cloudflare]
    http: httpx.Client = field(default_factory=lambda: http_client(None))

    @property
    def runner(self) -> CommandRunner:
        """The runner every command goes through, for the tools' check."""
        return self.gh.runner
