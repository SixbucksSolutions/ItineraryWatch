"""The `github` stage: the fork, its Actions, its OIDC subject and its two secrets (E0.10-T02-S03).

RFC 2119 keywords; the capitals are load-bearing. docs/setup-by-hand.md 1.5 and section 3 as calls:

- **Every call names the fork by `repos/<full_name>/...` or `--repo <full_name>`**, in the case
  GitHub gives (`fork.read_fork`), never the clone's default repository: after a fork, `gh`'s
  default is the upstream (docs/setup-by-hand.md 1.5).
- **`check` only reads.** `run` is safe to run again: it reads each thing first and writes only
  what is not already right, and it sets a secret again only when the saved record does not say it
  was set to the same value, or when GitHub no longer has it.
- **The deploy role's subject MUST equal GitHub's, case for case** (docs/setup-by-hand.md 3.1), or
  every deploy fails with `Not authorized to perform sts:AssumeRoleWithWebIdentity`.
- **A secret goes on standard input** (D168), and the saved record holds the ids that were set,
  never a secret. The two AWS values are repository secrets, never variables (D92).
- **A refusal by `gh` stops the command with GitHub's words and the step** (D171); the one
  refusal this stage expects is a `404` for a secret that is not set yet.

GitHub's REST documentation, for each endpoint used (checked 2026-12-13):

- Actions permissions, `GET` and `PUT repos/{owner}/{repo}/actions/permissions`, body `enabled`:
  https://docs.github.com/en/rest/actions/permissions
- Workflows, `GET repos/{owner}/{repo}/actions/workflows` (`per_page` up to 100, `page`) whose
  `workflows[].state` is `active`, `deleted`, `disabled_fork`, `disabled_inactivity` or
  `disabled_manually`, and `PUT .../actions/workflows/{workflow_id}/enable`:
  https://docs.github.com/en/rest/actions/workflows
- The OIDC subject, `GET` and `PUT repos/{owner}/{repo}/actions/oidc/customization/sub`: the body
  is `use_default` and `use_immutable_subject`, and the answer holds `use_immutable_subject` and
  `sub_claim_prefix`: https://docs.github.com/en/rest/actions/oidc
- A secret, `GET repos/{owner}/{repo}/actions/secrets/{secret_name}`, which answers its `name`
  and dates, never its value: https://docs.github.com/en/rest/actions/secrets
- A variable: `gh variable set NAME --repo R` reads the value from standard input when no
  `--body` is given: https://cli.github.com/manual/gh_variable_set
- A token's scopes, in the `X-OAuth-Scopes` response header:
  https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/scopes-for-oauth-apps
- The role's trust policy, `iam:GetRole`'s `Role.AssumeRolePolicyDocument`:
  https://docs.aws.amazon.com/IAM/latest/APIReference/API_GetRole.html
"""

import json
from dataclasses import dataclass
from typing import TYPE_CHECKING, cast
from urllib.parse import unquote

from botocore.exceptions import BotoCoreError, ClientError

from itinerarywatch_infra.config import (
    DEFAULT_GITHUB_BRANCH,
    GITHUB_OIDC_HOST,
    INSTANCE_VARIABLE,
    NAME_PREFIX,
)
from itinerarywatch_setup.errors import CheckRefused, ProviderRefused, WaitingOnOwner
from itinerarywatch_setup.fork import Fork, read_fork
from itinerarywatch_setup.providers import GITHUB
from itinerarywatch_setup.stages import Context, StageReport, StageState
from itinerarywatch_setup.values import setup_command, unsaved_address

if TYPE_CHECKING:
    from collections.abc import Mapping

    from itinerarywatch_setup.providers import Gh

