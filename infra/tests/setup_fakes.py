"""Fakes of the setup command's providers, for the stages' tests to build on (E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md, "Rules for every story":

- **No test MAY reach a provider** (D43, D45, D116, D167): no AWS, Cloudflare, Clerk or GitHub
  call, and no `aws`, `gh`, `clerk` or `npx` run. Every fake here answers in memory, and one that
  is asked something it was not given an answer for fails the test rather than reach anything.
- **A provider's answers MUST be written from its public documentation**, cited beside them in
  the test, never recorded from a real account.
- **Every value is `example.com`'s or plainly false**: no account id, ARN, token or address of
  anyone's.

What each fake stands for:

- `FakeRunner` is a `CommandRunner`: it records each call's arguments, standard input and
  environment, answers by the longest matching prefix of the arguments, and finds the tools it
  is given. `FakeGh` and `FakeClerk` give it answers in the shape `Gh` and `Clerk` call.
- `FakeCloudflare` is an `httpx.MockTransport` router answering in Cloudflare's v4 envelope.
- `FakeAws` hands out boto3 clients with `botocore.stub.Stubber` attached, under a session with
  static credentials that are no one's.
- `FakeClock` stands in for `World.sleep` and `World.monotonic`, and `FakeDnsWriter` for the DNS
  writer (`World.dns_writer_factory`).
"""

import json
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, override

import httpx
from boto3.session import Session
from botocore.stub import Stubber

from itinerarywatch_setup.providers import CLOUDFLARE_API_BASE, Clerk, CommandResult

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence

    from botocore.client import BaseClient

    from itinerarywatch_setup.stages import Context

# The static credentials every fake session holds: no one's, and refused by AWS if they ever
# reached it, which a stubbed client cannot.
FAKE_ACCESS_KEY = "testing"
FAKE_SECRET_KEY = "testing"  # noqa: S105 - A placeholder, never a real secret.
FAKE_SESSION_TOKEN = "testing"  # noqa: S105 - Likewise.
# The region the fakes use when a test gives none, the example instance's.
FAKE_REGION = "eu-west-1"


@dataclass(frozen=True)
class RecordedCall:
    """One call a `FakeRunner` was given.

    Attributes:
        args: The command and its arguments.
        stdin: What it was given on standard input.
        env: The environment given over the process's, if any.
    """

    args: tuple[str, ...]
    stdin: str | None
    env: dict[str, str] | None


type Answer = CommandResult | Callable[[RecordedCall], CommandResult]


@dataclass
class FakeRunner:
    """A `CommandRunner` that runs nothing: it answers from what a test gave it.

    Attributes:
        tools: The commands `which` finds, by name, each with a made-up path.
        calls: Every call, in order.
    """

    tools: dict[str, str] = field(default_factory=dict)
    calls: list[RecordedCall] = field(default_factory=list)
    _answers: list[tuple[tuple[str, ...], Answer]] = field(default_factory=list)

    def answer(
        self,
        prefix: Sequence[str],
        result: Answer | None = None,
        *,
        stdout: str = "",
        stderr: str = "",
        returncode: int = 0,
    ) -> None:
        """Answer every call whose arguments start with `prefix`.

        The longest matching prefix wins, and a later answer for the same prefix replaces the
        earlier one.

        Args:
            prefix: The arguments' start, such as `["gh", "auth", "status"]`.
            result: The answer, or a function of the call that gives one; else one is made of
                `stdout`, `stderr` and `returncode`.
            stdout: The answer's standard output.
            stderr: The answer's standard error.
            returncode: The answer's exit status.
        """
        key = tuple(prefix)
        given: Answer = (
            result
            if result is not None
            else CommandResult(returncode=returncode, stdout=stdout, stderr=stderr)
        )
        self._answers = [(known, answer) for known, answer in self._answers if known != key]
        self._answers.append((key, given))

    def run(
        self,
        args: Sequence[str],
        *,
        stdin: str | None = None,
        env: Mapping[str, str] | None = None,
    ) -> CommandResult:
        """Record the call and give the answer of its longest matching prefix.

        Raises:
            AssertionError: No answer matches, so that the test fails rather than guess.
        """
        call = RecordedCall(tuple(args), stdin, dict(env) if env is not None else None)
        self.calls.append(call)
        matches = [
            (known, answer) for known, answer in self._answers if call.args[: len(known)] == known
        ]
        if not matches:
            message = f"The fake runner has no answer for {list(call.args)!r}."
            raise AssertionError(message)
        _, answer = max(matches, key=lambda match: len(match[0]))
        return answer(call) if callable(answer) else answer

    def which(self, name: str) -> str | None:
        """Return the tool's made-up path, or `None` when the test gave none."""
        return self.tools.get(name)

    def calls_to(self, *prefix: str) -> list[RecordedCall]:
        """Return the calls whose arguments start with `prefix`."""
        return [call for call in self.calls if call.args[: len(prefix)] == prefix]


