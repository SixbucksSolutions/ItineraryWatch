"""Every test runs with `ITINERARYWATCH_INSTANCE` holding `instance.example.json` (D147, 6)."""

import pytest

from itinerarywatch_infra.config import INSTANCE_VARIABLE
from tests.instance import EXAMPLE_TEXT


@pytest.fixture(autouse=True)
def _example_instance(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv(INSTANCE_VARIABLE, EXAMPLE_TEXT)
