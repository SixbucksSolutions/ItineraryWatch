"""The providers' wrappers and the frame's parts for E0.10-T02, without reaching any provider.

RFC 2119 keywords; the capitals are load-bearing. These pin the review's rules for S01: the
Cloudflare token never reaches a child process; a child reads an empty standard input; a `.cmd`
file is refused an argument cmd.exe would read; the token is asked for once, and only when needed;
Cloudflare's unreachable API and its answers that are not its envelope stop the command; and the
parts a later story adds (stages, teardown steps, the DNS writer) are found by their module's name.
Every subprocess here is this test's own Python.
"""

import json
import sys
import types
from typing import TYPE_CHECKING

import httpx
import pytest

from itinerarywatch_setup.dns import NotBuiltDnsWriter, load_dns_writer_factory
from itinerarywatch_setup.errors import (
    CommandError,
    NotBuilt,
    ProviderRefused,
    UsageError,
    WaitingOnWorld,
)
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.providers import (
    CLOUDFLARE_TOKEN_VARIABLE,
    Cloudflare,
    SubprocessRunner,
    child_environment,
    cloudflare_factory,
    http_client,
)
from itinerarywatch_setup.stages import (
    NotBuiltStage,
    StageReport,
    StageState,
    default_stages,
    default_teardown_steps,
    load_stage,
)
from tests.setup_fakes import (
    FakeClock,
    FakeCloudflare,
    FakeDnsWriter,
    cloudflare_refusal,
    cloudflare_success,
)
from tests.setup_rig import REQUIRED_FLAGS, TOKEN, hide_built_parts, invoke, make_rig

if TYPE_CHECKING:
    from pathlib import Path

    from itinerarywatch_setup.stages import Context

SECRET = "not-a-real-secret-0003"  # noqa: S105 - A placeholder, never a real secret.
_SHOW_TOKEN = f"import os; print(os.environ.get({CLOUDFLARE_TOKEN_VARIABLE!r}, 'absent'))"


class _CmdRunner(SubprocessRunner):
    """The real runner, but every command is found as a Windows `.cmd` file."""

    def which(self, name: str) -> str | None:
        return f"C:\\tools\\{name}.CMD"


