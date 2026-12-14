"""`fork.py`: the fork's three GitHub keys, read from `origin` and `gh` (E0.10-T02-S01, D179, 1).

RFC 2119 keywords; the capitals are load-bearing. No call reaches GitHub: the runner is
`tests/setup_fakes.py`'s, and its answers are GitHub's "Get a repository" body
(https://docs.github.com/en/rest/repos/repos#get-a-repository), with the documented keys
`full_name`, `id`, `owner.id` and `fork`, and made-up values.
"""

import io
import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.fork import (
    UPSTREAM,
    Fork,
    origin_repository,
    read_fork,
    without_user_info,
)
from itinerarywatch_setup.output import Reporter
from itinerarywatch_setup.providers import Aws, Cdk, Clerk, Gh, Providers
from itinerarywatch_setup.saved import SavedState
from itinerarywatch_setup.stages import Context
from tests.setup_fakes import FakeAws, FakeClock, FakeDnsWriter, FakeRunner
from tests.setup_rig import owner_values

if TYPE_CHECKING:
    from pathlib import Path

# GitHub's "Get a repository" (https://docs.github.com/en/rest/repos/repos#get-a-repository)
# answers a numeric `id` and `owner.id`; these are made up.
OWNER_ID = 4242
REPOSITORY_ID = 8484


def _no_cloudflare() -> object:
    message = "The fork's read MUST NOT reach Cloudflare."
    raise AssertionError(message)


def make_context(runner: FakeRunner, tmp_path: Path) -> Context:
    """Return a context whose providers all go through `runner`, and whose AWS is a fake."""
    fake = FakeAws()
    providers = Providers(
        aws=Aws(None, "eu-west-1", fake.session_factory),
        gh=Gh(runner),
        clerk=Clerk(runner),
        cdk=Cdk(runner),
        cloudflare=_no_cloudflare,  # type: ignore[arg-type]
    )
    clock = FakeClock()
    return Context(
        values=owner_values(),
        saved=SavedState(values={}),
        saved_path=tmp_path / "saved.json",
        providers=providers,
        dry_run=False,
        out=Reporter(io.StringIO()),
        sleep=clock.sleep,
        monotonic=clock.monotonic,
        dns_writer_factory=FakeDnsWriter().factory,
    )


def _repository(
    full_name: str = "Example-Owner/itinerarywatch",
    *,
    fork: bool = True,
    owner_id: int = OWNER_ID,
    repository_id: int = REPOSITORY_ID,
) -> dict[str, object]:
    return {
        "id": repository_id,
        "full_name": full_name,
        "fork": fork,
        "owner": {"login": full_name.partition("/")[0], "id": owner_id},
    }


def _runner(url: str | None, answer: object | None = None, path: str | None = None) -> FakeRunner:
    """Return a runner whose `origin` is `url` (none when `None`) and whose GitHub answers."""
    runner = FakeRunner()
    if url is None:
        runner.answer(
            ["git", "remote", "get-url", "origin"],
            stderr="error: No such remote 'origin'",
            returncode=2,
        )
    else:
        runner.answer(["git", "remote", "get-url", "origin"], stdout=url + "\n")
    if answer is not None:
        runner.answer(
            ["gh", "api", "--method", "GET", path or "repos/example-owner/itinerarywatch"],
            stdout=json.dumps(answer),
        )
    return runner


@pytest.mark.parametrize(
    "url",
    [
        "https://github.com/example-owner/itinerarywatch",
        "https://github.com/example-owner/itinerarywatch.git",
        "https://github.com/example-owner/itinerarywatch/",
        "https://token@github.com/example-owner/itinerarywatch.git",
        "git@github.com:example-owner/itinerarywatch",
        "git@github.com:example-owner/itinerarywatch.git",
        "ssh://git@github.com/example-owner/itinerarywatch",
        "ssh://git@github.com/example-owner/itinerarywatch.git",
        "ssh://git@github.com:22/example-owner/itinerarywatch.git",
        "  https://github.com/example-owner/itinerarywatch.git\n",
    ],
)
def test_every_github_remote_form_gives_the_owner_and_the_name(url: str) -> None:
    """HTTPS, `git@` and `ssh://` origins, each with and without `.git`."""
    assert origin_repository(url) == ("example-owner", "itinerarywatch")


