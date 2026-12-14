"""The policies the `aws` stage renders from `infra/policies/` (E0.10-T02-S01, D157).

RFC 2119 keywords; the capitals are load-bearing. The three files hold Terry's account's region
and qualifier, and the command renders them with the owner's own. These tests pin that **no
placeholder is left behind and none is rewritten twice**, by counting the placeholders in the
whole of each rendered text, after proving that the count can find them in the originals.
"""

import json
from typing import TYPE_CHECKING

import pytest

from itinerarywatch_infra.config import (
    CFN_EXEC_2_POLICY_NAME,
    CFN_EXEC_POLICY_NAME,
    PERMISSIONS_BOUNDARY_NAME,
)
from itinerarywatch_setup.errors import CheckRefused
from itinerarywatch_setup.exit_codes import ExitCode
from itinerarywatch_setup.policies import (
    POLICY_NAMES,
    QUALIFIER_PLACEHOLDER,
    REGION_PLACEHOLDER,
    policies_directory,
    render_policy,
    rendered_policies,
)

if TYPE_CHECKING:
    from pathlib import Path

# An owner's values that differ from the placeholders, and from each other's text.
REGION = "eu-west-1"
QUALIFIER = "iwatch"


def _original(name: str) -> str:
    return (policies_directory() / f"{name}.json").read_text(encoding="utf-8")


def test_the_names_are_the_configs_in_the_boundary_first_order() -> None:
    """The spec: the boundary, then the two execution policies."""
    assert POLICY_NAMES == (
        PERMISSIONS_BOUNDARY_NAME,
        CFN_EXEC_POLICY_NAME,
        CFN_EXEC_2_POLICY_NAME,
    )
    assert POLICY_NAMES == (
        "itinerarywatch-boundary",
        "itinerarywatch-cfn-exec",
        "itinerarywatch-cfn-exec-2",
    )


def test_the_placeholders_are_the_files_own_values() -> None:
    """D157: the files hold exactly Terry's account's region and qualifier."""
    assert REGION_PLACEHOLDER == "us-east-2"
    assert QUALIFIER_PLACEHOLDER == "itinwatch"


def test_the_directory_is_infra_policies_and_holds_each_policy() -> None:
    """The directory is `infra/policies/`, found from the module and not the working directory."""
    directory = policies_directory()
    assert directory.is_dir()
    assert directory.parent.name == "infra"
    assert directory.name == "policies"
    for name in POLICY_NAMES:
        assert (directory / f"{name}.json").is_file()


def test_the_originals_hold_both_placeholders_so_that_a_count_can_find_them() -> None:
    """A count of zero below means something only if the originals' count is not zero."""
    texts = [_original(name) for name in POLICY_NAMES]
    assert sum(text.count(REGION_PLACEHOLDER) for text in texts) > 0
    assert sum(text.count(QUALIFIER_PLACEHOLDER) for text in texts) > 0
    # Each file holds the region; the qualifier is in two of the three.
    assert all(text.count(REGION_PLACEHOLDER) > 0 for text in texts)
    assert sum(1 for text in texts if QUALIFIER_PLACEHOLDER in text) >= 2  # noqa: PLR2004


@pytest.mark.parametrize("name", POLICY_NAMES)
def test_rendering_with_other_values_leaves_no_placeholder_in_the_whole_text(name: str) -> None:
    """The architect's note: 0 of each in the whole rendered text, by count and not by key."""
    original = _original(name)
    rendered = render_policy(original, REGION, QUALIFIER)
    assert rendered.count(REGION_PLACEHOLDER) == 0
    assert rendered.count(QUALIFIER_PLACEHOLDER) == 0
    # Every placeholder became the owner's value: the counts carry over one for one.
    assert rendered.count(REGION) == original.count(REGION_PLACEHOLDER)
    assert rendered.count(QUALIFIER) == original.count(QUALIFIER_PLACEHOLDER)
    # And nothing else changed: put the placeholders back and the original returns.
    restored = rendered.replace(REGION, REGION_PLACEHOLDER).replace(
        QUALIFIER, QUALIFIER_PLACEHOLDER
    )
    assert restored == original


@pytest.mark.parametrize("name", POLICY_NAMES)
def test_rendering_with_the_placeholder_region_keeps_its_count(name: str) -> None:
    """With the region equal to `us-east-2`, that count is the original's; the qualifier changes."""
    original = _original(name)
    rendered = render_policy(original, REGION_PLACEHOLDER, QUALIFIER)
    assert rendered.count(REGION_PLACEHOLDER) == original.count(REGION_PLACEHOLDER)
    assert rendered.count(QUALIFIER_PLACEHOLDER) == 0


@pytest.mark.parametrize("name", POLICY_NAMES)
def test_rendering_with_the_placeholder_qualifier_keeps_its_count(name: str) -> None:
    """With the qualifier equal to `itinwatch`, that count is the original's; the region changes."""
    original = _original(name)
    rendered = render_policy(original, REGION, QUALIFIER_PLACEHOLDER)
    assert rendered.count(QUALIFIER_PLACEHOLDER) == original.count(QUALIFIER_PLACEHOLDER)
    assert rendered.count(REGION_PLACEHOLDER) == 0


