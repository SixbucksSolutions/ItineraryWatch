"""The owner's values: their keys, their sources, their defaults and their checks (D167).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The owner's values") is
the table this follows.

- **The keys are snake case**, each the name of its flag (`--admin-email` is `admin_email`).
- **A value comes from a flag, else the `--values` file, else the saved file, else its default.**
  `domain` MUST come from a flag or the `--values` file, since it names the saved file (D175).
- **No default MAY be Terry's own value** (D147, 6): `aws_region` has none.
- **The checks are `itinerarywatch_infra.config`'s**, run on the keys the values derive, and
  reported by the owner's own key. None of them is copied here. `admin_email` has a check of its
  own, since no key of the instance holds it.
- **A locked value MUST NOT change once a stage has finished** (D175): changing it means a
  teardown, then a setup.
"""

import json
import re
from dataclasses import dataclass
from typing import TYPE_CHECKING

from itinerarywatch_infra.config import InstanceError, parse_instance
from itinerarywatch_setup.derive import PLACEHOLDER_DERIVED, instance_values
from itinerarywatch_setup.errors import CheckRefused, UsageError
from itinerarywatch_setup.suggest import command, value_flag

if TYPE_CHECKING:
    from collections.abc import Mapping
    from pathlib import Path

    from itinerarywatch_setup.saved import SavedState

VALUE_KEYS: tuple[str, ...] = (
    "domain",
    "admin_email",
    "aws_region",
    "api_subdomain",
    "sender_name",
    "check_time",
    "bootstrap_qualifier",
    "web_worker_name",
    "aws_profile",
)
REQUIRED_KEYS: tuple[str, ...] = ("domain", "admin_email", "aws_region")
# Generic names, none of them Terry's instance's (D147, 6).
DEFAULTS: dict[str, str] = {
    "api_subdomain": "api",
    "sender_name": "summaries",
    "check_time": "09:00",
    "bootstrap_qualifier": "iwatch",
    "web_worker_name": "itinerarywatch-web",
}
# The environment variable `aws_profile` defaults to; with neither, boto3's own default applies.
AWS_PROFILE_VARIABLE = "AWS_PROFILE"
# What `values --skeleton` puts in a required key, which is no value when it is left there.
REQUIRED_MARK = "<required>"
# The values a finished stage depends on (D175): each names something a stage made, so a change
# MUST go through a teardown and a setup.
LOCKED_KEYS: tuple[str, ...] = (
    "domain",
    "aws_region",
    "bootstrap_qualifier",
    "api_subdomain",
    "web_worker_name",
)

# The owner's key each of the instance's derived keys comes from, so that a refusal by
# `parse_instance` names the key the owner gave (docs/epics/v0.10.md, "The owner's values").
_OWNER_KEY_OF_INSTANCE_KEY = {
    "domain": "domain",
    "webOrigin": "domain",
    "emailDomain": "domain",
    "apiDomainName": "api_subdomain",
    "emailSender": "sender_name",
    "awsRegion": "aws_region",
    "checkerScheduleTime": "check_time",
    "bootstrapQualifier": "bootstrap_qualifier",
    "webWorkerName": "web_worker_name",
}
# `parse_instance`'s refusal of one value: `ITINERARYWATCH_INSTANCE's <key> is not valid: <why>`.
_INSTANCE_REFUSAL = re.compile(r"\S+'s (?P<key>[A-Za-z]+) is not valid: (?P<why>.*)", re.DOTALL)
_MIN_EMAIL_DOMAIN_LABELS = 2


@dataclass(frozen=True)
class OwnerValues:
    """The owner's values, resolved and checked (D167).

    Attributes:
        domain: The instance's domain, where the web app is served.
        admin_email: The first admin's address, lower-cased (D164).
        aws_region: The AWS Region the instance runs in.
        api_subdomain: The API's subdomain of `domain`.
        sender_name: The local part of the address summaries are sent from.
        check_time: The dispatcher's daily time, `HH:MM` in UTC.
        bootstrap_qualifier: The CDK bootstrap's qualifier.
        web_worker_name: The web app's Worker's name.
        aws_profile: The AWS profile the command uses, or `None` for boto3's default.
    """

    domain: str
    admin_email: str
    aws_region: str
    api_subdomain: str
    sender_name: str
    check_time: str
    bootstrap_qualifier: str
    web_worker_name: str
    aws_profile: str | None

    def to_json(self) -> dict[str, str | None]:
        """Return every value by its snake-case key, in `VALUE_KEYS`' order."""
        return {key: getattr(self, key) for key in VALUE_KEYS}


def flag_name(key: str) -> str:
    """Return a value's flag: `admin_email` is `--admin-email` (D167)."""
    return value_flag(key)


def _named(key: str) -> str:
    # How a message names a value: its flag and its key in the values file.
    return f"{flag_name(key)} ({key} in the values file)"


