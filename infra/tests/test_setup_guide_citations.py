"""Every section of the setup guides that the code cites MUST exist (D198).

RFC 2119 keywords; the capitals are load-bearing. The command, `scripts/` and the workflows cite
`docs/setup.md <n>` where the owner reads what to do, and `docs/setup-by-hand.md <n>` for the step
by hand that a stage replaces; each number MUST be a section heading of the file it names, so that
a renumbered guide cannot leave a message pointing at nothing.
"""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GUIDES = {
    "setup.md": ROOT / "docs" / "setup.md",
    "setup-by-hand.md": ROOT / "docs" / "setup-by-hand.md",
}
# A citation: the guide's file name, `docs/` before it or not, and `section` before the number or
# not. `clerk-setup.md` is another file, and is not matched.
CITATION = re.compile(
    r"(?<![\w-])(?:docs/)?(setup(?:-by-hand)?\.md),? (?:section )?(\d+(?:\.\d+)?)(?![\d.]*\d)"
)
# A section heading: `## 1. The hand steps` is section 1, `### 1.2 AWS: ...` section 1.2.
HEADING = re.compile(r"^#{2,3} (\d+(?:\.\d+)?)\.? ", re.MULTILINE)


def _sources() -> list[Path]:
    """The files that MAY cite a guide: the command, the CDK app, the scripts and the workflows."""
    infra = ROOT / "infra"
    found = [
        *sorted((infra / "itinerarywatch_setup").glob("*.py")),
        *sorted((infra / "itinerarywatch_infra").glob("*.py")),
        *sorted(infra.glob("*.py")),
        *sorted((ROOT / "scripts").glob("*.py")),
        *sorted((ROOT / ".github" / "workflows").glob("*.yml")),
    ]
    assert found
    return found


def _joined(text: str) -> str:
    """The text with Python's implicit string concatenation and every line break joined.

    So a citation split across two string literals, or two lines of a docstring or a comment, is
    read whole.
    """
    text = re.sub(r"\"\s*\n\s*f?\"", "", text)
    return re.sub(r"\s*\n\s*(?:#\s*)?", " ", text)


def _sections(guide: Path) -> set[str]:
    return set(HEADING.findall(guide.read_text(encoding="utf-8")))


def _bad_citations(text: str) -> list[str]:
    """Return each citation in the text whose section is not a heading of the guide it names."""
    sections = {name: _sections(path) for name, path in GUIDES.items()}
    return [
        f"{name} {number}"
        for name, number in CITATION.findall(_joined(text))
        if number not in sections[name]
    ]


def test_the_guides_have_the_sections_the_check_reads() -> None:
    """The headings are read as numbers: the new guide's 1.1 to 1.5 are kept (D198)."""
    new = _sections(GUIDES["setup.md"])
    assert {"1", "1.1", "1.2", "1.3", "1.4", "1.5", "2.3", "3.5", "5.3"} <= new
    assert {"9.9", "6.2"} <= _sections(GUIDES["setup-by-hand.md"])
    assert "9.9" not in new


def test_the_check_finds_a_citation_of_a_section_that_is_not_there() -> None:
    """The check is proved able to find one, split across two literals and in each form."""
    assert _bad_citations('message = (\n    "by hand (docs/setup.md"\n    " 9.9)."\n)') == [
        "setup.md 9.9"
    ]
    assert _bad_citations("# As docs/setup.md section 5 says.") == []
    assert _bad_citations("# As docs/setup.md section 8 says.") == ["setup.md 8"]
    assert _bad_citations("(setup-by-hand.md 4.4)") == []
    assert _bad_citations("(docs/setup-by-hand.md 10.1)") == ["setup-by-hand.md 10.1"]
    assert _bad_citations("docs/research/clerk-setup.md, S18") == []
    assert _bad_citations("(docs/setup.md 1.2, 4)") == []


def test_every_citation_of_a_guide_names_a_section_it_has() -> None:
    """D198: every `docs/setup.md <n>` and `docs/setup-by-hand.md <n>` in the code exists."""
    for path in _sources():
        bad = _bad_citations(path.read_text(encoding="utf-8"))
        assert not bad, f"{path.relative_to(ROOT)} cites {', '.join(bad)}"
