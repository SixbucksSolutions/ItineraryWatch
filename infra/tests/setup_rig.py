"""What the setup command's frame tests share: a world with no provider in it (E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. Nothing here MAY reach a network, a provider or
the owner's real home: every `World` has a temporary home, in-memory streams, a runner that runs
nothing and stages that only record that they were called. Every value is `example.com`'s or
plainly false.
"""

import io
import json
import re
from dataclasses import dataclass, field
from typing import TYPE_CHECKING

import httpx

from itinerarywatch_setup import dns, stages
from itinerarywatch_setup.cli import World, main
from itinerarywatch_setup.lookup import PACKAGE, optional_module
from itinerarywatch_setup.saved import SavedState, saved_path
from itinerarywatch_setup.stages import STAGE_NAMES, TOOLS, StageReport, StageState
from itinerarywatch_setup.values import OwnerValues
from tests.setup_fakes import (
    FakeAws,
    FakeClock,
    FakeCloudflare,
    FakeDnsWriter,
    FakeRunner,
    with_tools,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable, Mapping, Sequence
    from pathlib import Path
    from types import ModuleType

    import pytest

    from itinerarywatch_setup.stages import Context

# A plainly false Cloudflare token, given through the environment as D168 has the owner give one.
TOKEN = "not-a-real-token-0000"  # noqa: S105 - A placeholder, never a real token.
DOMAIN = "example.com"
# The flags that give the three required values; the address has capitals so that its lower-casing
# (D164) shows.
REQUIRED_FLAGS = [
    "--domain",
    DOMAIN,
    "--admin-email",
    "Admin@Example.com",
    "--aws-region",
    "eu-west-1",
]
STEP_NAMES = ("fake-one", "fake-two")
Event = tuple[str, str]


def hide_built_parts(monkeypatch: pytest.MonkeyPatch) -> None:
    """Make the frame see only its own placeholders: no stage, teardown step or DNS writer module.

    The frame's own tests use it, so that a story that adds `stage_<name>`, `teardown_<name>` or
    `dns_writer` (`lookup.py`) never changes what they test, and never makes them run that part's
    real check against a provider.
    """
    built_prefixes = tuple(
        f"{PACKAGE}.{prefix}"
        for prefix in (stages.STAGE_MODULE_PREFIX, stages.TEARDOWN_MODULE_PREFIX)
    )

    def frame_only(full_name: str) -> ModuleType | None:
        if full_name.startswith(built_prefixes) or full_name == dns.DNS_WRITER_MODULE:
            return None
        return optional_module(full_name)

    monkeypatch.setattr(stages, "optional_module", frame_only)
    monkeypatch.setattr(dns, "optional_module", frame_only)


def hide_other_stages(monkeypatch: pytest.MonkeyPatch, *kept: str) -> None:
    """Make the frame see only the stages named in `kept`, of those built, and the DNS writer.

    A story's test that runs `setup <stage>` through the command uses it, so that the check stage
    does not run another built stage's real check against a provider that test does not answer.
    """
    kept_modules = {f"{PACKAGE}.{stages.STAGE_MODULE_PREFIX}{name}" for name in kept}
    stage_prefix = f"{PACKAGE}.{stages.STAGE_MODULE_PREFIX}"

    def only_kept(full_name: str) -> ModuleType | None:
        if full_name.startswith(stage_prefix) and full_name not in kept_modules:
            return None
        return optional_module(full_name)

    monkeypatch.setattr(stages, "optional_module", only_kept)


def _no_http(request: httpx.Request) -> httpx.Response:
    message = f"A test MUST NOT reach the network: {request.method} {request.url}"
    raise AssertionError(message)


def owner_values(**changes: str | None) -> OwnerValues:
    """Return example values for every key, with `changes` over them."""
    given: dict[str, str | None] = {
        "domain": DOMAIN,
        "admin_email": "admin@example.com",
        "aws_region": "eu-west-1",
        "api_subdomain": "api",
        "sender_name": "summaries",
        "check_time": "09:00",
        "bootstrap_qualifier": "iwatch",
        "web_worker_name": "itinerarywatch-web",
        "aws_profile": None,
        **changes,
    }
    return OwnerValues(
        domain=str(given["domain"]),
        admin_email=str(given["admin_email"]),
        aws_region=str(given["aws_region"]),
        api_subdomain=str(given["api_subdomain"]),
        sender_name=str(given["sender_name"]),
        check_time=str(given["check_time"]),
        bootstrap_qualifier=str(given["bootstrap_qualifier"]),
        web_worker_name=str(given["web_worker_name"]),
        aws_profile=given["aws_profile"],
    )


class FakeStage:
    """A stage that records its `check` and `run` calls in a shared log, and may raise."""

    def __init__(
        self,
        name: str,
        log: list[Event],
        *,
        raises: Exception | None = None,
        state: StageState = StageState.DONE,
        action: Callable[[Context], None] | None = None,
    ) -> None:
        """Hold the stage's name, the shared log, the error `run` raises and the state it gives.

        `action`, if given, is what `run` does before it raises, such as a provider's call.
        """
        self.name = name
        self._action = action
        self.summary = f"Does the {name} step."
        self.description = f"The {name} stage's own paragraph of help, which a fake gives."
        self._log = log
        self._raises = raises
        self._state = state

    def check(self, context: Context) -> None:  # noqa: ARG002 - The stage's interface has it.
        """Record the check."""
        self._log.append((self.name, "check"))

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Return one line of plan, with the stage's name."""
        return [f"Would run the {self.name} stage."]

    def run(self, context: Context) -> None:
        """Record the run, then raise the error given, if any."""
        self._log.append((self.name, "run"))
        if self._action is not None:
            self._action(context)
        if self._raises is not None:
            raise self._raises

    def state(self, context: Context) -> StageReport:  # noqa: ARG002 - The interface has it.
        """Return the state given."""
        return StageReport(name=self.name, state=self._state, detail="")


@dataclass
class Rig:
    """A world and what a test looks at after a run."""

    world: World
    runner: FakeRunner
    cloudflare: FakeCloudflare
    clock: FakeClock
    dns: FakeDnsWriter
    home: Path
    log: list[Event] = field(default_factory=list)
    stdout: io.StringIO = field(default_factory=io.StringIO)
    stderr: io.StringIO = field(default_factory=io.StringIO)

    def output(self) -> str:
        """Return everything the command printed, standard output then standard error."""
        return self.stdout.getvalue() + self.stderr.getvalue()

    def ran(self) -> list[str]:
        """Return the names of the stages whose `run` was called, other than `check`'s."""
        return [name for name, kind in self.log if kind == "run" and name in STAGE_NAMES[1:]]

    def steps_run(self) -> list[str]:
        """Return the names of the teardown steps whose `run` was called."""
        return [name for name, kind in self.log if kind == "run" and name in STEP_NAMES]

    def saved_file(self, domain: str = DOMAIN) -> Path:
        """Return where the saved file for `domain` is."""
        return saved_path(domain, self.home)

    def saved(self, domain: str = DOMAIN) -> SavedState | None:
        """Return the saved state for `domain`, or `None`."""
        return SavedState.load(self.saved_file(domain))

    def result(self) -> dict[str, object]:
        """Return the one JSON object on standard output, which `--output json` MUST give."""
        value = json.loads(self.stdout.getvalue())
        assert isinstance(value, dict)
        return value


def make_rig(  # noqa: PLR0913 - Each is one thing a test varies.
    home: Path,
    *,
    raises: Mapping[str, Exception] | None = None,
    states: Mapping[str, StageState] | None = None,
    tools: Iterable[str] = TOOLS,
    fake_stages: bool = True,
    environ: Mapping[str, str] | None = None,
    actions: Mapping[str, Callable[[Context], None]] | None = None,
) -> Rig:
    """Build a world in `home`, with a fake stage for each name, unless `fake_stages` is false.

    `raises` gives the error a stage's `run` raises; `states` the state it reports; `actions`
    what its `run` does first. With `fake_stages` false, the world holds no stages, and so the
    command's own default ones. Cloudflare, the clock and the DNS writer are the rig's fakes.
    """
    runner = with_tools(*tools)
    cloudflare = FakeCloudflare()
    clock = FakeClock()
    dns = FakeDnsWriter()
    log: list[Event] = []
    stdout = io.StringIO()
    stderr = io.StringIO()

    def no_prompt(prompt: str) -> str:
        message = f"A test MUST NOT be asked for a secret: {prompt}"
        raise AssertionError(message)

    stages = None
    steps = None
    if fake_stages:
        stages = [
            FakeStage(
                name,
                log,
                raises=(raises or {}).get(name),
                state=(states or {}).get(name, StageState.DONE),
                action=(actions or {}).get(name),
            )
            for name in STAGE_NAMES
        ]
        steps = [FakeStage(name, log) for name in STEP_NAMES]
    world = World(
        home=home,
        environ={"ITINERARYWATCH_CLOUDFLARE_TOKEN": TOKEN, **(environ or {})},
        stdout=stdout,
        stderr=stderr,
        runner=runner,
        stages=stages,
        teardown_steps=steps,
        prompt_secret=no_prompt,
        # No test MAY reach AWS or the network: a stubbed session answers nothing it was not
        # given, and the plain HTTP client's transport fails the test.
        aws_session_factory=FakeAws().session_factory,
        http_transport=httpx.MockTransport(_no_http),
        cloudflare_transport=cloudflare.transport,
        sleep=clock.sleep,
        monotonic=clock.monotonic,
        dns_writer_factory=dns.factory,
    )
    return Rig(
        world=world,
        runner=runner,
        cloudflare=cloudflare,
        clock=clock,
        dns=dns,
        home=home,
        log=log,
        stdout=stdout,
        stderr=stderr,
    )


def invoke(rig: Rig, argv: Sequence[str]) -> int:
    """Run `main` in the rig's world and return its exit code.

    `main` MUST return, never exit, even for `--help` and argparse's usage errors: a `SystemExit`
    fails the test.
    """
    return int(main(list(argv), world=rig.world))


def assert_lines_capitalized(text: str) -> None:
    """Fail on a line of `text` that is a phrase and does not start with a capital (Terry's rule).

    A line MAY start with a digit, a flag, a path or a URL, and a bullet's dash is skipped.
    """
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith(("- ", "* ")):
            stripped = stripped[2:].lstrip()
        if not stripped:
            continue
        first = stripped[0]
        # A stage's or a tool's name is an identifier, and a label in a column (Terry's rule).
        label = re.split(r"\W", stripped)[0]
        assert (
            first.isupper()
            or first.isdigit()
            or first in "-/~"
            or stripped.startswith("https://")
            or label in (*STAGE_NAMES, *TOOLS)
        ), f"Lowercase line: {line!r}"