def read_values_file(path: Path) -> dict[str, object]:
    """Read the `--values` file: one JSON object whose keys are the values' snake-case names.

    Args:
        path: The file the owner named.

    Returns:
        The object's keys and values, unchecked but for the keys.

    Raises:
        UsageError: The file cannot be read, is not a JSON object, or holds a key that is not
            known, so that a misspelt key or a secret put in by mistake is not ignored (D168).
    """
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        message = f"The values file {path} cannot be read: {error.strerror or error}."
        raise UsageError(message) from None
    try:
        document = json.loads(text)
    except json.JSONDecodeError as error:
        message = f"The values file {path} is not JSON: {error.msg}, at line {error.lineno}."
        raise UsageError(message) from None
    if not isinstance(document, dict):
        message = f"The values file {path} is not a JSON object."
        raise UsageError(message)
    unknown = sorted(key for key in document if key not in VALUE_KEYS)
    if unknown:
        message = (
            f"The values file {path} holds keys that are not known: {', '.join(unknown)}. The"
            f" keys are: {', '.join(VALUE_KEYS)}."
        )
        raise UsageError(message)
    return dict(document)


def _given(source: Mapping[str, object] | None, key: str) -> object:
    # A key that is absent, `null`, or still the skeleton's mark gives no value.
    if source is None:
        return None
    value = source.get(key)
    if value == REQUIRED_MARK:
        return None
    return value


def resolve_values(
    flags: Mapping[str, str | None],
    file_values: Mapping[str, object] | None,
    saved_values: Mapping[str, object] | None,
    environ: Mapping[str, str],
) -> OwnerValues:
    """Resolve each value from its sources, then check them all.

    A value comes from its flag, else the `--values` file, else the saved file, else its default.
    `domain` comes only from a flag or the file (D175); `admin_email` is lower-cased (D164);
    `aws_profile` defaults to `AWS_PROFILE` in `environ`.

    Args:
        flags: The flags given, by snake-case key; `None` is a flag not given.
        file_values: The `--values` file's object, if one was given.
        saved_values: The saved file's values, if there is a saved file.
        environ: The process's environment.

    Returns:
        The values, checked by `check_values`.

    Raises:
        UsageError: A required value is missing, a value is not a string, or a check refused one.
    """
    resolved: dict[str, str | None] = {}
    for key in VALUE_KEYS:
        sources = (flags, file_values) if key == "domain" else (flags, file_values, saved_values)
        value: object = None
        for source in sources:
            value = _given(source, key)
            if value is not None:
                break
        if value is None:
            if key in REQUIRED_KEYS:
                where = "a flag or the values file" if key == "domain" else "any source"
                skeleton_command = command("values", flags=("--skeleton",))
                message = (
                    f"The value {_named(key)} is required, and {where} gave none. Run"
                    f" `{skeleton_command}` for a values file to fill in."
                )
                raise UsageError(message)
            value = environ.get(AWS_PROFILE_VARIABLE) if key == "aws_profile" else DEFAULTS[key]
        if value is not None and not isinstance(value, str):
            message = f"The value {_named(key)} is not valid: {value!r} is not a string."
            raise UsageError(message)
        resolved[key] = value
    admin_email = resolved["admin_email"]
    if admin_email is not None:
        resolved["admin_email"] = admin_email.lower()
    values = OwnerValues(
        domain=str(resolved["domain"]),
        admin_email=str(resolved["admin_email"]),
        aws_region=str(resolved["aws_region"]),
        api_subdomain=str(resolved["api_subdomain"]),
        sender_name=str(resolved["sender_name"]),
        check_time=str(resolved["check_time"]),
        bootstrap_qualifier=str(resolved["bootstrap_qualifier"]),
        web_worker_name=str(resolved["web_worker_name"]),
        aws_profile=resolved["aws_profile"],
    )
    check_values(values)
    return values


def _owner_words(text: str) -> str:
    # Names each of the instance's keys in `text` by the owner's key, so that no camel-case key
    # the owner never wrote reaches them.
    for instance_key, owner_key in _OWNER_KEY_OF_INSTANCE_KEY.items():
        if instance_key != owner_key:
            text = re.sub(rf"\b{instance_key}\b", owner_key, text)
    return text


def _check_admin_email(address: str) -> None:
    # One `@`, a non-empty local part with no space, and a domain of two or more labels. No
    # instance key holds it, so no check of `itinerarywatch_infra.config` covers it.
    local, at, domain = address.partition("@")
    labels = domain.split(".")
    if (
        not at
        or not local
        or "@" in domain
        or any(character.isspace() for character in address)
        or len(labels) < _MIN_EMAIL_DOMAIN_LABELS
        or not all(labels)
    ):
        message = (
            f"The value {_named('admin_email')} is not valid: {address!r} is not an email"
            " address, such as admin@example.com."
        )
        raise UsageError(message)


