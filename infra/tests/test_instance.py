"""Tests of the instance's values, `ITINERARYWATCH_INSTANCE` (E0.9-T01-S01, D147 6).

RFC 2119 keywords; the capitals are load-bearing. A missing and a malformed value each MUST stop
synthesis, naming the value; a missing variable MUST stop it, naming the variable.
"""

import json
from dataclasses import replace

import pytest

from app import build
from itinerarywatch_infra.config import (
    DEFAULT_WEB_WORKER_NAME,
    INSTANCE_KEYS,
    INSTANCE_VARIABLE,
    KEY_WEB_WORKER_NAME,
    OPTIONAL_INSTANCE_KEYS,
    InstanceError,
    parse_instance,
)
from tests.instance import EXAMPLE, EXAMPLE_PATH, MISSING, build_with, instance, instance_text

# The keys every instance MUST give (D150), which D169 leaves at 17.
REQUIRED_KEY_COUNT = 17

# A malformed value for each key, and what the refusal says beside the key.
MALFORMED: dict[str, object] = {
    "domain": "Example.com",
    "apiDomainName": "api..example.com",
    "webOrigin": "https://example.com/",
    "clerkIssuer": "http://clerk.example.com",
    "clerkPublicKey": "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----",
    "clerkPublishableKey": "pk_prod_Y2xlcmsuZXhhbXBsZS5jb20k",
    "clerkFrontendApiOrigin": "https://clerk.example.com/",
    "emailDomain": "example",
    "emailSender": "summaries",
    "awsRegion": "Europe",
    "checkerScheduleTime": "9:30",
    "apiCertificateId": "arn:aws:acm:eu-west-1:123456789012:certificate/x",
    "cloudflareZoneId": "0123456789ABCDEF0123456789ABCDEF",
    "githubRepository": "example-owner",
    "githubOwnerId": "12ab",
    "githubRepositoryId": 0,
    "bootstrapQualifier": "has-dash",
}


def test_the_example_holds_every_key_once_and_is_accepted() -> None:
    """`instance.example.json` is the full list, in the order infra/README.md documents."""
    assert list(EXAMPLE) == list(INSTANCE_KEYS)
    assert set(MALFORMED) == set(INSTANCE_KEYS)
    parsed = parse_instance(EXAMPLE_PATH.read_text(encoding="utf-8"))
    assert parsed.aws_region == EXAMPLE["awsRegion"]
    assert parsed.clerk_public_key.endswith("-----END PUBLIC KEY-----\n")


def test_the_example_holds_example_values_only() -> None:
    """Its domains are `example.com`'s, and nothing in it names another domain (D147, 6)."""
    for key in ("domain", "apiDomainName", "emailDomain"):
        assert str(EXAMPLE[key]).endswith("example.com"), key
    for key in ("webOrigin", "clerkIssuer", "clerkFrontendApiOrigin"):
        assert str(EXAMPLE[key]).startswith("https://"), key
        assert str(EXAMPLE[key]).endswith("example.com"), key
    assert str(EXAMPLE["emailSender"]).endswith("@example.com")
    assert str(EXAMPLE["clerkPublishableKey"]).startswith("pk_test_")


@pytest.mark.parametrize("text", [None, "", "  \n"])
def test_a_missing_variable_stops_synthesis_naming_it(
    text: str | None, monkeypatch: pytest.MonkeyPatch
) -> None:
    """`app.py` reads the variable; with none, synthesis stops and says which to set."""
    if text is None:
        monkeypatch.delenv(INSTANCE_VARIABLE)
    else:
        monkeypatch.setenv(INSTANCE_VARIABLE, text)
    with pytest.raises(InstanceError, match=f"^{INSTANCE_VARIABLE} is not set"):
        build({"aws:cdk:bundling-stacks": []})


@pytest.mark.parametrize(
    ("text", "words"),
    [
        ("{", "is not JSON"),
        ("[]", "is not a JSON object"),
        ('"example.com"', "is not a JSON object"),
        ("null", "is not a JSON object"),
    ],
)
def test_a_variable_that_is_not_a_json_object_stops_synthesis(text: str, words: str) -> None:
    """The whole value is refused, naming the variable."""
    with pytest.raises(InstanceError, match=f"^{INSTANCE_VARIABLE} {words}"):
        parse_instance(text)


