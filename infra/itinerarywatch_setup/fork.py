"""The fork the instance deploys from, read from the clone's `origin` and GitHub (D179, 1).

RFC 2119 keywords; the capitals are load-bearing.

- **The fork is read before the `aws` stage needs it**: the deploy-role stack's trust is made of
  its three GitHub keys, and `aws` runs before `github` (D179, 1). The `github` stage reuses it.
- **A repository that is not a fork, or is the upstream itself, MUST be refused with exit 3**, so
  that no role the command makes trusts the upstream.
- **A refusal MUST NOT print a credential from `origin`**: a URL's user-info, such as a token
  before `@`, is removed before the URL is named (D168).
- **The keys are GitHub's, in GitHub's case**: the role's trust compares the subject case for case
  (docs/setup-by-hand.md 3.1), so the name is `full_name` as GitHub gives it, never as `origin`
  spells it.
"""

import re
from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_setup.errors import CheckRefused, ProviderRefused
from itinerarywatch_setup.providers import GITHUB

if TYPE_CHECKING:
    from itinerarywatch_setup.stages import Context

# The repository every instance forks; the command MUST NOT set an instance up on it.
UPSTREAM = "SixbucksSolutions/ItineraryWatch"
FORK_STEP = "fork"
# A GitHub remote's URL, in the forms `git` and `gh` write: HTTPS, `git@github.com:` and
# `ssh://git@github.com/`, each with or without `.git`.
_REMOTE_PATTERN = re.compile(
    r"(?:https://(?:[^@/]+@)?github\.com/|git@github\.com:|ssh://git@github\.com(?::22)?/)"
    r"(?P<owner>[A-Za-z0-9-]+)/(?P<name>[A-Za-z0-9_.-]+?)(?:\.git)?/?"
)


@dataclass(frozen=True)
class Fork:
    """The fork's three GitHub keys of `ITINERARYWATCH_INSTANCE`.

    Attributes:
        full_name: `owner/name`, in GitHub's case (`githubRepository`).
        owner_id: The owner's numeric id, as a string (`githubOwnerId`).
        repository_id: The repository's numeric id, as a string (`githubRepositoryId`).
    """

    full_name: str
    owner_id: str
    repository_id: str


def without_user_info(url: str) -> str:
    """Return `url` with any user-info removed from its authority, such as `user:token@`.

    A URL with `://` loses everything up to the last `@` before the first `/` after it; the form
    `git@host:path` holds a user name only, and is returned as it is.
    """
    scheme, separator, rest = url.partition("://")
    if not separator:
        return url
    authority, slash, path = rest.partition("/")
    return f"{scheme}{separator}{authority.rpartition('@')[2]}{slash}{path}"


def origin_repository(url: str) -> tuple[str, str]:
    """Return the owner and the name of a GitHub remote's URL.

    Raises:
        CheckRefused: The URL is not a GitHub repository's.
    """
    match = _REMOTE_PATTERN.fullmatch(url.strip())
    if match is None:
        named = without_user_info(url.strip())
        message = (
            f"The clone's origin, {named!r}, is not a GitHub repository. Run the command from"
            " infra/ of a clone of your fork on GitHub."
        )
        raise CheckRefused(message)
    return match["owner"], match["name"]


def read_fork(context: Context) -> Fork:
    """Read the fork: `origin` through the runner, then `gh api repos/<owner>/<name>`.

    GitHub's answer is its "Get a repository" endpoint's
    (https://docs.github.com/en/rest/repos/repos#get-a-repository): `full_name`, `id`,
    `owner.id` and `fork`.

    Raises:
        CheckRefused: The clone has no `origin`, it is not on GitHub, or the repository is not a
            fork or is the upstream (D179, 1).
        ProviderRefused: `gh` refused, or its answer lacks a key.
    """
    result = context.providers.runner.run(["git", "remote", "get-url", "origin"])
    if result.returncode != 0:
        message = (
            "The clone has no remote named origin. Run the command from infra/ of a clone of your"
            " fork, whose origin is the fork."
        )
        raise CheckRefused(message)
    owner, name = origin_repository(result.stdout)
    answer = context.providers.gh.api(f"repos/{owner}/{name}", step=FORK_STEP)
    if not isinstance(answer, dict):
        raise ProviderRefused(GITHUB, FORK_STEP, "Its answer is not a repository.")
    full_name = answer.get("full_name")
    repository_id = answer.get("id")
    owner_answer = answer.get("owner")
    owner_id = owner_answer.get("id") if isinstance(owner_answer, dict) else None
    if (
        not isinstance(full_name, str)
        or not isinstance(repository_id, int)
        or not isinstance(owner_id, int)
    ):
        message = "Its answer lacks the repository's full_name, id or owner's id."
        raise ProviderRefused(GITHUB, FORK_STEP, message)
    if full_name.lower() == UPSTREAM.lower():
        message = (
            f"The clone's origin is {UPSTREAM}, the upstream. Fork it, clone your fork, and run the"
            " command from infra/ of that clone."
        )
        raise CheckRefused(message)
    if answer.get("fork") is not True:
        message = (
            f"The repository {full_name} is not a fork. Fork {UPSTREAM}, clone your fork, and run"
            " the command from infra/ of that clone."
        )
        raise CheckRefused(message)
    return Fork(full_name=full_name, owner_id=str(owner_id), repository_id=str(repository_id))
