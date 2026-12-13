"""How the frame finds a part a later story adds, by its module's name (E0.10-T01-S01).

RFC 2119 keywords; the capitals are load-bearing. So that no story of E0.10-T02 or E0.10-T03 has to
edit `stages.py` or `cli.py`, each adds a module of its own, whose name the frame looks up:

- **The stage `<name>`** is the module `itinerarywatch_setup.stage_<name>`, which exposes
  `STAGE`, a `stages.Stage` named `<name>`.
- **The teardown step `<name>`** is `itinerarywatch_setup.teardown_<name>`, its hyphens written
  `_`, which exposes `STEP`, a `stages.TeardownStep` named `<name>`.
- **The DNS writer** is `itinerarywatch_setup.dns_writer`, which exposes
  `make_dns_writer(context)`, returning a `dns.DnsWriter`.

**A module that is not there is a part not built yet**, and the frame's placeholder stands in. A
module that is there but fails to import MUST stop the command, rather than be taken for one not
built.
"""

import importlib
from typing import TYPE_CHECKING

from itinerarywatch_setup.errors import CommandError

if TYPE_CHECKING:
    from types import ModuleType

PACKAGE = "itinerarywatch_setup"


def module_name(prefix: str, name: str) -> str:
    """Return the module's full name for a part: `stage_aws`, `teardown_app_stack`, and so on."""
    return f"{PACKAGE}.{prefix}{name.replace('-', '_')}"


def optional_module(full_name: str) -> ModuleType | None:
    """Import `full_name`, or return `None` when that very module is not there.

    Raises:
        ModuleNotFoundError: The module is there, but something it imports is not.
    """
    try:
        return importlib.import_module(full_name)
    except ModuleNotFoundError as error:
        if error.name == full_name:
            return None
        raise


def attribute(module: ModuleType, name: str) -> object:
    """Return the module's attribute `name`.

    Raises:
        CommandError: The module does not expose it.
    """
    if not hasattr(module, name):
        message = f"The module {module.__name__} does not expose {name}, as lookup.py says it MUST."
        raise CommandError(message)
    return getattr(module, name)
