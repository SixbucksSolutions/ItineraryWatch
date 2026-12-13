"""Tests of the owner's values: sources, defaults and checks (D167, E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. The precedence is a flag over the `--values`
file, over the saved file, over the default; a bad value is refused, named by the owner's
snake-case key and never by the instance's camel-case one.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_setup.errors import UsageError
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.values import (
    DEFAULTS,
    REQUIRED_KEYS,
    VALUE_KEYS,
    OwnerValues,
    check_values,
    flag_name,
    read_values_file,
    resolve_values,
    skeleton,
)
from tests.setup_rig import owner_values

if TYPE_CHECKING:
    from collections.abc import Mapping
    from pathlib import Path

REQUIRED: dict[str, object] = {
    "domain": "example.com",
    "admin_email": "admin@example.com",
    "aws_region": "eu-west-1",
}
# The snake-case key an instance's camel-case key is reported by (docs/epics/v0.10.md, "The owner's
# values").
CAMEL_KEYS = (
    "checkerScheduleTime",
    "apiDomainName",
    "emailSender",
    "awsRegion",
    "bootstrapQualifier",
)


def _resolve(
    flags: Mapping[str, str | None] | None = None,
    file_values: Mapping[str, object] | None = None,
    saved_values: Mapping[str, object] | None = None,
    environ: Mapping[str, str] | None = None,
) -> OwnerValues:
    return resolve_values(flags or {}, file_values, saved_values, environ or {})


def test_the_keys_and_their_defaults() -> None:
    """D167 and docs/epics/v0.10.md: nine keys, three required, five defaults, none Terry's."""
    assert set(VALUE_KEYS) == {
        "domain",
        "admin_email",
        "aws_region",
        "api_subdomain",
        "sender_name",
        "check_time",
        "bootstrap_qualifier",
        "web_worker_name",
        "aws_profile",
    }
    assert set(REQUIRED_KEYS) == {"domain", "admin_email", "aws_region"}
    assert DEFAULTS == {
        "api_subdomain": "api",
        "sender_name": "summaries",
        "check_time": "09:00",
        "bootstrap_qualifier": "iwatch",
        "web_worker_name": "itinerarywatch-web",
    }


@pytest.mark.parametrize(
    ("key", "flag"),
    [
        ("domain", "--domain"),
        ("admin_email", "--admin-email"),
        ("aws_region", "--aws-region"),
        ("api_subdomain", "--api-subdomain"),
        ("sender_name", "--sender-name"),
        ("check_time", "--check-time"),
        ("bootstrap_qualifier", "--bootstrap-qualifier"),
        ("web_worker_name", "--web-worker-name"),
        ("aws_profile", "--aws-profile"),
    ],
)
def test_a_key_is_its_flag_in_snake_case(key: str, flag: str) -> None:
    """D167: `--admin-email` is `admin_email` in the file."""
    assert flag_name(key) == flag


def test_every_default_is_used_when_nothing_else_gives_the_value() -> None:
    """The three required values alone resolve, with the five defaults and no profile."""
    values = _resolve(file_values=REQUIRED)
    assert values.api_subdomain == "api"
    assert values.sender_name == "summaries"
    assert values.check_time == "09:00"
    assert values.bootstrap_qualifier == "iwatch"
    assert values.web_worker_name == "itinerarywatch-web"
    assert values.aws_profile is None
    assert values.to_json() == {**REQUIRED, **DEFAULTS, "aws_profile": None}


def test_the_profile_defaults_to_aws_profile_in_the_environment() -> None:
    """docs/epics/v0.10.md: `aws_profile`'s default is `AWS_PROFILE`; a flag still wins."""
    assert _resolve(
        file_values=REQUIRED, environ={"AWS_PROFILE": "example-profile"}
    ).aws_profile == ("example-profile")
    flagged = _resolve(
        {"aws_profile": "flag-profile"}, REQUIRED, environ={"AWS_PROFILE": "example-profile"}
    )
    assert flagged.aws_profile == "flag-profile"