def test_a_name_with_dots_and_dashes_keeps_them_and_loses_only_dot_git() -> None:
    """A name MAY hold dots; only a trailing `.git` is the remote's."""
    assert origin_repository("https://github.com/example-owner/my.repo-x_y.git") == (
        "example-owner",
        "my.repo-x_y",
    )


@pytest.mark.parametrize(
    "url",
    [
        "https://gitlab.com/example-owner/itinerarywatch.git",
        "git@bitbucket.org:example-owner/itinerarywatch.git",
        "https://example.com/example-owner/itinerarywatch",
        "/home/someone/clone",
        "",
    ],
)
def test_a_remote_that_is_not_github_is_refused_with_exit_3(url: str) -> None:
    """A non-GitHub origin names itself and says what to run from."""
    with pytest.raises(CheckRefused) as refusal:
        origin_repository(url)
    assert refusal.value.code is ExitCode.REFUSED
    assert "GitHub" in str(refusal.value)
    assert "infra/" in str(refusal.value)


# A made-up credential in `origin`'s user-info, which no refusal MAY print (D168).
SECRET = "secret-value"  # noqa: S105 - A placeholder, never a real secret.


@pytest.mark.parametrize(
    ("url", "named"),
    [
        (
            f"https://user:{SECRET}@gitlab.com/o/n.git",
            "https://gitlab.com/o/n.git",
        ),
        (
            f"https://x-access-token:{SECRET}@github.com/example-owner/itinerarywatch/extra.git",
            "https://github.com/example-owner/itinerarywatch/extra.git",
        ),
        (
            f"ssh://{SECRET}@example.com:22/o/n.git",
            "ssh://example.com:22/o/n.git",
        ),
    ],
    ids=["gitlab-user-and-password", "github-token-extra-segment", "ssh-user"],
)
def test_a_refused_origin_is_named_without_its_user_info(url: str, named: str) -> None:
    """D168: the refusal names the host and path, never the token or password before `@`."""
    with pytest.raises(CheckRefused) as refusal:
        origin_repository(url)
    assert SECRET not in str(refusal.value)
    assert named in str(refusal.value)


@pytest.mark.parametrize(
    ("url", "expected"),
    [
        ("https://a:b@c@github.com/o/n", "https://github.com/o/n"),
        ("https://github.com/o/n@x", "https://github.com/o/n@x"),
        ("git@github.com:o/n.git", "git@github.com:o/n.git"),
        ("/home/someone/clone", "/home/someone/clone"),
    ],
    ids=["last-at-of-the-authority", "at-in-the-path-kept", "scp-form-kept", "a-path-kept"],
)
def test_without_user_info_removes_only_the_authoritys_user_info(url: str, expected: str) -> None:
    """Everything up to the last `@` of the authority goes; a `@` in the path stays."""
    assert without_user_info(url) == expected


@pytest.mark.parametrize(
    "url",
    [
        "https://github.com/example-owner/itinerarywatch",
        "https://github.com/example-owner/itinerarywatch.git",
        "git@github.com:example-owner/itinerarywatch.git",
        "ssh://git@github.com/example-owner/itinerarywatch",
    ],
)
def test_the_fork_is_read_through_origin_then_gh_with_the_ids_as_strings(
    url: str, tmp_path: Path
) -> None:
    """GitHub's `id` and `owner.id` are numbers; the instance's keys are strings."""
    runner = _runner(url, _repository())
    fork = read_fork(make_context(runner, tmp_path))
    assert fork == Fork(
        full_name="Example-Owner/itinerarywatch",
        owner_id=str(OWNER_ID),
        repository_id=str(REPOSITORY_ID),
    )
    assert isinstance(fork.owner_id, str)
    assert isinstance(fork.repository_id, str)
    assert [call.args for call in runner.calls] == [
        ("git", "remote", "get-url", "origin"),
        ("gh", "api", "--method", "GET", "repos/example-owner/itinerarywatch"),
    ]