def with_tools(*names: str) -> FakeRunner:
    """Return a runner that finds each of `names` at a made-up path."""
    return FakeRunner(tools={name: f"/usr/local/bin/{name}" for name in names})


@dataclass
class FakeGh:
    """Answers for `gh`, in the shape `itinerarywatch_setup.providers.Gh` calls it."""

    runner: FakeRunner

    def api(self, path: str, payload: object, *, method: str = "GET") -> None:
        """Answer `gh api --method <method> <path>` with `payload` as its JSON."""
        self.runner.answer(["gh", "api", "--method", method, path], stdout=json.dumps(payload))

    def refuse(self, args: Sequence[str], words: str, *, returncode: int = 1) -> None:
        """Make `gh <args>` fail with `words` on standard error."""
        self.runner.answer(["gh", *args], stderr=words, returncode=returncode)

    def succeed(self, args: Sequence[str], stdout: str = "") -> None:
        """Make `gh <args>` succeed with `stdout`."""
        self.runner.answer(["gh", *args], stdout=stdout)

    def secret_calls(self) -> list[RecordedCall]:
        """Return each `gh secret set` call."""
        return self.runner.calls_to("gh", "secret", "set")


@dataclass
class FakeClerk:
    """Answers for Clerk's CLI, at its pinned command line, `npx --yes clerk@<version>` (D182)."""

    runner: FakeRunner

    def json(self, args: Sequence[str], payload: object) -> None:
        """Answer `npx --yes clerk@<version> <args>` with `payload` as its JSON output."""
        self.runner.answer(Clerk(self.runner).command(args), stdout=json.dumps(payload))

    def refuse(self, args: Sequence[str], words: str, *, returncode: int = 1) -> None:
        """Make `npx --yes clerk@<version> <args>` fail with `words` on standard error."""
        self.runner.answer(Clerk(self.runner).command(args), stderr=words, returncode=returncode)

    def calls(self) -> list[RecordedCall]:
        """Return each call of Clerk's CLI."""
        return self.runner.calls_to(*Clerk(self.runner).command([]))


@dataclass(frozen=True)
class CloudflareRequest:
    """One request `FakeCloudflare` was given.

    Attributes:
        method: The HTTP method.
        path: The path under the API's base, such as `/zones`.
        params: The query's parameters.
        authorization: The `Authorization` header, so that a test can check the bearer.
        body: The JSON body, or `None`.
    """

    method: str
    path: str
    params: dict[str, str]
    authorization: str | None
    body: object


def cloudflare_success(
    result: object, *, status: int = 200, result_info: Mapping[str, object] | None = None
) -> httpx.Response:
    """Return Cloudflare's success envelope around `result`, with `result_info` for a list.

    The envelope is Cloudflare's documented one
    (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/).
    """
    envelope: dict[str, object] = {"success": True, "errors": [], "messages": [], "result": result}
    if result_info is not None:
        envelope["result_info"] = dict(result_info)
    return httpx.Response(status, json=envelope)


def cloudflare_refusal(errors: Sequence[tuple[int, str]], *, status: int = 400) -> httpx.Response:
    """Return Cloudflare's refusal: `success` false and `errors`, each a code and a message."""
    envelope: dict[str, object] = {
        "success": False,
        "errors": [{"code": code, "message": message} for code, message in errors],
        "messages": [],
        "result": None,
    }
    return httpx.Response(status, json=envelope)


type CloudflareHandler = Callable[[httpx.Request], httpx.Response]
# One answer, a function of the request that gives one, or a queue of answers taken in order.
type CloudflareAnswer = (
    httpx.Response | CloudflareHandler | list[httpx.Response | CloudflareHandler]
)


@dataclass
class _Route:
    method: str
    path: str
    params: dict[str, str] | None
    answer: CloudflareAnswer


