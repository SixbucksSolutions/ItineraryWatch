"""The command's exit codes (D167; docs/epics/v0.10.md, "Waiting").

RFC 2119 keywords; the capitals are load-bearing. The codes are stable: an agent or a script MAY
act on them, so a code's number MUST NOT change once released.
"""

import enum


class ExitCode(enum.IntEnum):
    """What a run of `itinerarywatch` ended in, as its process's exit status.

    Attributes:
        DONE: Everything asked for is done.
        FAILED: An unexpected failure, or a stage that is not built yet.
        USAGE: The command line or the values are wrong; nothing was changed.
        REFUSED: A check refused, such as a missing tool or a locked value changed.
        WAITING_ON_WORLD: A step waits on the outside world (DNS, a certificate, Clerk, the
            deploy) past its limit; the next run takes up from there.
        WAITING_ON_OWNER: A step waits on the owner, who MUST do what the message says.
        PROVIDER_REFUSED: A provider refused a request; its own words are in the message (D171).
    """

    DONE = 0
    FAILED = 1
    USAGE = 2
    REFUSED = 3
    WAITING_ON_WORLD = 4
    WAITING_ON_OWNER = 5
    PROVIDER_REFUSED = 6