def test_githubs_case_is_kept_over_the_origins(tmp_path: Path) -> None:
    """The role's trust compares case for case: `full_name` is GitHub's, not `origin`'s."""
    runner = _runner(
        "https://github.com/example-owner/itinerarywatch.git",
        _repository("Example-Owner/ItineraryWatch"),
    )
    assert read_fork(make_context(runner, tmp_path)).full_name == "Example-Owner/ItineraryWatch"


def test_no_origin_is_refused_with_exit_3(tmp_path: Path) -> None:
    """A clone with no `origin` says to run from a clone of the fork, and calls no GitHub."""
    runner = _runner(None)
    with pytest.raises(CheckRefused) as refusal:
        read_fork(make_context(runner, tmp_path))
    assert refusal.value.code is ExitCode.REFUSED
    assert "origin" in str(refusal.value)
    assert "infra/" in str(refusal.value)
    assert not runner.calls_to("gh")


def test_a_non_github_origin_is_refused_before_gh_is_asked(tmp_path: Path) -> None:
    """The origin's host is checked first, so that `gh` is never asked about another host."""
    runner = _runner("https://gitlab.com/example-owner/itinerarywatch.git")
    with pytest.raises(CheckRefused):
        read_fork(make_context(runner, tmp_path))
    assert not runner.calls_to("gh")


def test_the_upstream_is_refused_with_exit_3_in_any_case(tmp_path: Path) -> None:
    """D179, 1: no role the command makes trusts the upstream."""
    runner = _runner(
        f"https://github.com/{UPSTREAM.lower()}.git",
        _repository(UPSTREAM, fork=False),
        path=f"repos/{UPSTREAM.lower()}",
    )
    with pytest.raises(CheckRefused) as refusal:
        read_fork(make_context(runner, tmp_path))
    assert refusal.value.code is ExitCode.REFUSED
    assert UPSTREAM in str(refusal.value)
    assert "upstream" in str(refusal.value)


def test_a_repository_that_is_not_a_fork_is_refused_with_exit_3(tmp_path: Path) -> None:
    """A repository that is not a fork says to fork the upstream and clone the fork."""
    runner = _runner("https://github.com/example-owner/itinerarywatch.git", _repository(fork=False))
    with pytest.raises(CheckRefused) as refusal:
        read_fork(make_context(runner, tmp_path))
    assert refusal.value.code is ExitCode.REFUSED
    assert "not a fork" in str(refusal.value)
    assert UPSTREAM in str(refusal.value)


def test_gh_refusing_is_exit_6_with_its_words(tmp_path: Path) -> None:
    """A repository `gh` cannot read, such as one that is private to another account."""
    runner = _runner("https://github.com/example-owner/itinerarywatch.git")
    runner.answer(
        ["gh", "api", "--method", "GET", "repos/example-owner/itinerarywatch"],
        stderr="gh: Not Found (HTTP 404)",
        returncode=1,
    )
    with pytest.raises(ProviderRefused) as refusal:
        read_fork(make_context(runner, tmp_path))
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "GitHub"
    assert "Not Found (HTTP 404)" in refusal.value.words


@pytest.mark.parametrize(
    "answer",
    [
        ["not", "a", "repository"],
        {"id": REPOSITORY_ID, "owner": {"id": OWNER_ID}, "fork": True},
        {"full_name": "a/b", "owner": {"id": OWNER_ID}, "fork": True},
        {"full_name": "a/b", "id": REPOSITORY_ID, "fork": True},
        {"full_name": "a/b", "id": "8484", "owner": {"id": OWNER_ID}, "fork": True},
    ],
)
def test_an_answer_lacking_a_key_is_exit_6(answer: object, tmp_path: Path) -> None:
    """An answer that is not the documented body is a provider's refusal, not a crash."""
    runner = _runner("https://github.com/example-owner/itinerarywatch.git", answer)
    with pytest.raises(ProviderRefused) as refusal:
        read_fork(make_context(runner, tmp_path))
    assert refusal.value.code is ExitCode.PROVIDER_REFUSED
    assert refusal.value.provider == "GitHub"