@dataclass
class FakeCloudflare:
    """Cloudflare's v4 API, answered in memory by method, path and, if given, query parameters.

    Every answer is Cloudflare's documented envelope, `{"success", "errors": [{"code",
    "message"}], "messages", "result"}`, with `result_info` on a list
    (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/).

    - **An answer MAY be a response, a function of the request, or a queue** of either, taken in
      order, so that pagination and polling can be faked; an emptied queue fails the test.
    - **A route MAY name query parameters**: it matches a request holding each of them, and a
      route naming more of them wins. A later route for the same method, path and parameters
      replaces the earlier one.
    - **A request no route matches fails the test**, rather than reach anything.

    Attributes:
        requests: Every request, in order.
    """

    requests: list[CloudflareRequest] = field(default_factory=list)
    _routes: list[_Route] = field(default_factory=list)

    def route(
        self,
        method: str,
        path: str,
        answer: CloudflareAnswer,
        *,
        params: Mapping[str, str] | None = None,
    ) -> None:
        """Answer `method` `path`, with `params` among its query's, by `answer`."""
        wanted = dict(params) if params is not None else None
        method = method.upper()
        self._routes = [
            known
            for known in self._routes
            if (known.method, known.path, known.params) != (method, path, wanted)
        ]
        self._routes.append(_Route(method, path, wanted, answer))

    def respond(  # noqa: PLR0913 - Cloudflare's envelope has this many parts.
        self,
        method: str,
        path: str,
        result: object,
        *,
        status: int = 200,
        result_info: Mapping[str, object] | None = None,
        params: Mapping[str, str] | None = None,
    ) -> None:
        """Answer `method` `path` with success and `result`."""
        response = cloudflare_success(result, status=status, result_info=result_info)
        self.route(method, path, response, params=params)

    def refuse(
        self,
        method: str,
        path: str,
        errors: Sequence[tuple[int, str]],
        *,
        status: int = 400,
        params: Mapping[str, str] | None = None,
    ) -> None:
        """Answer `method` `path` with `success` false and `errors`, each a code and message."""
        self.route(method, path, cloudflare_refusal(errors, status=status), params=params)

    def handle(self, request: httpx.Request) -> httpx.Response:
        """Record the request and give its route's answer.

        Raises:
            AssertionError: The request is not under the API's base, or has no answer left.
        """
        url = str(request.url.copy_with(query=None))
        if not url.startswith(CLOUDFLARE_API_BASE):
            message = f"The fake Cloudflare was asked for {url}, outside its API."
            raise AssertionError(message)
        path = url.removeprefix(CLOUDFLARE_API_BASE)
        params = dict(request.url.params)
        body = json.loads(request.content) if request.content else None
        self.requests.append(
            CloudflareRequest(
                method=request.method,
                path=path,
                params=params,
                authorization=request.headers.get("Authorization"),
                body=body,
            )
        )
        matches = [
            route
            for route in self._routes
            if route.method == request.method
            and route.path == path
            and all(params.get(key) == value for key, value in (route.params or {}).items())
        ]
        if not matches:
            message = f"The fake Cloudflare has no answer for {request.method} {path} {params}."
            raise AssertionError(message)
        route = max(matches, key=lambda match: len(match.params or {}))
        answer = route.answer
        if isinstance(answer, list):
            if not answer:
                message = f"The fake Cloudflare's answers for {request.method} {path} ran out."
                raise AssertionError(message)
            answer = answer.pop(0)
        return answer if isinstance(answer, httpx.Response) else answer(request)

    @property
    def transport(self) -> httpx.MockTransport:
        """The transport to give `Cloudflare` or `World.cloudflare_transport`."""
        return httpx.MockTransport(self.handle)


@dataclass
class FakeClock:
    """A clock whose `sleep` moves `monotonic` on at once, for `World.sleep` and `World.monotonic`.

    Attributes:
        now: The clock's time, in seconds.
        sleeps: Every wait asked for, in seconds, in order.
    """

    now: float = 0.0
    sleeps: list[float] = field(default_factory=list)

    def sleep(self, seconds: float) -> None:
        """Record the wait and move the clock on by it."""
        self.sleeps.append(seconds)
        self.now += seconds

    def monotonic(self) -> float:
        """Return the clock's time."""
        return self.now


@dataclass(frozen=True)
class DnsWrite:
    """One record `FakeDnsWriter` was asked to make."""

    name: str
    record_type: str
    content: str
    step: str