@pytest.mark.parametrize(
    ("key", "flag_value", "file_value", "saved_value", "default"),
    [
        ("check_time", "10:00", "10:30", "11:00", "09:00"),
        ("sender_name", "news", "digest", "updates", "summaries"),
        ("api_subdomain", "gateway", "service", "backend", "api"),
        ("bootstrap_qualifier", "flagq", "fileq", "savedq", "iwatch"),
    ],
)
def test_a_flag_beats_the_file_beats_the_saved_file_beats_the_default(
    key: str, flag_value: str, file_value: str, saved_value: str, default: str
) -> None:
    """D167: "a flag overrides the same key in the file", and the saved file is the next layer."""
    saved = {**REQUIRED, key: saved_value}
    file_values = {**REQUIRED, key: file_value}
    flags = {key: flag_value}
    assert getattr(_resolve(flags, file_values, saved), key) == flag_value
    assert getattr(_resolve({}, file_values, saved), key) == file_value
    assert getattr(_resolve({key: None}, file_values, saved), key) == file_value
    assert getattr(_resolve({}, REQUIRED, saved), key) == saved_value
    assert getattr(_resolve({}, REQUIRED, REQUIRED), key) == default


def test_the_saved_file_may_give_the_required_values_but_the_domain() -> None:
    """The saved file fills what a run leaves out, an address and a region included."""
    values = _resolve(
        {"domain": "example.com"},
        None,
        {"admin_email": "a@example.com"} | {"aws_region": "eu-west-2"},
    )
    assert values.admin_email == "a@example.com"
    assert values.aws_region == "eu-west-2"


@pytest.mark.parametrize("key", REQUIRED_KEYS)
def test_a_missing_required_value_is_a_usage_error_naming_its_flag_and_key(key: str) -> None:
    """D167: `domain`, `admin_email` and `aws_region` have no default."""
    given = {name: value for name, value in REQUIRED.items() if name != key}
    with pytest.raises(UsageError) as stop:
        _resolve(file_values=given)
    assert stop.value.code == ExitCode.USAGE
    assert flag_name(key) in str(stop.value)
    assert key in str(stop.value)


def test_the_domain_comes_from_a_flag_or_the_file_never_from_the_saved_file_alone() -> None:
    """The architect's rule: a domain only the saved file holds is not a domain given.

    The saved file is found by the domain, so a run that names none has not said which instance.
    """
    saved = {**REQUIRED}
    with pytest.raises(UsageError, match="domain"):
        _resolve({}, None, saved)
    assert _resolve({"domain": "example.com"}, None, saved).domain == "example.com"
    assert _resolve({}, {"domain": "example.com"}, saved).domain == "example.com"


def test_an_admin_email_is_lower_cased() -> None:
    """D164: the address SES verifies and Clerk invites is in lower case."""
    values = _resolve(file_values={**REQUIRED, "admin_email": "Admin@Example.COM"})
    assert values.admin_email == "admin@example.com"


def test_the_json_of_the_values_has_every_key() -> None:
    """`to_json` is the snake-case form the saved file holds, every key, `None` for no profile."""
    assert list(owner_values().to_json()) == list(VALUE_KEYS)


def test_the_skeleton_has_every_key_with_defaults_and_marked_required_ones() -> None:
    """D167: `values --skeleton` is `--generate-cli-skeleton`: every key, defaults filled in."""
    document = skeleton()
    assert list(document) == list(VALUE_KEYS)
    for key in REQUIRED_KEYS:
        assert document[key] == "<required>"
    for key, value in DEFAULTS.items():
        assert document[key] == value
    assert document["aws_profile"] is None
    assert json.loads(json.dumps(document)) == document


def test_a_skeleton_with_the_required_values_filled_in_resolves() -> None:
    """The file an owner makes from the skeleton is accepted, `null` profile and all."""
    document = {**skeleton(), **REQUIRED}
    assert _resolve(file_values=document).to_json() == {**REQUIRED, **DEFAULTS, "aws_profile": None}


def test_a_skeleton_left_as_it_is_is_refused() -> None:
    """A required value still marked `<required>` is no value."""
    with pytest.raises(UsageError):
        _resolve(file_values=skeleton())


def test_an_unknown_key_in_the_file_is_refused_naming_it(tmp_path: Path) -> None:
    """A misspelt key MUST NOT be ignored."""
    path = tmp_path / "values.json"
    path.write_text(json.dumps({**REQUIRED, "admin_emial": "x@example.com"}), encoding="utf-8")
    with pytest.raises(UsageError, match="admin_emial"):
        read_values_file(path)


