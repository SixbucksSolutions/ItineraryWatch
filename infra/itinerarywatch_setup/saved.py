"""The saved file, `~/.itinerarywatch/<domain>.json` (D167, D168).

RFC 2119 keywords; the capitals are load-bearing. docs/epics/v0.10.md ("The saved file"):

- **Every run of `setup` and `teardown` writes it**, outside the clone, holding the owner's
  values, the AWS account's id the first run recorded (D168), and what each stage made that a
  later stage or the teardown needs.
- **It MUST NOT hold a secret** (D168): ids only. It is the owner's, and nothing but the command
  reads it, so it is made readable by the owner alone where the operating system allows.
- **It MUST NOT be committed** (D92): it holds the account's id.
"""

import contextlib
import json
import os
import re
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

from itinerarywatch_setup.errors import UsageError

SAVED_DIRECTORY_NAME = ".itinerarywatch"
_SUFFIX = ".json"
_DIRECTORY_MODE = 0o700
_FILE_MODE = 0o600
# What may name a saved file: a domain's characters, so that no domain given reaches outside the
# directory. The domain's own check is `itinerarywatch_infra.config`'s, run on the values.
_FILE_DOMAIN_PATTERN = re.compile(r"[a-z0-9](?:[a-z0-9.-]{0,251}[a-z0-9])?")

StageRecord = dict[str, str | int | bool | None]


def saved_path(domain: str, home: Path) -> Path:
    """Return the saved file's path for `domain`: `<home>/.itinerarywatch/<domain>.json`.

    Raises:
        UsageError: `domain` cannot name a file in that directory, such as one with a `/` or `..`.
    """
    if _FILE_DOMAIN_PATTERN.fullmatch(domain) is None or ".." in domain:
        message = (
            f"The domain {domain!r} is not a lowercase domain name, so it cannot name the saved"
            " file."
        )
        raise UsageError(message)
    return home / SAVED_DIRECTORY_NAME / f"{domain}{_SUFFIX}"


def saved_domains(home: Path) -> list[str]:
    """Return the domains of the saved files under `<home>/.itinerarywatch/`, sorted."""
    directory = home / SAVED_DIRECTORY_NAME
    if not directory.is_dir():
        return []
    return sorted(entry.stem for entry in directory.glob(f"*{_SUFFIX}") if entry.is_file())


def _malformed(path: Path, why: str) -> UsageError:
    return UsageError(
        f"The saved file {path} is not one the command wrote: {why}. Move it aside, and run the"
        " command again with every value."
    )


def _is_scalar(value: object) -> bool:
    return value is None or isinstance(value, str | int | bool)


@dataclass
class SavedState:
    """What the saved file holds.

    Attributes:
        values: The owner's values, as `OwnerValues.to_json` gives them.
        account_id: The AWS account's id the first run recorded (D168), or `None` before it.
        stages: Each stage's record, by its name: ids it made, and `finished` once the runner has
            recorded that its `run` returned (D175). Never a secret.
    """

    values: dict[str, str | None]
    account_id: str | None = None
    stages: dict[str, StageRecord] = field(default_factory=dict)

    @classmethod
    def load(cls, path: Path) -> SavedState | None:
        """Read the saved file at `path`.

        Returns:
            The state, or `None` when there is no file.

        Raises:
            UsageError: The file cannot be read, or is not what the command writes.
        """
        try:
            text = path.read_text(encoding="utf-8")
        except FileNotFoundError:
            return None
        except OSError as error:
            message = f"The saved file {path} cannot be read: {error.strerror or error}."
            raise UsageError(message) from None
        try:
            document = json.loads(text)
        except json.JSONDecodeError as error:
            raise _malformed(
                path, f"it is not JSON ({error.msg}, at line {error.lineno})"
            ) from None
        if not isinstance(document, dict):
            raise _malformed(path, "it is not a JSON object")
        unknown = sorted(set(document) - {"values", "account_id", "stages"})
        if unknown:
            raise _malformed(path, f"it holds keys that are not known: {', '.join(unknown)}")
        values = document.get("values")
        if not isinstance(values, dict) or not all(
            value is None or isinstance(value, str) for value in values.values()
        ):
            raise _malformed(path, "its values are not an object of strings")
        account_id = document.get("account_id")
        if account_id is not None and not isinstance(account_id, str):
            raise _malformed(path, "its account_id is not a string")
        stages = document.get("stages", {})
        if not isinstance(stages, dict) or not all(
            isinstance(record, dict) and all(_is_scalar(item) for item in record.values())
            for record in stages.values()
        ):
            raise _malformed(path, "its stages are not objects of strings, numbers and flags")
        return cls(values=dict(values), account_id=account_id, stages=dict(stages))

    def to_document(self) -> dict[str, object]:
        """Return the JSON object the file holds."""
        return {"values": self.values, "account_id": self.account_id, "stages": self.stages}

    def save(self, path: Path) -> None:
        """Write the state to `path`, atomically, readable by the owner alone where possible.

        The directory is made with mode 0700 and the file written with mode 0600, through a
        temporary file beside it that replaces the old one, so that a stopped run never leaves
        half a file. The JSON has sorted keys, an indent of 2 and a final newline.
        """
        directory = path.parent
        directory.mkdir(mode=_DIRECTORY_MODE, parents=True, exist_ok=True)
        with contextlib.suppress(OSError):
            directory.chmod(_DIRECTORY_MODE)
        text = json.dumps(self.to_document(), sort_keys=True, indent=2) + "\n"
        # mkstemp makes the file with mode 0600, so no other user can read it at any moment.
        handle, temporary = tempfile.mkstemp(dir=directory, prefix=f".{path.name}.", suffix=".tmp")
        try:
            with os.fdopen(handle, "w", encoding="utf-8", newline="\n") as stream:
                stream.write(text)
                stream.flush()
                os.fsync(stream.fileno())
            with contextlib.suppress(OSError):
                Path(temporary).chmod(_FILE_MODE)
            Path(temporary).replace(path)
        except BaseException:
            Path(temporary).unlink(missing_ok=True)
            raise