@dataclass
class FakeDnsWriter:
    """A `dns.DnsWriter` that records what it is asked, for `World.dns_writer_factory`.

    Attributes:
        writes: Every `ensure_record`, in order.
        deletes: The step of every `delete_own_records`, in order.
        records: The records it holds, by name and type, with their ids.
        others: The zone's TXT records the instance did not write, by name, which
            `delete_own_records` leaves.
        reads: The name and step of every `txt_records`, in order.
    """

    writes: list[DnsWrite] = field(default_factory=list)
    deletes: list[str] = field(default_factory=list)
    records: dict[tuple[str, str], tuple[str, str]] = field(default_factory=dict)
    others: dict[str, list[str]] = field(default_factory=dict)
    reads: list[tuple[str, str]] = field(default_factory=list)

    def ensure_record(self, name: str, record_type: str, content: str, *, step: str) -> str:
        """Record the write, and return the record's made-up id, the same each time."""
        self.writes.append(DnsWrite(name, record_type, content, step))
        key = (name, record_type)
        if key not in self.records or self.records[key][1] != content:
            self.records[key] = (f"fake-record-{len(self.records) + 1}", content)
        return self.records[key][0]

    def txt_records(self, name: str, *, step: str) -> tuple[str, ...]:
        """Record the read, and return the TXT records at `name`: others', then its own."""
        self.reads.append((name, step))
        own = self.records.get((name, "TXT"))
        return (*self.others.get(name, []), *([own[1]] if own is not None else []))

    def delete_own_records(self, *, step: str) -> int:
        """Record the delete, forget every record, and return how many there were."""
        self.deletes.append(step)
        deleted = len(self.records)
        self.records.clear()
        return deleted

    def factory(self, context: Context) -> FakeDnsWriter:
        """Return this writer, as `World.dns_writer_factory` would make one."""
        del context
        return self


class _StubbedSession(Session):
    """A boto3 session whose clients are `FakeAws`'s, each with its `Stubber`."""

    def __init__(self, fake: FakeAws, region: str) -> None:
        super().__init__(
            aws_access_key_id=FAKE_ACCESS_KEY,
            aws_secret_access_key=FAKE_SECRET_KEY,
            aws_session_token=FAKE_SESSION_TOKEN,
            region_name=region,
        )
        self._fake = fake
        self._region = region

    @override
    def client(  # type: ignore[override]  # boto3-stubs types it by each service's name.
        self, service_name: str, *args: object, **kwargs: object
    ) -> BaseClient:
        region = kwargs.get("region_name")
        return self._fake.client(service_name, region if isinstance(region, str) else self._region)


@dataclass
class FakeAws:
    """Hands out boto3 clients with `botocore.stub.Stubber` attached, one per service and region.

    Its `session_factory` takes `Aws`'s or `World.aws_session_factory`'s place: it records the
    profile it was asked for and makes a session with static credentials that are no one's, so
    that no profile, no credential and no metadata service is read. A client is made in the region
    it is asked for, `region` when none is. A stubbed client answers only what a test queued, and
    raises on anything else, so that no request leaves the process. `aws_files_isolated`, in
    `tests/conftest.py`, points boto3's configuration files at the null device besides.

    Attributes:
        region: The region a client is made in when none is asked for.
        profiles: The profile each session was asked for.
        stubbers: Each client's stubber, by its service and region.
    """

    region: str = FAKE_REGION
    profiles: list[str | None] = field(default_factory=list)
    stubbers: dict[tuple[str, str], Stubber] = field(default_factory=dict)
    _clients: dict[tuple[str, str], BaseClient] = field(default_factory=dict)

    def session_factory(self, **kwargs: object) -> Session:
        """Return a session whose clients are this fake's; the profile is recorded, not read."""
        profile = kwargs.get("profile_name")
        self.profiles.append(profile if isinstance(profile, str) else None)
        region = kwargs.get("region_name")
        return _StubbedSession(self, region if isinstance(region, str) else self.region)

    def client(self, service: str, region: str | None = None) -> BaseClient:
        """Return the service's client in `region`, its stubber attached and active."""
        key = (service, region or self.region)
        if key not in self._clients:
            session = Session(
                aws_access_key_id=FAKE_ACCESS_KEY,
                aws_secret_access_key=FAKE_SECRET_KEY,
                aws_session_token=FAKE_SESSION_TOKEN,
                region_name=key[1],
            )
            make: Callable[..., BaseClient] = session.client
            client = make(service, region_name=key[1])
            stubber = Stubber(client)
            stubber.activate()
            self._clients[key] = client
            self.stubbers[key] = stubber
        return self._clients[key]

    def stubber(self, service: str, region: str | None = None) -> Stubber:
        """Return the service's stubber in `region`, to queue answers on."""
        self.client(service, region)
        return self.stubbers[service, region or self.region]

    def assert_no_pending(self) -> None:
        """Fail if any queued answer was not asked for."""
        for stubber in self.stubbers.values():
            stubber.assert_no_pending_responses()
