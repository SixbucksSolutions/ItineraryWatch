"""Each provider's fake, driven through the real wrapper the stages call (E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. These prove the fakes in `tests/setup_fakes.py`
before E0.10-T02 builds on them, and pin the wrappers' rules: a secret only on standard input,
Clerk's telemetry off, Cloudflare's refusal in its own words with no token, and the CDK CLI's
version equal to the deploy's. Nothing here reaches a provider.
"""

import re
import sys
from pathlib import Path

import pytest
from botocore.exceptions import UnStubbedResponseError

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.providers import (
    CDK_CLI_VERSION,
    Aws,
    Cdk,
    Clerk,
    Cloudflare,
    Gh,
    SubprocessRunner,
)
from tests.setup_fakes import FakeAws, FakeClerk, FakeCloudflare, FakeGh, FakeRunner, with_tools

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"
# A plainly false token and secret, which no provider would take.
TOKEN = "not-a-real-token-0001"  # noqa: S105 - A placeholder, never a real token.
SECRET = "not-a-real-secret-0002"  # noqa: S105 - Likewise.
REPOSITORY = "example-owner/itinerarywatch"


def _workflow_cdk_version(name: str) -> str:
    text = (WORKFLOWS / name).read_text(encoding="utf-8")
    match = re.search(r"^\s*CDK_CLI_VERSION:\s*(\S+)\s*$", text, re.MULTILINE)
    assert match is not None, f"{name} sets no CDK_CLI_VERSION."
    return match.group(1).strip("\"'")


def test_the_runner_answers_by_its_longest_prefix_and_records_every_call() -> None:
    """The fake runner picks the most specific answer and fails on a call it has none for."""
    runner = with_tools("gh")
    runner.answer(["gh"], stdout="general")
    runner.answer(["gh", "auth", "status"], stdout="specific")
    assert runner.run(["gh", "auth", "status", "--active"]).stdout == "specific"
    assert runner.run(["gh", "repo", "view"]).stdout == "general"
    assert [call.args for call in runner.calls] == [
        ("gh", "auth", "status", "--active"),
        ("gh", "repo", "view"),
    ]
    assert runner.which("gh") == "/usr/local/bin/gh"
    assert runner.which("clerk") is None
    with pytest.raises(AssertionError, match="no answer"):
        runner.run(["clerk", "whoami"])


def test_a_secret_given_to_gh_reaches_its_standard_input_and_never_its_arguments() -> None:
    """D168: `gh secret set` reads the value on standard input, never through the arguments."""
    runner = FakeRunner()
    gh = FakeGh(runner)
    gh.succeed(["secret", "set"])
    Gh(runner).secret_set("CLOUDFLARE_API_TOKEN", SECRET, REPOSITORY)
    (call,) = gh.secret_calls()
    assert call.stdin == SECRET
    assert SECRET not in " ".join(call.args)
    assert call.args == ("gh", "secret", "set", "CLOUDFLARE_API_TOKEN", "--repo", REPOSITORY)
    assert SECRET not in repr(Gh(runner))


def test_gh_api_gives_its_json_and_a_refusal_gives_ghs_own_words() -> None:
    """`gh api`'s answer is parsed; `gh`'s failure stops with its standard error (D171)."""
    runner = FakeRunner()
    gh = FakeGh(runner)
    gh.api(f"repos/{REPOSITORY}", {"id": 999999990002, "fork": True})
    assert Gh(runner).api(f"repos/{REPOSITORY}") == {"id": 999999990002, "fork": True}
    gh.refuse(["auth", "status"], "You are not logged into any GitHub hosts.")
    with pytest.raises(ProviderRefused) as stop:
        Gh(runner).gh(["auth", "status"], step="github-sign-in")
    assert stop.value.provider == "GitHub"
    assert stop.value.step == "github-sign-in"
    assert stop.value.words == "You are not logged into any GitHub hosts."
    assert stop.value.code == ExitCode.PROVIDER_REFUSED


def test_every_clerk_call_has_its_telemetry_off() -> None:
    """docs/epics/v0.10.md, "The stages", 5: `clerk` runs with `CLERK_TELEMETRY_DISABLED=1`."""
    runner = FakeRunner()
    clerk = FakeClerk(runner)
    clerk.json(["whoami"], {"signed_in": True})
    clerk.refuse(["apps", "list"], "Not signed in.")
    assert Clerk(runner).json(["whoami", "--json"]) == {"signed_in": True}
    with pytest.raises(ProviderRefused, match=r"Not signed in\."):
        Clerk(runner).clerk(["apps", "list"])
    assert len(clerk.calls()) == 2  # noqa: PLR2004 - The two calls above.
    for call in clerk.calls():
        assert call.env is not None
        assert call.env["CLERK_TELEMETRY_DISABLED"] == "1"


def test_the_cdk_clis_version_is_the_deploys() -> None:
    """The command's CDK CLI MUST be the one `deploy.yml` and `infra.yml` pin."""
    assert _workflow_cdk_version("deploy.yml") == CDK_CLI_VERSION
    assert _workflow_cdk_version("infra.yml") == CDK_CLI_VERSION
    runner = FakeRunner()
    runner.answer(["npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}", "--version"], stdout="2")
    Cdk(runner).cdk(["--version"])
    (call,) = runner.calls
    assert call.args == ("npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}", "--version")