STAGE_NAME = "github"
# The deploy role's name, which `deploy_role_stack.py` gives it.
DEPLOY_ROLE_NAME = f"{NAME_PREFIX}-github-deploy"
ACCOUNT_ID_SECRET = "AWS_ACCOUNT_ID"  # noqa: S105 - A secret's name, not a secret.
DEPLOY_ROLE_ARN_SECRET = "AWS_DEPLOY_ROLE_ARN"  # noqa: S105 - Likewise.
# The saved record's keys: the ids and the values, never a secret.
RECORD_REPOSITORY = "github_repository"
RECORD_OWNER_ID = "github_owner_id"
RECORD_REPOSITORY_ID = "github_repository_id"
RECORD_ACCOUNT_ID_SET = "aws_account_id_set"
RECORD_DEPLOY_ROLE_ARN_SET = "aws_deploy_role_arn_set"
# The steps a refusal names.
SIGN_IN_STEP = "github-sign-in"
SCOPES_STEP = "github-scopes"
PERMISSIONS_STEP = "github-fork-permissions"
ACTIONS_STEP = "github-actions"
WORKFLOWS_STEP = "github-workflows"
OIDC_STEP = "github-oidc-subject"
SECRETS_STEP = "github-secrets"
VARIABLE_STEP = "github-variable"
# The scope `gh auth login` MUST have granted. `repo` covers every endpoint this stage calls:
# Actions' permissions, workflows, OIDC subject and secrets, and `gh variable set`
# (https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/scopes-for-oauth-apps).
REQUIRED_SCOPES = ("repo",)
# The workflow `setup deploy` starts, which the fork MUST list and have active.
DEPLOY_WORKFLOW_PATH = ".github/workflows/deploy.yml"
_FORK_DISABLED = "disabled_fork"
_ACTIVE = "active"
# What `gh` is asked about its sign-in: the one host, and its active account.
AUTH_STATUS_ARGUMENTS = ("auth", "status", "--hostname", "github.com", "--active")
# A workflow list's page size: GitHub's maximum.
_PER_PAGE = 100
_SCOPES_HEADER = "x-oauth-scopes"
_DISABLED_PREFIX = "disabled_"
_NOT_FOUND = "HTTP 404"
_AWS = "AWS"
_ROLE_MISSING = "NoSuchEntity"


@dataclass(frozen=True)
class _Workflow:
    identifier: int
    name: str
    state: str
    path: str


def _path(fork: Fork, tail: str) -> str:
    return f"repos/{fork.full_name}/{tail}"


def _mapping(answer: object, step: str, what: str) -> dict[str, object]:
    if not isinstance(answer, dict):
        message = f"Its answer for {what} is not a JSON object."
        raise ProviderRefused(GITHUB, step, message)
    return cast("dict[str, object]", answer)


# ---- What `check` reads ----------------------------------------------------------------------


def _check_signed_in(gh: Gh) -> None:
    try:
        gh.gh(list(AUTH_STATUS_ARGUMENTS), step=SIGN_IN_STEP)
    except ProviderRefused as refusal:
        message = (
            f"gh is not signed in to GitHub ({refusal.words}). Run `gh auth login`, then run the"
            " command again."
        )
        raise CheckRefused(message) from None


def token_scopes(output: str) -> list[str] | None:
    """Return the scopes in `gh api --include`'s `X-OAuth-Scopes` header, or `None` without one.

    The header is read case-insensitively, and only in the headers: the lines up to the first
    blank one. A token that is not OAuth's (a fine-grained one) has no such header.
    """
    for line in output.splitlines():
        if not line.strip():
            break
        name, separator, value = line.partition(":")
        if separator and name.strip().lower() == _SCOPES_HEADER:
            return [scope.strip() for scope in value.split(",") if scope.strip()]
    return None