@pytest.mark.parametrize("name", POLICY_NAMES)
def test_rendering_with_both_placeholders_is_the_original(name: str) -> None:
    """The owner whose values are Terry's gets the files as they are."""
    original = _original(name)
    assert render_policy(original, REGION_PLACEHOLDER, QUALIFIER_PLACEHOLDER) == original


def test_a_made_up_text_is_rendered_exactly() -> None:
    """Each placeholder in an ARN, a condition, a bucket name and adjacent to the other."""
    text = (
        '{"Resource": "arn:aws:ssm:us-east-2:*:parameter/cdk-bootstrap/itinwatch/version",'
        ' "Condition": {"StringEquals": {"aws:RequestedRegion": "us-east-2"}},'
        ' "Bucket": "cdk-itinwatch-assets-${aws:PrincipalAccount}-us-east-2",'
        ' "Both": "itinwatch-us-east-2-itinwatchus-east-2",'
        ' "Kept": "itinerarywatch-*"}'
    )
    expected = (
        '{"Resource": "arn:aws:ssm:eu-west-1:*:parameter/cdk-bootstrap/iwatch/version",'
        ' "Condition": {"StringEquals": {"aws:RequestedRegion": "eu-west-1"}},'
        ' "Bucket": "cdk-iwatch-assets-${aws:PrincipalAccount}-eu-west-1",'
        ' "Both": "iwatch-eu-west-1-iwatcheu-west-1",'
        ' "Kept": "itinerarywatch-*"}'
    )
    assert render_policy(text, "eu-west-1", "iwatch") == expected


def test_one_replacement_is_never_rewritten_by_the_other() -> None:
    """A region that holds the qualifier's text, and the reverse, are each replaced once."""
    text = "us-east-2/itinwatch"
    # The new region holds `itinwatch`, and the new qualifier holds `us-east-2`.
    assert render_policy(text, "itinwatch-1", "us-east-2-x") == "itinwatch-1/us-east-2-x"
    assert render_policy("itinwatch", "eu-west-1", "us-east-2") == "us-east-2"
    assert render_policy("us-east-2", "itinwatch", "iwatch") == "itinwatch"


def test_rendered_policies_gives_each_name_its_parsed_document() -> None:
    """Each document is parsed JSON equal to the rendered text's, in the names' order."""
    documents = rendered_policies(REGION, QUALIFIER)
    assert list(documents) == list(POLICY_NAMES)
    for name in POLICY_NAMES:
        expected = json.loads(render_policy(_original(name), REGION, QUALIFIER))
        assert documents[name] == expected
        assert documents[name]["Version"] == "2012-10-17"


def test_rendered_policies_with_the_placeholders_equal_the_files_documents() -> None:
    """The owner whose values are Terry's gets the files' own documents."""
    documents = rendered_policies(REGION_PLACEHOLDER, QUALIFIER_PLACEHOLDER)
    for name in POLICY_NAMES:
        assert documents[name] == json.loads(_original(name))


def test_rendered_policies_reads_the_directory_it_is_given(tmp_path: Path) -> None:
    """A directory given is the one read, so a test need not chdir."""
    for name in POLICY_NAMES:
        text = f'{{"Version": "2012-10-17", "Name": "{name}", "R": "us-east-2/itinwatch"}}'
        (tmp_path / f"{name}.json").write_text(text, encoding="utf-8")
    documents = rendered_policies("eu-west-1", "iwatch", tmp_path)
    assert documents[POLICY_NAMES[0]]["R"] == "eu-west-1/iwatch"
    assert documents[POLICY_NAMES[2]]["Name"] == POLICY_NAMES[2]


def test_a_missing_file_is_refused_with_its_name_and_exit_3(tmp_path: Path) -> None:
    """The spec: CheckRefused naming the file, saying to run from infra/ of the clone."""
    for name in POLICY_NAMES[:2]:
        (tmp_path / f"{name}.json").write_text("{}", encoding="utf-8")
    with pytest.raises(CheckRefused) as refusal:
        rendered_policies(REGION, QUALIFIER, tmp_path)
    assert refusal.value.code is ExitCode.REFUSED
    assert f"{POLICY_NAMES[2]}.json" in str(refusal.value)
    assert "infra/" in str(refusal.value)
    assert str(refusal.value)[0].isupper()


def test_a_file_that_is_not_json_is_refused_with_its_name_and_exit_3(tmp_path: Path) -> None:
    """A file that does not parse is refused the same way."""
    for name in POLICY_NAMES:
        (tmp_path / f"{name}.json").write_text("{}", encoding="utf-8")
    (tmp_path / f"{POLICY_NAMES[1]}.json").write_text("{not json", encoding="utf-8")
    with pytest.raises(CheckRefused) as refusal:
        rendered_policies(REGION, QUALIFIER, tmp_path)
    assert refusal.value.code is ExitCode.REFUSED
    assert f"{POLICY_NAMES[1]}.json" in str(refusal.value)