def test_the_cloudflare_token_never_reaches_a_child_process(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """D168: the token is the command's alone, given no `env` or given one."""
    monkeypatch.setenv(CLOUDFLARE_TOKEN_VARIABLE, TOKEN)
    runner = SubprocessRunner()
    bare = runner.run([sys.executable, "-I", "-c", _SHOW_TOKEN])
    given = runner.run([sys.executable, "-I", "-c", _SHOW_TOKEN], env={"EXTRA": "1"})
    assert bare.stdout.strip() == "absent"
    assert given.stdout.strip() == "absent"
    assert CLOUDFLARE_TOKEN_VARIABLE not in child_environment(None)
    assert child_environment({"EXTRA": "1"})["EXTRA"] == "1"


def test_a_child_given_no_stdin_reads_an_empty_one() -> None:
    """A prompt in a child gets end of file at once, rather than hang the run."""
    script = "import sys; print(repr(sys.stdin.read()))"
    result = SubprocessRunner().run([sys.executable, "-I", "-c", script])
    assert result.stdout.strip() == "''"


def test_a_childs_undecodable_output_is_replaced_not_raised() -> None:
    """Text that is not UTF-8 is replaced, so that a provider's odd byte stops nothing."""
    script = "import sys; sys.stdout.buffer.write(bytes([0xff, 0x41]))"
    result = SubprocessRunner().run([sys.executable, "-I", "-c", script])
    assert result.stdout == "\ufffdA"


@pytest.mark.parametrize(
    "argument", ['{"a": 1}', "100%", "a^b", "a&b", "a|b", "a<b", "a>b", "a\nb"]
)
def test_a_cmd_file_is_refused_an_argument_cmd_would_read(argument: str) -> None:
    """S2: cmd.exe reads a `.cmd` file's arguments, so such an argument is refused, unnamed."""
    with pytest.raises(CommandError) as stop:
        _CmdRunner().run(["clerk", "config", "patch", argument])
    assert "clerk" in str(stop.value)
    assert argument not in str(stop.value)


def test_cloudflare_factory_prefers_the_environment_and_asks_once() -> None:
    """D168: the variable wins over the prompt; the token is stripped; one client is made."""
    asked: list[str] = []

    def prompt(text: str) -> str:
        asked.append(text)
        return f"  {SECRET}  "

    from_environment = cloudflare_factory({CLOUDFLARE_TOKEN_VARIABLE: TOKEN}, prompt)
    assert from_environment() is from_environment()
    assert asked == []
    from_prompt = cloudflare_factory({}, prompt)
    first = from_prompt()
    assert from_prompt() is first
    assert len(asked) == 1
    assert asked[0][:1].isupper()
    assert first._token == SECRET  # noqa: SLF001 - The stripped token is the point.


def test_an_empty_cloudflare_token_is_a_usage_error_and_exit_2(tmp_path: Path) -> None:
    """No token, given or typed, stops the run as the owner's mistake."""
    with pytest.raises(UsageError):
        cloudflare_factory({}, lambda _: "   ")()

    def need_token(context: Context) -> None:
        context.providers.cloudflare()

    rig = make_rig(tmp_path, actions={"cloudflare": need_token}, environ={})
    rig.world.environ = {}
    rig.world.prompt_secret = lambda _: ""
    assert invoke(rig, ["setup", *REQUIRED_FLAGS]) == ExitCode.USAGE


def test_cloudflare_unreachable_is_a_failure_with_no_token() -> None:
    """A transport error stops the command with its words and the step, and no token."""

    def unreachable(request: httpx.Request) -> httpx.Response:
        message = f"Connection refused for {request.headers['Authorization']}"
        raise httpx.ConnectError(message, request=request)

    cloudflare = Cloudflare(TOKEN, httpx.MockTransport(unreachable))
    with pytest.raises(CommandError) as stop:
        cloudflare.get("/zones", step="zone")
    assert not isinstance(stop.value, ProviderRefused)
    assert stop.value.code == ExitCode.FAILED
    assert "ConnectError" in str(stop.value)
    assert "zone" in str(stop.value)
    assert TOKEN not in str(stop.value)


def test_an_answer_that_is_not_cloudflares_envelope_is_a_refusal() -> None:
    """A page of HTML, or JSON that is not an object, is not Cloudflare's envelope."""
    fake = FakeCloudflare()
    fake.route("GET", "/zones", httpx.Response(502, text="<html>Bad gateway</html>"))
    fake.route("GET", "/accounts", httpx.Response(200, json=["not", "an", "envelope"]))
    cloudflare = Cloudflare(TOKEN, fake.transport)
    for path in ("/zones", "/accounts"):
        with pytest.raises(ProviderRefused, match="envelope"):
            cloudflare.get(path)


def test_the_fake_cloudflare_matches_parameters_and_takes_a_queue_in_order() -> None:
    """S8: pagination and polling can be faked: a route by parameters, answers taken in order."""
    fake = FakeCloudflare()
    fake.respond("GET", "/zones", [{"name": "other.example"}])
    fake.respond("GET", "/zones", [{"name": "example.com"}], params={"name": "example.com"})
    fake.route(
        "GET",
        "/zones/z/dns_records",
        [
            cloudflare_success([], result_info={"page": 1}),
            lambda request: cloudflare_success([{"page": request.url.params["page"]}]),
        ],
    )
    fake.route("POST", "/zones/z/purge_cache", cloudflare_refusal([(1, "Made up.")]))
    cloudflare = Cloudflare(TOKEN, fake.transport)
    assert cloudflare.get("/zones", params={"name": "example.com"}) == [{"name": "example.com"}]
    assert cloudflare.get("/zones") == [{"name": "other.example"}]
    assert cloudflare.get("/zones/z/dns_records", params={"page": 1}) == []
    assert cloudflare.get("/zones/z/dns_records", params={"page": 2}) == [{"page": "2"}]
    with pytest.raises(AssertionError, match="ran out"):
        cloudflare.get("/zones/z/dns_records")
    with pytest.raises(ProviderRefused, match=r"Made up\."):
        cloudflare.post("/zones/z/purge_cache")


def test_the_plain_http_client_follows_no_redirect() -> None:
    """S7: `Providers.http` reads public pages, and a redirect is answered, not followed."""

    def answer(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/moved":
            return httpx.Response(302, headers={"Location": "https://example.com/elsewhere"})
        return httpx.Response(200, json={"keys": []})

    client = http_client(httpx.MockTransport(answer))
    assert client.get("https://clerk.example.com/moved").status_code == 302  # noqa: PLR2004
    assert client.get("https://clerk.example.com/.well-known/jwks.json").json() == {"keys": []}


def test_the_fake_clock_moves_on_when_it_sleeps() -> None:
    """S6: a stage's wait takes no time in a test."""
    clock = FakeClock()
    clock.sleep(30)
    clock.sleep(15.5)
    assert clock.monotonic() == 45.5  # noqa: PLR2004
    assert clock.sleeps == [30, 15.5]


def test_the_world_gives_a_stage_its_clock_and_dns_writer(tmp_path: Path) -> None:
    """S5 and S6: a stage reaches the world's clock and DNS writer through its context."""
    seen: list[str] = []

    def wait_and_write(context: Context) -> None:
        context.sleep(10)
        seen.append(str(context.monotonic()))
        seen.append(context.dns().ensure_record("_x.example.com", "TXT", "made-up", step="dns"))
        seen.append(context.dns().ensure_record("_x.example.com", "TXT", "made-up", step="dns"))

    rig = make_rig(tmp_path, actions={"aws": wait_and_write})
    assert invoke(rig, ["setup", "aws", *REQUIRED_FLAGS]) == 0
    assert seen == ["10.0", "fake-record-1", "fake-record-1"]
    assert [write.step for write in rig.dns.writes] == ["dns", "dns"]


def test_the_dns_writer_is_a_placeholder_until_e0_10_t02_s02(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """S5: with no `dns_writer` module, every write stops the command, and names the story."""
    hide_built_parts(monkeypatch)
    writer = load_dns_writer_factory()(None)  # type: ignore[arg-type]  # It reads no context.
    assert isinstance(writer, NotBuiltDnsWriter)
    with pytest.raises(NotBuilt, match=r"E0\.10-T02-S02"):
        writer.ensure_record("_x.example.com", "TXT", "made-up", step="dns")
    with pytest.raises(NotBuilt, match=r"E0\.10-T02-S02"):
        writer.delete_own_records(step="dns")
    with pytest.raises(NotBuilt, match=r"E0\.10-T02-S02"):
        writer.txt_records("_dmarc.example.com", step="dns")
    assert isinstance(FakeDnsWriter(), FakeDnsWriter)


def test_a_stage_is_found_by_its_modules_name(monkeypatch: pytest.MonkeyPatch) -> None:
    """S4: `stage_<name>`'s `STAGE` takes the placeholder's place, with no edit to the frame."""
    with pytest.MonkeyPatch.context() as frame_only:
        hide_built_parts(frame_only)
        assert isinstance(load_stage("aws", "Summary.", "E0.10-T02-S01"), NotBuiltStage)
    module = types.ModuleType("itinerarywatch_setup.stage_aws")
    built = NotBuiltStage("aws", "Built by a later story.", "E0.10-T02-S01")
    module.STAGE = built  # type: ignore[attr-defined]  # A module made in the test.
    monkeypatch.setitem(sys.modules, "itinerarywatch_setup.stage_aws", module)
    assert load_stage("aws", "Summary.", "E0.10-T02-S01") is built
    assert any(stage is built for stage in default_stages())
    misnamed = types.ModuleType("itinerarywatch_setup.stage_ses")
    misnamed.STAGE = built  # type: ignore[attr-defined]  # Named `aws`, not `ses`.
    monkeypatch.setitem(sys.modules, "itinerarywatch_setup.stage_ses", misnamed)
    with pytest.raises(CommandError, match="not named ses"):
        load_stage("ses", "Summary.", "E0.10-T03-S01")


def test_a_teardown_step_is_found_by_its_modules_name(monkeypatch: pytest.MonkeyPatch) -> None:
    """S4: `teardown_<name>`'s `STEP`, its hyphens as `_`, takes the placeholder's place."""
    step = types.SimpleNamespace(name="app-stack", summary="Built.")
    module = types.ModuleType("itinerarywatch_setup.teardown_app_stack")
    module.STEP = step  # type: ignore[attr-defined]  # A module made in the test.
    monkeypatch.setitem(sys.modules, "itinerarywatch_setup.teardown_app_stack", module)
    steps = default_teardown_steps()
    assert [each.name for each in steps][1] == "app-stack"
    assert steps[1] is step


def test_ids_a_stage_stored_before_it_stopped_are_saved(tmp_path: Path) -> None:
    """S10: a stage that waits on the world keeps what it made, for the next run."""

    def store(context: Context) -> None:
        context.record("aws")["certificate_id"] = "00000000-0000-4000-8000-000000000009"

    rig = make_rig(
        tmp_path,
        actions={"aws": store},
        raises={"aws": WaitingOnWorld("certificate", "Waiting on ACM.")},
    )
    assert invoke(rig, ["setup", *REQUIRED_FLAGS]) == ExitCode.WAITING_ON_WORLD
    saved = rig.saved()
    assert saved is not None
    assert saved.stages["aws"] == {"certificate_id": "00000000-0000-4000-8000-000000000009"}


def test_a_state_that_raises_is_unknown_and_status_goes_on(tmp_path: Path) -> None:
    """Status reads every stage, whatever one of them does."""
    rig = make_rig(tmp_path)
    stages = list(rig.world.stages or [])

    def broken(context: Context) -> StageReport:
        del context
        message = "Made-up failure."
        raise RuntimeError(message)

    stages[2].state = broken  # type: ignore[method-assign]  # One stage made to fail.
    assert invoke(rig, ["--output", "json", "status", *REQUIRED_FLAGS]) == 0
    reports = rig.result()["stages"]
    assert isinstance(reports, list)
    assert len(reports) == len(stages)
    assert reports[2]["state"] == StageState.UNKNOWN
    assert "Made-up failure." in reports[2]["detail"]


@pytest.mark.parametrize("domain", ["<required>", None])
def test_a_domain_left_as_the_skeleton_has_it_is_absent(tmp_path: Path, domain: object) -> None:
    """The skeleton's mark is no domain: the run asks for one, and lists the saved files."""
    values = tmp_path / "values.json"
    values.write_text(json.dumps({"domain": domain}), encoding="utf-8")
    rig = make_rig(tmp_path)
    assert invoke(rig, ["values", "--values", str(values)]) == ExitCode.USAGE
    assert "There is no saved file" in rig.output()


def test_a_domain_that_is_not_a_string_is_named(tmp_path: Path) -> None:
    """A number given as the domain is a usage error that says so."""
    values = tmp_path / "values.json"
    values.write_text(json.dumps({"domain": 5}), encoding="utf-8")
    rig = make_rig(tmp_path)
    assert invoke(rig, ["values", "--values", str(values)]) == ExitCode.USAGE
    assert "is not a string" in rig.output()


def test_the_values_files_path_may_start_at_the_home(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`--values ~/x.json` is the owner's home's file."""
    monkeypatch.setenv("HOME", str(tmp_path))
    values = tmp_path / "values.json"
    values.write_text(
        json.dumps(
            {"domain": "example.com", "admin_email": "a@example.com", "aws_region": "eu-west-1"}
        ),
        encoding="utf-8",
    )
    rig = make_rig(tmp_path / "home")
    assert invoke(rig, ["values", "--values", "~/values.json"]) == 0
    assert "example.com" in rig.output()


def test_the_worlds_repr_holds_no_environment(tmp_path: Path) -> None:
    """The environment MAY hold the token, so the world's repr leaves it out (D168)."""
    rig = make_rig(tmp_path)
    assert TOKEN not in repr(rig.world)