def test_a_values_file_is_read_as_the_keys_it_holds(tmp_path: Path) -> None:
    """The file's keys come back as they are, for `resolve_values` to layer."""
    path = tmp_path / "values.json"
    path.write_text(json.dumps({**REQUIRED, "check_time": "08:15"}), encoding="utf-8")
    assert read_values_file(path) == {**REQUIRED, "check_time": "08:15"}


@pytest.mark.parametrize("text", ["{", "[]", '"example.com"', "null", ""])
def test_a_values_file_that_is_not_a_json_object_is_refused(tmp_path: Path, text: str) -> None:
    """The whole file is refused, as a usage error."""
    path = tmp_path / "values.json"
    path.write_text(text, encoding="utf-8")
    with pytest.raises(UsageError):
        read_values_file(path)


def test_a_values_file_that_is_not_there_is_a_usage_error(tmp_path: Path) -> None:
    """A path that names nothing is the owner's mistake, not an unexpected failure."""
    with pytest.raises(UsageError):
        read_values_file(tmp_path / "missing.json")


@pytest.mark.parametrize(
    ("key", "value"),
    [("domain", 5), ("check_time", 9.3), ("aws_region", ["eu-west-1"]), ("sender_name", True)],
)
def test_a_value_that_is_not_a_string_is_refused(key: str, value: object) -> None:
    """Every value is text, as the flags give them."""
    with pytest.raises(UsageError, match=key):
        _resolve(file_values={**REQUIRED, key: value})


@pytest.mark.parametrize(
    ("key", "bad"),
    [
        ("check_time", "12:00"),  # After the checks' latest time, 11:45 (config.checker_config_of).
        ("check_time", "9am"),
        ("check_time", "9:30"),
        ("domain", "Example.com"),
        ("domain", "example"),
        ("aws_region", "Europe"),
        ("bootstrap_qualifier", "has-dash"),
        ("bootstrap_qualifier", "waytoolongqualifier"),
        ("sender_name", "has space"),
        ("sender_name", "Summaries"),
        ("api_subdomain", "Api"),
        ("api_subdomain", "-api"),
    ],
)
def test_a_bad_value_is_refused_by_the_owners_key_and_not_the_instances(key: str, bad: str) -> None:
    """`itinerarywatch_infra.config`'s check refuses it; the owner reads their own key."""
    with pytest.raises(UsageError) as stop:
        _resolve(file_values={**REQUIRED, key: bad})
    message = str(stop.value)
    assert key in message
    for camel in CAMEL_KEYS:
        assert camel not in message
    assert stop.value.code == ExitCode.USAGE


@pytest.mark.parametrize(
    "bad",
    ["not-an-address", "a@b", "a b@example.com", "@example.com", "a@@example.com", "a@", ""],
)
def test_a_bad_admin_email_is_refused(bad: str) -> None:
    """One `@`, a local part with no space, a domain of two or more labels."""
    with pytest.raises(UsageError, match="admin_email"):
        _resolve(file_values={**REQUIRED, "admin_email": bad})


@pytest.mark.parametrize("bad", ["Has_Underscore", "-leading", "trailing-", "", "x" * 64, "UPPER"])
def test_a_bad_web_worker_name_is_refused(bad: str) -> None:
    """Config's `webWorkerName` check refuses it, named by the owner's key (E0.10-T01-S03)."""
    with pytest.raises(UsageError, match="web_worker_name") as caught:
        _resolve(file_values={**REQUIRED, "web_worker_name": bad})
    assert "webWorkerName" not in str(caught.value)


@pytest.mark.parametrize("good", ["a", "x" * 63, "my-worker-2", "9lives"])
def test_a_good_web_worker_name_is_accepted(good: str) -> None:
    """The longest name and the shortest both pass."""
    assert _resolve(file_values={**REQUIRED, "web_worker_name": good}).web_worker_name == good


def test_check_values_accepts_good_values_and_refuses_bad_ones() -> None:
    """`check_values` is the check alone, on values already resolved."""
    check_values(owner_values())
    with pytest.raises(UsageError, match="check_time"):
        check_values(owner_values(check_time="12:00"))
    with pytest.raises(UsageError, match="aws_region"):
        check_values(owner_values(aws_region="nowhere"))