def test_a_cdk_refusal_drops_npxs_own_lines() -> None:
    """D184: `npm notice` lines echo the command line, so no refusal through `npx` holds one."""
    runner = FakeRunner()
    notice = f"npm notice Running aws-cdk@{CDK_CLI_VERSION} deploy --context domain=example.com"
    runner.answer(
        ["npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}"],
        stderr=f"{notice}\nThe stack failed.\n{notice}\n",
        returncode=1,
    )
    with pytest.raises(ProviderRefused) as stop:
        Cdk(runner).cdk(["deploy"])
    assert stop.value.words == "The stack failed."
    assert "npm notice" not in str(stop.value)
    runner.answer(["npx", "--yes", f"aws-cdk@{CDK_CLI_VERSION}"], stderr=notice, returncode=3)
    with pytest.raises(ProviderRefused) as quiet:
        Cdk(runner).cdk(["deploy"])
    assert quiet.value.words == "It exited with 3."


def test_cloudflare_gives_the_result_and_sends_the_token_only_as_the_bearer() -> None:
    """Cloudflare's envelope's `result` comes back; the token is only in `Authorization`."""
    fake = FakeCloudflare()
    zones = [{"id": "00000000000000000000000000000000", "name": "example.com"}]
    fake.respond("GET", "/zones", zones, result_info={"page": 1, "total_pages": 1})
    cloudflare = Cloudflare(TOKEN, fake.transport)
    assert cloudflare.get("/zones", params={"name": "example.com"}) == zones
    (request,) = fake.requests
    assert request.authorization == f"Bearer {TOKEN}"
    assert request.params == {"name": "example.com"}
    assert TOKEN not in request.path
    assert TOKEN not in repr(cloudflare)


def test_cloudflares_refusal_is_its_own_words_with_no_token() -> None:
    """D171: `success` false stops the command with Cloudflare's messages, and no token (D168).

    The envelope's shape is Cloudflare's documented one
    (https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/); its code and
    message here are made up, since only their passing through is tested.
    """
    fake = FakeCloudflare()
    fake.refuse("GET", "/accounts/x/tokens/verify", [(9109, "Invalid access token")], status=401)
    cloudflare = Cloudflare(TOKEN, fake.transport)
    with pytest.raises(ProviderRefused) as stop:
        cloudflare.get("/accounts/x/tokens/verify", step="cloudflare-token")
    assert stop.value.provider == "Cloudflare"
    assert stop.value.step == "cloudflare-token"
    assert stop.value.words == "Invalid access token"
    assert TOKEN not in str(stop.value)
    assert stop.value.code == ExitCode.PROVIDER_REFUSED


def test_cloudflare_refuses_success_false_even_with_a_2xx_status() -> None:
    """The envelope's `success` decides, not the status alone; the code and message are made up."""
    fake = FakeCloudflare()
    fake.refuse("POST", "/zones/x/dns_records", [(81057, "Record already exists.")], status=200)
    with pytest.raises(ProviderRefused, match=r"Record already exists\."):
        Cloudflare(TOKEN, fake.transport).post("/zones/x/dns_records", body={"type": "TXT"})
    assert fake.requests[0].body == {"type": "TXT"}


def test_aws_clients_are_stubbed_and_the_profile_is_only_recorded() -> None:
    """The fake hands `Aws` a stubbed client; the profile is recorded and never read."""
    fake = FakeAws(region="eu-west-1")
    aws = Aws("example-profile", "eu-west-1", fake.session_factory)
    stubber = fake.stubber("iam")
    stubber.add_response(
        "list_policies", {"Policies": [], "IsTruncated": False}, {"Scope": "Local"}
    )
    assert aws.iam().list_policies(Scope="Local")["Policies"] == []
    assert aws.client("iam") is fake.client("iam")
    assert fake.profiles == ["example-profile"]
    fake.assert_no_pending()


def test_a_stubbed_client_refuses_a_call_it_was_not_given() -> None:
    """A call with no queued answer fails, so that nothing reaches AWS."""
    fake = FakeAws()
    aws = Aws(None, fake.region, fake.session_factory)
    fake.stubber("sts")
    with pytest.raises(UnStubbedResponseError):
        aws.sts().get_caller_identity()


def test_the_subprocess_runner_gives_a_secret_on_standard_input_and_merges_the_environment() -> (
    None
):
    """The real runner, on this test's own Python: no shell, standard input, the env merged."""
    runner = SubprocessRunner()
    script = (
        "import os, sys; data = sys.stdin.read();"
        " print(data == os.environ['EXPECTED'], 'PATH' in os.environ)"
    )
    result = runner.run(
        [sys.executable, "-I", "-c", script], stdin=SECRET, env={"EXPECTED": SECRET}
    )
    assert result.returncode == 0
    assert result.stdout.split() == ["True", "True"]


def test_the_subprocess_runner_refuses_a_command_that_is_not_there() -> None:
    """A missing tool is a refused check, not an unexpected failure."""
    with pytest.raises(CheckRefused):
        SubprocessRunner().run(["itinerarywatch-no-such-command"])