def check_values(values: OwnerValues) -> None:
    """Check the owner's values, naming a bad one by the owner's own key.

    It runs `itinerarywatch_infra.config.parse_instance` on the keys the values derive with
    `derive.PLACEHOLDER_DERIVED`, `webWorkerName` among them, and copies none of its checks (D166,
    D167). `admin_email` and `aws_profile` are checked here, since no key of the instance holds
    them.

    Raises:
        UsageError: A value is not valid; the message names its flag and its key.
    """
    try:
        parse_instance(json.dumps(instance_values(values, PLACEHOLDER_DERIVED)))
    except InstanceError as error:
        refusal = _INSTANCE_REFUSAL.fullmatch(str(error))
        if refusal is None:
            raise UsageError(_owner_words(str(error))) from None
        key = _OWNER_KEY_OF_INSTANCE_KEY.get(refusal["key"], refusal["key"])
        message = f"The value {_named(key)} is not valid: {_owner_words(refusal['why'])}"
        raise UsageError(message) from None
    _check_admin_email(values.admin_email)
    if values.aws_profile is not None and not values.aws_profile.strip():
        message = f"The value {_named('aws_profile')} is not valid: it is empty."
        raise UsageError(message)


def check_locked(values: OwnerValues, saved: SavedState) -> None:
    """Refuse a locked value that differs from the saved file's once a stage has finished (D175).

    A stage is finished once the runner has recorded `finished` in its part of the saved file.
    Each of `LOCKED_KEYS` names something a stage made, so it MUST NOT change quietly: changing
    it means a teardown with the value the instance was set up with, then a setup with the new,
    and the message gives both commands whole, each with the value as a flag (`suggest.command`).

    Raises:
        CheckRefused: A locked value differs; the message names its snake-case key.
    """
    if not any(stage.get("finished") is True for stage in saved.stages.values()):
        return
    current = values.to_json()
    old = {
        key: recorded
        for key in LOCKED_KEYS
        if (recorded := saved.values.get(key)) is not None and current[key] != recorded
    }
    if not old:
        return
    # Every locked value that changed, since a teardown and a setup with only the first would set
    # the instance up with the others' old values.
    differ = " ".join(
        f"The value {key} is {current[key]!r}, but this instance was set up with {recorded!r}, and"
        " a finished stage depends on it."
        for key, recorded in old.items()
    )
    # The teardown takes the values as they were set up: a flag beats a `--values` file that holds
    # the new ones, and the saved file holds the rest. For `domain` the old one names the file.
    teardown = command(
        "teardown",
        domain=old.get("domain", values.domain),
        values={key: recorded for key, recorded in old.items() if key != "domain"},
    )
    # The teardown saves the values it ran with, the old ones, so the setup is given the new.
    setup = setup_command(values, saved)
    message = (
        f"{differ} Changing {' and '.join(old)} means `{teardown}`, then `{setup}`"
        f"{unsaved_address(values, saved)}."
    )
    raise CheckRefused(message)


def unsaved_values(values: OwnerValues, saved: SavedState) -> dict[str, str]:
    """Return the values given now that the saved file does not hold, for a suggested command.

    A run that saves nothing, which is `status` and one `check_locked` refused, leaves the saved
    file with the earlier ones, or none: a `status` before any `setup` has no saved file, whose
    state `cli` makes with no values (E0.11-T01-S03). A command it suggests MUST give these as
    flags, or it would stop with exit 2 or set the instance up with other values. `domain` is
    every command's own flag, and `admin_email` is not among them: `unsaved_address` has its words.
    **A value that is its default, where the saved file holds none, is left out**: the command
    takes the default again.
    """
    return {
        key: value
        for key, value in values.to_json().items()
        if key not in ("domain", "admin_email")
        and value is not None
        and value != saved.values.get(key)
        and not (key not in saved.values and value == DEFAULTS.get(key))
    }


def unsaved_address(values: OwnerValues, saved: SavedState, *, each: bool = False) -> str:
    """Return what to say after a suggested `setup` when the saved file holds another address.

    It is empty when the saved file holds the `admin_email` given now. The address itself is not
    written out (D92, D184, 4). **`each` is for a sentence with two commands**, which it follows:
    "`A` first, then `B`, each with --admin-email and the address given now".
    """
    if saved.values.get("admin_email") == values.admin_email:
        return ""
    words = f"with {flag_name('admin_email')} and the address given now"
    return f", each {words}" if each else f" {words}"


def setup_command(values: OwnerValues, saved: SavedState, stage: str | None = None) -> str:
    """Return the `setup` command a message suggests, whole: `setup` or `setup <stage>`.

    **It is the one way a stage suggests a `setup`** (E0.11-T01-S03): `uv run itinerarywatch`, the
    subcommand, `--domain`, and the values given now that the saved file does not hold
    (`unsaved_values`), so that it is whole where `status` has saved nothing. `admin_email` is not
    a flag in it, since an address is never written out: the message says so after the command,
    with `unsaved_address`. Where the saved file holds the values given, the command is the one
    without them, as it was.
    """
    return command("setup", stage, domain=values.domain, values=unsaved_values(values, saved))


def skeleton() -> dict[str, object]:
    """Return a values file to fill in: every key, the defaults, the required ones marked (D167).

    It is `values --skeleton`'s output, as AWS's `--generate-cli-skeleton`.
    """
    document: dict[str, object] = {}
    for key in VALUE_KEYS:
        if key in REQUIRED_KEYS:
            document[key] = REQUIRED_MARK
        else:
            document[key] = DEFAULTS.get(key)
    return document