def _check_scopes(gh: Gh) -> None:
    result = gh.gh(["api", "--include", "--method", "GET", "user"], step=SCOPES_STEP)
    scopes = token_scopes(result.stdout)
    if scopes is None:
        # Not an OAuth token: GitHub's own refusal, later, is the better word (D171).
        return
    missing = [scope for scope in REQUIRED_SCOPES if scope not in scopes]
    if missing:
        message = (
            f"gh's token lacks the {', '.join(missing)} scope. Run `gh auth refresh --scopes"
            f" {','.join(REQUIRED_SCOPES)}`, then run the command again."
        )
        raise CheckRefused(message)


def _check_admin(context: Context) -> Fork:
    fork = read_fork(context)
    answer = _mapping(
        context.providers.gh.api(f"repos/{fork.full_name}", step=PERMISSIONS_STEP),
        PERMISSIONS_STEP,
        "the fork",
    )
    permissions = answer.get("permissions")
    if not isinstance(permissions, dict) or permissions.get("admin") is not True:
        message = (
            f"gh's account is not an administrator of {fork.full_name}, and setting its secrets"
            " and Actions needs that. Sign in with `gh auth login` as the fork's owner, or ask"
            " its owner to make you an administrator, then run the command again."
        )
        raise CheckRefused(message)
    return fork


# ---- What `run` and `state` read -------------------------------------------------------------


def actions_enabled(gh: Gh, fork: Fork) -> bool:
    """Say whether Actions are on for the fork, reading `actions/permissions`.

    Raises:
        ProviderRefused: GitHub refused, or its answer lacks `enabled`.
    """
    answer = _mapping(
        gh.api(_path(fork, "actions/permissions"), step=ACTIONS_STEP),
        ACTIONS_STEP,
        "the fork's Actions permissions",
    )
    enabled = answer.get("enabled")
    if not isinstance(enabled, bool):
        message = "Its answer for the fork's Actions permissions lacks `enabled`."
        raise ProviderRefused(GITHUB, ACTIONS_STEP, message)
    return enabled


def _workflows(gh: Gh, fork: Fork) -> list[_Workflow]:
    found: list[_Workflow] = []
    page = 1
    while True:
        answer = _mapping(
            gh.api(
                _path(fork, "actions/workflows"),
                fields={"per_page": str(_PER_PAGE), "page": str(page)},
                step=WORKFLOWS_STEP,
            ),
            WORKFLOWS_STEP,
            "the fork's workflows",
        )
        listed = answer.get("workflows")
        if not isinstance(listed, list):
            message = "Its answer for the fork's workflows lacks `workflows`."
            raise ProviderRefused(GITHUB, WORKFLOWS_STEP, message)
        for item in listed:
            identifier = item.get("id") if isinstance(item, dict) else None
            state = item.get("state") if isinstance(item, dict) else None
            path = item.get("path") if isinstance(item, dict) else None
            if (
                not isinstance(identifier, int)
                or not isinstance(state, str)
                or not isinstance(path, str)
            ):
                message = "A workflow in its answer lacks an `id`, a `state` or a `path`."
                raise ProviderRefused(GITHUB, WORKFLOWS_STEP, message)
            name = item.get("name")
            found.append(_Workflow(identifier, name if isinstance(name, str) else "", state, path))
        if len(listed) < _PER_PAGE:
            return found
        page += 1


def _to_enable(workflows: list[_Workflow]) -> list[_Workflow]:
    # A fork's workflows are `disabled_fork` until its Actions tab's button is clicked; the
    # deploy workflow is enabled from any `disabled_*` state. A workflow the owner switched off
    # (`disabled_manually`, `disabled_inactivity`) is not this command's to switch on.
    return [
        workflow
        for workflow in workflows
        if workflow.state == _FORK_DISABLED
        or (workflow.path == DEPLOY_WORKFLOW_PATH and workflow.state.startswith(_DISABLED_PREFIX))
    ]


def _deploy_workflow(workflows: list[_Workflow]) -> _Workflow | None:
    return next((item for item in workflows if item.path == DEPLOY_WORKFLOW_PATH), None)