def test_the_app_reads_the_variable(monkeypatch: pytest.MonkeyPatch) -> None:
    """With no instance given, `build` reads `ITINERARYWATCH_INSTANCE` from its environment."""
    monkeypatch.setenv(INSTANCE_VARIABLE, instance_text({"awsRegion": "ap-southeast-2"}))
    app = build({"aws:cdk:bundling-stacks": []})
    assert {stack.region for stack in app.node.children if hasattr(stack, "region")} == {
        "ap-southeast-2"
    }


@pytest.mark.parametrize("key", INSTANCE_KEYS)
def test_a_missing_value_stops_synthesis_naming_it(key: str) -> None:
    """Every key is required: no value of any instance is a default (D147, 6)."""
    with pytest.raises(InstanceError, match=f"^{INSTANCE_VARIABLE}'s {key} is missing"):
        build_with({key: MISSING})


@pytest.mark.parametrize("key", INSTANCE_KEYS)
def test_a_malformed_value_stops_synthesis_naming_it(key: str) -> None:
    """Each key's check, the one the stack's settings had before they moved here."""
    with pytest.raises(InstanceError, match=f"^{INSTANCE_VARIABLE}'s {key} is not valid"):
        build_with({key: MALFORMED[key]})


NULLABLE = ("apiCertificateId", "cloudflareZoneId")


@pytest.mark.parametrize("key", [key for key in INSTANCE_KEYS if key not in NULLABLE])
def test_a_null_value_is_refused_naming_it(key: str) -> None:
    """Only the certificate's id and the zone's id MAY be `null`."""
    with pytest.raises(InstanceError, match=f"{key} is not valid"):
        instance({key: None})


def test_a_null_zone_id_means_dns_not_on_cloudflare() -> None:
    """D116: `null` is no zone, and the deploy's CNAME step skips; a missing key is refused."""
    assert instance({"cloudflareZoneId": None}).cloudflare_zone_id is None
    with pytest.raises(InstanceError, match="cloudflareZoneId is missing; it is `null`"):
        instance({"cloudflareZoneId": MISSING})


def test_a_null_certificate_id_means_no_custom_domain() -> None:
    """D115: `null` makes the API with no custom domain, which a missing key does not."""
    assert instance({"apiCertificateId": None}).api_certificate_id is None


@pytest.mark.parametrize("key", ["clerkSecretKey", "webOrign", "CLOUDFLARE_API_TOKEN"])
def test_an_unknown_key_stops_synthesis_naming_it(key: str) -> None:
    """A misspelt key, or a secret put in by mistake, is refused by name."""
    text = json.dumps({**EXAMPLE, key: "x"})
    with pytest.raises(InstanceError, match=f"not known: {key}"):
        parse_instance(text)


def test_the_web_origin_is_the_domains() -> None:
    """The web app is served at `domain`, so `webOrigin` MUST be `https://` and it."""
    with pytest.raises(InstanceError, match=r"webOrigin is not valid: .* the instance's domain"):
        instance({"webOrigin": "https://www.example.com"})
    both = instance({"domain": "www.example.com", "webOrigin": "https://www.example.com"})
    assert both.web_origin == "https://www.example.com"


def test_the_publishable_key_names_the_frontend_api() -> None:
    """A key of another Clerk instance is refused, as the web build refuses it."""
    other = "pk_live_Y2xlcmsuZXhhbXBsZS5vcmck"
    with pytest.raises(InstanceError, match=r"clerkPublishableKey is not valid: .* another"):
        instance({"clerkPublishableKey": other})
    matched = instance(
        {"clerkPublishableKey": other, "clerkFrontendApiOrigin": "https://clerk.example.org"}
    )
    assert matched.clerk_publishable_key == other


