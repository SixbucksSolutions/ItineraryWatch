"""The errors that stop the command, each with the exit code it ends in (D167, D171).

RFC 2119 keywords; the capitals are load-bearing. Every message MUST start with a capital, MUST
say what to do where there is something to do, and MUST NOT hold a secret (D168).
"""

from typing import ClassVar

from itinerarywatch_setup.exit_codes import ExitCode


class CommandError(Exception):
    """The base of every error the command stops on; unexpected failures end in `FAILED`."""

    code: ClassVar[ExitCode] = ExitCode.FAILED


class UsageError(CommandError):
    """The command line or the owner's values are wrong, and nothing was changed."""

    code: ClassVar[ExitCode] = ExitCode.USAGE


class CheckRefused(CommandError):
    """A check refused: a tool is missing, a sign-in fails, or a locked value changed."""

    code: ClassVar[ExitCode] = ExitCode.REFUSED


class NotBuilt(CommandError):
    """A stage or a teardown step that a later story builds (docs/epics/v0.10.md)."""

    code: ClassVar[ExitCode] = ExitCode.FAILED


class WaitingOnWorld(CommandError):
    """A step waited on the outside world up to its limit; the next run takes up from there."""

    code: ClassVar[ExitCode] = ExitCode.WAITING_ON_WORLD

    def __init__(self, step: str, message: str) -> None:
        """Hold the step that waits and the message that says on what.

        Args:
            step: The step's name, such as `certificate`.
            message: What it waits on, starting with a capital.
        """
        super().__init__(message)
        self.step = step


class WaitingOnOwner(CommandError):
    """A step waits on the owner, and the message says exactly what the owner MUST do (D167)."""

    code: ClassVar[ExitCode] = ExitCode.WAITING_ON_OWNER

    def __init__(self, step: str, message: str) -> None:
        """Hold the step that waits and what the owner MUST do.

        Args:
            step: The step's name, such as `ses-link`.
            message: What the owner MUST do, starting with a capital.
        """
        super().__init__(message)
        self.step = step


class ProviderRefused(CommandError):
    """A provider refused a request: the command stops with its words and the step (D171)."""

    code: ClassVar[ExitCode] = ExitCode.PROVIDER_REFUSED

    def __init__(
        self,
        provider: str,
        step: str,
        words: str,
        *,
        status: int | None = None,
        said: str | None = None,
    ) -> None:
        """Hold the provider, the step and the provider's own words, verbatim.

        Args:
            provider: The provider's name, such as `Cloudflare`, starting with a capital.
            step: The step the command was on.
            words: What the provider said, verbatim. It MUST NOT hold a secret.
            status: The HTTP status of the answer, when there was one.
            said: The provider's own error messages from its JSON envelope, when it gave some;
                unlike `words`, it never holds the request's path.
        """
        super().__init__(f"{provider} refused the step {step}: {words}")
        self.provider = provider
        self.step = step
        self.words = words
        self.status = status
        self.said = said