def _not_listed(fork: Fork, context: Context) -> str:
    setup_github = _setup_github(context)
    return (
        f"GitHub lists no {DEPLOY_WORKFLOW_PATH} workflow for {fork.full_name} yet. Open"
        f' https://github.com/{fork.full_name}/actions, click "I understand my workflows, go'
        f' ahead and enable them", then run `{setup_github}` again{_address(context)}.'
    )


def _workflow_gap(workflows: list[_Workflow], fork: Fork, context: Context) -> str | None:
    # What `run` would still do about the workflows, or `None` when it would do nothing.
    deploy = _deploy_workflow(workflows)
    if deploy is None:
        return _not_listed(fork, context)
    left = _to_enable(workflows)
    if left:
        names = ", ".join(workflow.name or str(workflow.identifier) for workflow in left)
        return f"These workflows of {fork.full_name} are disabled: {names}."
    if deploy.state != _ACTIVE:
        return f"The workflow {DEPLOY_WORKFLOW_PATH} of {fork.full_name} is {deploy.state}."
    return None


def _oidc_subject(gh: Gh, fork: Fork) -> tuple[bool, str | None]:
    """Return whether the fork's subject is the immutable default one, and its prefix.

    It is only when `use_immutable_subject` and `use_default` are both true. GitHub's
    `sub_claim_prefix` is promised only then, so it is `None` otherwise, and the caller
    requires it with `_required_prefix` once the subject is right.
    """
    answer = _mapping(
        gh.api(_path(fork, "actions/oidc/customization/sub"), step=OIDC_STEP),
        OIDC_STEP,
        "the fork's OIDC subject",
    )
    prefix = answer.get("sub_claim_prefix")
    ready = answer.get("use_immutable_subject") is True and answer.get("use_default") is True
    return ready, prefix if isinstance(prefix, str) else None


def _required_prefix(prefix: str | None) -> str:
    if prefix is None:
        message = "Its answer for the fork's OIDC subject lacks `sub_claim_prefix`."
        raise ProviderRefused(GITHUB, OIDC_STEP, message)
    return prefix


def github_subject(prefix: str) -> str:
    """Return the subject GitHub gives a deploy from `main`: its prefix and the branch's ref."""
    return f"{prefix}:ref:refs/heads/{DEFAULT_GITHUB_BRANCH}"


def trust_subject(document: object) -> str | None:
    """Return the `...:sub` condition of a role's trust policy, or `None` when it holds none.

    `document` is `Role.AssumeRolePolicyDocument`: a dict once botocore has decoded it, or the
    URL-encoded JSON text AWS sends (https://docs.aws.amazon.com/IAM/latest/APIReference/
    API_GetRole.html).
    """
    if isinstance(document, str):
        try:
            document = json.loads(unquote(document))
        except json.JSONDecodeError:
            return None
    if not isinstance(document, dict):
        return None
    statements = document.get("Statement")
    if isinstance(statements, dict):
        statements = [statements]
    if not isinstance(statements, list):
        return None
    key = f"{GITHUB_OIDC_HOST}:sub"
    for statement in statements:
        condition = statement.get("Condition") if isinstance(statement, dict) else None
        equals = condition.get("StringEquals") if isinstance(condition, dict) else None
        value = equals.get(key) if isinstance(equals, dict) else None
        if isinstance(value, list) and len(value) == 1:
            value = value[0]
        if isinstance(value, str):
            return value
    return None


