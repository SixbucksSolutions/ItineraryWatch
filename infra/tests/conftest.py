"""What every test runs with (D147, 6; E0.10-T01-S01).

- **`ITINERARYWATCH_INSTANCE` holds `instance.example.json`.**
- **boto3's configuration and credentials files are the null device**, so that no test of the
  setup command can read a profile or a credential of the machine it runs on.
"""

import os

import pytest

from itinerarywatch_infra.config import INSTANCE_VARIABLE
from tests.instance import EXAMPLE_TEXT


@pytest.fixture(autouse=True)
def _example_instance(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv(INSTANCE_VARIABLE, EXAMPLE_TEXT)


@pytest.fixture(autouse=True)
def aws_files_isolated(monkeypatch: pytest.MonkeyPatch) -> None:
    """Point boto3's configuration and credentials files at the null device."""
    monkeypatch.setenv("AWS_CONFIG_FILE", os.devnull)
    monkeypatch.setenv("AWS_SHARED_CREDENTIALS_FILE", os.devnull)