def test_github_ids_are_taken_as_numbers_too() -> None:
    """GitHub's API gives ids as numbers, so a JSON number is read as its digits."""
    parsed = instance({"githubOwnerId": 999999990001, "githubRepositoryId": 999999990002})
    assert (parsed.github_owner_id, parsed.github_repository_id) == ("999999990001", "999999990002")
    with pytest.raises(InstanceError, match="githubOwnerId is not valid"):
        instance({"githubOwnerId": True})


@pytest.mark.parametrize(
    "region", ["eu-west-1", "us-east-2", "ap-southeast-1", "us-gov-west-1", "il-central-1"]
)
def test_a_region_name_is_accepted(region: str) -> None:
    """Any AWS Region's name: the region is a value (D147, 6)."""
    assert instance({"awsRegion": region}).aws_region == region


@pytest.mark.parametrize("region", ["", "eu-west", "EU-WEST-1", "eu_west_1", "eu-west-1a"])
def test_a_malformed_region_is_refused(region: str) -> None:
    """A Region's name only, never an availability zone or a mistyped one."""
    with pytest.raises(InstanceError, match="awsRegion is not valid"):
        instance({"awsRegion": region})


def test_the_one_optional_key_is_the_workers_name() -> None:
    """D169: the 17 keys stay required, and `webWorkerName` is the one key that MAY be left out."""
    assert OPTIONAL_INSTANCE_KEYS == (KEY_WEB_WORKER_NAME,) == ("webWorkerName",)
    assert len(INSTANCE_KEYS) == REQUIRED_KEY_COUNT
    assert not set(INSTANCE_KEYS) & set(OPTIONAL_INSTANCE_KEYS)


def test_an_absent_worker_name_is_the_default() -> None:
    """The example holds no `webWorkerName`, as Terry's variable holds none, and it is accepted."""
    assert KEY_WEB_WORKER_NAME not in EXAMPLE
    assert DEFAULT_WEB_WORKER_NAME == "itinerarywatch-web"
    assert parse_instance(EXAMPLE_PATH.read_text(encoding="utf-8")).web_worker_name == (
        DEFAULT_WEB_WORKER_NAME
    )
    assert instance().web_worker_name == "itinerarywatch-web"


def test_the_example_with_a_worker_name_is_accepted() -> None:
    """A valid name flows to the instance, and every other value is the example's."""
    parsed = instance({KEY_WEB_WORKER_NAME: "example-web"})
    assert parsed.web_worker_name == "example-web"
    assert parsed == replace(instance(), web_worker_name="example-web")


@pytest.mark.parametrize(
    "name",
    ["a", "0", "itinerarywatch-web", "example-web-2", "a-b", "a" * 63, "9lives", "a--b"],
)
def test_a_valid_worker_name_is_accepted(name: str) -> None:
    """1 to 63 lowercase ASCII letters, digits and inner hyphens."""
    assert instance({KEY_WEB_WORKER_NAME: name}).web_worker_name == name


@pytest.mark.parametrize(
    "name",
    [
        "Example-web",
        "EXAMPLE",
        "-example",
        "example-",
        "-",
        "a" * 64,
        "",
        " ",
        "example web",
        "example_web",
        "example.web",
        "exämple",
        "example-web\n",
        None,
        7,
        True,
        ["example-web"],
    ],
)
def test_a_malformed_worker_name_is_refused_naming_the_key(name: object) -> None:
    """Uppercase, a leading or trailing hyphen, 64 characters, empty, `null` and a number."""
    with pytest.raises(
        InstanceError, match=f"^{INSTANCE_VARIABLE}'s {KEY_WEB_WORKER_NAME} is not valid"
    ):
        instance({KEY_WEB_WORKER_NAME: name})
    with pytest.raises(InstanceError, match=f"{KEY_WEB_WORKER_NAME} is not valid"):
        build_with({KEY_WEB_WORKER_NAME: name})


def test_a_worker_name_changes_nothing_else_about_synthesis() -> None:
    """The CDK app does not use the name: the same stacks are built with or without it."""
    plain = build_with()
    named = build_with({KEY_WEB_WORKER_NAME: "example-web"})
    assert [child.node.id for child in plain.node.children] == [
        child.node.id for child in named.node.children
    ]