def _role_subject(context: Context) -> str:
    """Return the deploy role's subject.

    Raises:
        CheckRefused: The role is missing, or its trust names no subject.
        ProviderRefused: AWS refused.
    """
    try:
        role = context.providers.aws.iam().get_role(RoleName=DEPLOY_ROLE_NAME)["Role"]
    except ClientError as error:
        code = error.response.get("Error", {}).get("Code", "")
        if code == _ROLE_MISSING:
            setup_aws = _setup_aws(context)
            message = (
                f"The deploy role {DEPLOY_ROLE_NAME} does not exist yet. Run `{setup_aws}` first,"
                f" then `{_setup_github(context)}`{_address(context, each=True)}."
            )
            raise CheckRefused(message) from None
        words = error.response.get("Error", {}).get("Message", "") or str(code)
        raise ProviderRefused(_AWS, OIDC_STEP, words) from None
    except BotoCoreError as error:
        raise ProviderRefused(_AWS, OIDC_STEP, str(error)) from None
    subject = trust_subject(role.get("AssumeRolePolicyDocument"))
    if subject is None:
        message = (
            f"The deploy role {DEPLOY_ROLE_NAME}'s trust policy names no subject. Run"
            f" `{_setup_aws(context)}` again{_address(context)}, which redeploys it from GitHub's"
            " keys."
        )
        raise CheckRefused(message)
    return subject


def _setup_aws(context: Context) -> str:
    # The command that redeploys the deploy role, whole, for a message to suggest.
    return setup_command(context.values, context.saved, "aws")


def _setup_github(context: Context) -> str:
    # The command that runs this stage again, whole, for a message to suggest.
    return setup_command(context.values, context.saved, "github")


def _address(context: Context, *, each: bool = False) -> str:
    # What a message says after its `setup` commands when the saved file holds another address.
    return unsaved_address(context.values, context.saved, each=each)


def _compare_subjects(context: Context, role_subject: str, github: str) -> None:
    if role_subject == github:
        return
    if role_subject.lower() == github.lower():
        message = (
            f"The deploy role trusts the subject {role_subject}, which is GitHub's {github} in"
            " another case, and the trust compares case for case. Run"
            f" `{_setup_aws(context)}` again{_address(context)}, which redeploys the role from"
            " GitHub's own keys."
        )
        raise CheckRefused(message)
    message = (
        f"The deploy role trusts the subject {role_subject}, and GitHub's is {github}. Run"
        f" `{_setup_aws(context)}` again{_address(context)}, which redeploys the role from"
        " GitHub's own keys."
    )
    raise CheckRefused(message)


def _secret_exists(gh: Gh, fork: Fork, name: str) -> bool:
    try:
        gh.api(_path(fork, f"actions/secrets/{name}"), step=SECRETS_STEP)
    except ProviderRefused as refusal:
        if _NOT_FOUND in refusal.words:
            return False
        raise
    return True


def _aws_values(context: Context) -> tuple[str, str]:
    """Return the account's id and the deploy role's ARN, which the `aws` stage recorded.

    Raises:
        CheckRefused: Either is missing: the `aws` stage MUST run first.
    """
    account_id = context.saved.account_id
    role_arn = context.record("aws").get("deploy_role_arn")
    if not account_id or not isinstance(role_arn, str) or not role_arn:
        message = (
            "The aws stage has not recorded the account or the deploy role's ARN. Run"
            f" `{_setup_aws(context)}` first, then `{_setup_github(context)}`"
            f"{_address(context, each=True)}."
        )
        raise CheckRefused(message)
    return account_id, role_arn


# ---- The stage -------------------------------------------------------------------------------


class GithubStage:
    """The `github` stage (docs/epics/v0.10.md, "The stages", 4)."""

    name = STAGE_NAME
    summary = "Check the fork, switch Actions on, and set the deploy's AWS secrets."
    description = (
        "Check that the clone's origin is your fork and not the upstream, and that gh can"
        " administer it.\n"
        "Switch the fork's Actions on, enable its workflows, and make its OIDC subject the"
        " immutable one, and check that it equals the deploy role's, case for case.\n"
        "Set the repository secrets AWS_ACCOUNT_ID and AWS_DEPLOY_ROLE_ARN, once.\n"
        "It needs the aws stage done, and `gh auth login` with the repo scope."
    )

    def check(self, context: Context) -> None:
        """Check `gh`'s sign-in, its scopes and its administration of the fork; read only.

        Raises:
            CheckRefused: `gh` is not signed in, lacks `repo`, the clone's origin
                is not a fork or is the upstream, or `gh`'s account is not the fork's
                administrator.
            ProviderRefused: GitHub refused a read.
        """
        gh = context.providers.gh
        _check_signed_in(gh)
        _check_scopes(gh)
        _check_admin(context)

    def plan(self, context: Context) -> list[str]:  # noqa: ARG002 - The interface has it.
        """Say what `run` would do, calling no provider."""
        return [
            "Read the fork from the clone's origin and GitHub, and save its three keys.",
            "Switch the fork's Actions on if they are off.",
            "Enable the fork's workflows that its Actions tab left disabled, and deploy.yml.",
            "Make the fork's OIDC subject the immutable one, if it is not.",
            f"Check that it equals the subject of the role {DEPLOY_ROLE_NAME}, case for case.",
            (
                f"Set {ACCOUNT_ID_SECRET} and {DEPLOY_ROLE_ARN_SECRET} as repository secrets,"
                " unless they are already set to the same values."
            ),
        ]

    def run(self, context: Context) -> None:
        """Do the stage; run again, it changes only what is not already right.

        Raises:
            CheckRefused: The `aws` stage has not recorded the account or the role's ARN, the
                origin is not a fork, or the deploy role is missing or trusts another subject.
            WaitingOnOwner: GitHub lists no deploy workflow until the owner clicks the button on
                the fork's Actions tab.
            ProviderRefused: GitHub or AWS refused, or GitHub's subject is still not immutable
                after the call that switches it on.
        """
        account_id, role_arn = _aws_values(context)
        fork = read_fork(context)
        record = context.record(STAGE_NAME)
        record[RECORD_REPOSITORY] = fork.full_name
        record[RECORD_OWNER_ID] = fork.owner_id
        record[RECORD_REPOSITORY_ID] = fork.repository_id
        context.save()
        context.out.line(f"The fork is {fork.full_name}.")
        self._switch_actions_on(context, fork)
        prefix = self._make_subject_immutable(context, fork)
        _compare_subjects(context, _role_subject(context), github_subject(prefix))
        context.out.line("The deploy role's subject equals GitHub's, case for case.")
        self._set_secrets(context, fork, account_id, role_arn)

    def state(self, context: Context) -> StageReport:
        """Say whether the stage is done, reading only; `NOT_DONE` names the first that is not.

        Raises:
            ProviderRefused: GitHub or AWS refused a read.
        """
        try:
            detail = self._first_not_done(context)
        except CheckRefused as refusal:
            return StageReport(self.name, StageState.NOT_DONE, str(refusal))
        if detail is not None:
            return StageReport(self.name, StageState.NOT_DONE, detail)
        return StageReport(self.name, StageState.DONE)

    def _first_not_done(self, context: Context) -> str | None:
        gh = context.providers.gh
        fork = read_fork(context)
        if not actions_enabled(gh, fork):
            return f"Actions are off on {fork.full_name}."
        gap = _workflow_gap(_workflows(gh, fork), fork, context)
        if gap is not None:
            return gap
        ready, prefix = _oidc_subject(gh, fork)
        if not ready:
            return f"The OIDC subject of {fork.full_name} is not the immutable one."
        _compare_subjects(context, _role_subject(context), github_subject(_required_prefix(prefix)))
        for name in (ACCOUNT_ID_SECRET, DEPLOY_ROLE_ARN_SECRET):
            if not _secret_exists(gh, fork, name):
                return f"The repository secret {name} is not set on {fork.full_name}."
        return None

    def _switch_actions_on(self, context: Context, fork: Fork) -> None:
        gh = context.providers.gh
        if not actions_enabled(gh, fork):
            gh.api(
                _path(fork, "actions/permissions"),
                method="PUT",
                body={"enabled": True},
                step=ACTIONS_STEP,
            )
            context.out.line(f"Switched Actions on for {fork.full_name}.")
        # A fork's workflows are off until they are enabled (docs/setup-by-hand.md 1.5, 2). The
        # documentation does not say that this call enables a `disabled_fork` one; the walk
        # proves it (E0.10-T04-S01). GitHub lists a fork's workflows only once its Actions tab's
        # button has been clicked, so none listed is the owner's step.
        workflows = _workflows(gh, fork)
        if _deploy_workflow(workflows) is None:
            raise WaitingOnOwner(ACTIONS_STEP, _not_listed(fork, context))
        enabling = _to_enable(workflows)
        for workflow in enabling:
            gh.api(
                _path(fork, f"actions/workflows/{workflow.identifier}/enable"),
                method="PUT",
                step=WORKFLOWS_STEP,
            )
            context.out.line(f"Enabled the workflow {workflow.name or workflow.identifier}.")
        if enabling:
            workflows = _workflows(gh, fork)
        deploy = _deploy_workflow(workflows)
        if deploy is None or deploy.state != _ACTIVE:
            state = "not listed" if deploy is None else deploy.state
            message = f"The workflow {DEPLOY_WORKFLOW_PATH} of {fork.full_name} is {state}."
            raise ProviderRefused(GITHUB, WORKFLOWS_STEP, message)

    def _make_subject_immutable(self, context: Context, fork: Fork) -> str:
        # Returns GitHub's `sub_claim_prefix`, once the subject is the immutable one.
        gh = context.providers.gh
        ready, prefix = _oidc_subject(gh, fork)
        if ready:
            return _required_prefix(prefix)
        gh.api(
            _path(fork, "actions/oidc/customization/sub"),
            method="PUT",
            body={"use_default": True, "use_immutable_subject": True},
            step=OIDC_STEP,
        )
        ready, prefix = _oidc_subject(gh, fork)
        if not ready:
            message = (
                f"The OIDC subject of {fork.full_name} is still not the immutable one after the"
                " call that switches it on."
            )
            raise ProviderRefused(GITHUB, OIDC_STEP, message)
        context.out.line("Made the fork's OIDC subject the immutable one.")
        return _required_prefix(prefix)

    def _set_secrets(self, context: Context, fork: Fork, account_id: str, role_arn: str) -> None:
        gh = context.providers.gh
        record = context.record(STAGE_NAME)
        wanted = (
            (ACCOUNT_ID_SECRET, account_id, RECORD_ACCOUNT_ID_SET),
            (DEPLOY_ROLE_ARN_SECRET, role_arn, RECORD_DEPLOY_ROLE_ARN_SET),
        )
        for name, value, key in wanted:
            if record.get(key) == value and _secret_exists(gh, fork, name):
                context.out.line(f"The secret {name} is already set.")
                continue
            gh.secret_set(name, value, fork.full_name, step=SECRETS_STEP)
            record[key] = value
            context.save()
            context.out.line(f"Set the secret {name}.")


def set_instance_variable(context: Context, fork: Fork, instance: Mapping[str, object]) -> None:
    """Set the repository variable `ITINERARYWATCH_INSTANCE` to `instance`, as JSON.

    E0.10-T03-S01's `deploy` stage calls this once, after every derived value is known (the
    epic's stage 7); this stage does not. The value goes on standard input, as
    `gh variable set` reads it when no `--body` is given
    (https://cli.github.com/manual/gh_variable_set). No message names a value.

    Raises:
        ProviderRefused: `gh` refused.
    """
    context.providers.gh.gh(
        ["variable", "set", INSTANCE_VARIABLE, "--repo", fork.full_name],
        step=VARIABLE_STEP,
        stdin=json.dumps(instance, indent=2) + "\n",
    )
    context.out.line(f"Set the repository variable {INSTANCE_VARIABLE}.")


STAGE = GithubStage()
