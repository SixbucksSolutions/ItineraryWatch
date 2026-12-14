"""Points the API's CNAME at its custom domain's regional target, after a deploy (D116).

RFC 2119 keywords; the capitals are load-bearing.

Run by `deploy.yml` after `cdk deploy`, from `infra/`, with its standard library only, on infra/'s
pinned Python, which `uv sync` installed: its syntax needs Python 3.14 or later, so it MUST NOT be
run by the runner's own `python3`, which MAY be older:

    uv run --locked python -I ../scripts/api_cname.py <outputs.json>

`<outputs.json>` is the file `cdk deploy --outputs-file` writes. The Cloudflare API token is read
from `CLOUDFLARE_API_TOKEN`, and the zone's id and the domain from `cloudflareZoneId` and `domain`
in the instance's values, the JSON in `ITINERARYWATCH_INSTANCE` (D147, 6), both from the
environment only, never from an argument. Neither the zone's id nor the domain is secret.

- **It MUST touch no record but the one CNAME the stack's output `ApiDomainName` names**, such as
  `api.example.com`: it lists the records of exactly that name, of every type, through
  Cloudflare's API v4; it updates the one CNAME when its target, proxy or TTL is not right, makes
  it when there is none, and **refuses, writing nothing, when the name holds a record of another
  type or more than one CNAME**.
- **The record is DNS only**: `proxied: false` and `ttl: 1`, Cloudflare's automatic TTL. No CDN
  (D104).
- **The record it makes carries the setup command's mark** (D195, 1), the comment `itinerarywatch
  <domain>` (`MARK`, the same as `itinerarywatch_setup.dns_writer.mark`), so that `itinerarywatch
  teardown` deletes it. **An existing record of exactly the wanted content, target, proxy and TTL,
  that carries no comment is given the mark, and nothing else is changed. It MUST NEVER replace a
  comment it did not write** (D196, 1): a record of the wanted content with a comment of the
  owner's is left as it is, unmarked, with a `::notice::` that does not repeat the comment, and
  teardown leaves it. A record of other content is updated as before, its body holding no
  `comment`, so that a comment of the owner's survives; one with no comment gains the mark on the
  next run.
- **It skips with a `::notice::` and exits 0** when the outputs name no custom domain (a `null`
  `apiCertificateId`), when the token is not set, or when the instance's `cloudflareZoneId` is
  `null`, for an instance whose DNS is not on Cloudflare.
- **It exits 1 with an `::error::`** when the outputs file cannot be read, a value is not of its
  shape, `ITINERARYWATCH_INSTANCE` is not set, lacks `cloudflareZoneId` or holds one that is
  neither `null` nor a zone's id of its shape, or a Cloudflare
  call fails: an HTTP error, `success` not true, a body that is not JSON, a
  connection error or a timeout. A wrong record is never silent.
- **It MUST NOT print the token or any of Cloudflare's response bodies**, which can carry account
  details: its log names only the record, its target and what was done, and a failure only the call
  and its HTTP status. No request is made from an agent's machine: its tests serve Cloudflare's
  answers from a local server.

It is Python, not Rust (D38's order), because it runs on the deploy's runner after `cdk deploy`,
which needs no build of the workspace for it, and its standard library is all it needs.
`infra/tests/test_api_cname.py` tests it, and `infra.yml` lints, type-checks and tests it with
infra/'s own checks.
"""

# A script run by path, not a module of a package.
# ruff: noqa: INP001

import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

# Cloudflare's API v4.
CLOUDFLARE_API = "https://api.cloudflare.com/client/v4"
# The stack whose outputs hold the domain and its target, and the two outputs.
STACK = "itinerarywatch-app"
DOMAIN_OUTPUT = "ApiDomainName"
TARGET_OUTPUT = "ApiDomainTarget"
TOKEN_VARIABLE = "CLOUDFLARE_API_TOKEN"  # noqa: S105 - The variable's name, not a token.
INSTANCE_VARIABLE = "ITINERARYWATCH_INSTANCE"
ZONE_KEY = "cloudflareZoneId"
DOMAIN_KEY = "domain"
# The setup command's mark on every DNS record it writes (D179, 3; D195, 1). It MUST stay the same
# as `itinerarywatch_setup.dns_writer.MARK`, which a test checks: this script imports nothing of
# infra/.
MARK = "itinerarywatch {domain}"
# What `point` returns for a record already right that carries a comment of the owner's (D196, 1).
UNMARKED = "left unmarked"
# How long one call MAY take, in seconds.
TIMEOUT_SECONDS = 30
# Cloudflare's automatic TTL.
AUTOMATIC_TTL = 1
# A zone's id: 32 lowercase hexadecimal characters.
_ZONE_PATTERN = re.compile(r"[0-9a-f]{32}")
# A host name in lowercase, two or more labels, as the stack's domain and API Gateway's target are.
_LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
_HOST_PATTERN = re.compile(rf"(?:{_LABEL}\.)+[a-z](?:[a-z0-9-]{{0,61}}[a-z0-9])?")


class RefusedError(Exception):
    """The run stops with an `::error::`: the text is one sentence that holds no secret."""


def outputs_of(path: Path) -> tuple[str, str] | None:
    """Return the domain and its target from `cdk deploy`'s outputs file, or None for no domain.

    Raises `RefusedError` when the file is not the outputs' JSON, or a value is not a host name.
    """
    try:
        outputs = json.loads(path.read_text(encoding="utf-8"))
    except OSError, UnicodeDecodeError, json.JSONDecodeError:
        message = "The deploy's outputs file cannot be read as JSON."
        raise RefusedError(message) from None
    stack = outputs.get(STACK) if isinstance(outputs, dict) else None
    if not isinstance(stack, dict):
        message = f"The deploy's outputs file holds no outputs of {STACK}."
        raise RefusedError(message)
    domain = stack.get(DOMAIN_OUTPUT)
    target = stack.get(TARGET_OUTPUT)
    if domain is None and target is None:
        return None
    for name, value in ((DOMAIN_OUTPUT, domain), (TARGET_OUTPUT, target)):
        if not isinstance(value, str) or _HOST_PATTERN.fullmatch(value) is None:
            message = f"The output {name} is not a lowercase host name."
            raise RefusedError(message)
    assert isinstance(domain, str)  # noqa: S101 - Checked just above, for the type checker.
    assert isinstance(target, str)  # noqa: S101 - Checked just above, for the type checker.
    return domain, target


def _call(
    what: str,
    method: str,
    url: str,
    token: str,
    body: dict[str, object] | None = None,
) -> object:
    """Make one Cloudflare call and return its `result`, refusing any failure by its status only."""
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(  # noqa: S310 - The URL is Cloudflare's, or a test's own.
        url,
        data=data,
        method=method,
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:  # noqa: S310
            raw = response.read()
    except urllib.error.HTTPError as error:
        message = f"Cloudflare refused the call to {what}: HTTP {error.code}."
        raise RefusedError(message) from None
    except urllib.error.URLError, TimeoutError, OSError:
        message = f"Cloudflare could not be reached to {what}, or did not answer in time."
        raise RefusedError(message) from None
    try:
        answer = json.loads(raw)
    except UnicodeDecodeError, json.JSONDecodeError:
        message = f"Cloudflare's answer to {what} is not JSON."
        raise RefusedError(message) from None
    if not isinstance(answer, dict) or answer.get("success") is not True:
        message = f"Cloudflare's answer to {what} is not a success."
        raise RefusedError(message)
    return answer.get("result")


def point(  # noqa: PLR0913, PLR0917 - Each is one part of the call.
    domain: str,
    target: str,
    zone: str,
    token: str,
    api: str = CLOUDFLARE_API,
    mark: str = "",
) -> str:
    """Make the zone's one CNAME `domain` point at `target`, DNS only, and say what was done.

    Returns `created`, `updated`, `marked`, `already right` or `left unmarked`. `mark` is the
    comment a new record carries, and that a record already right is given when it carries no
    comment; a record already right with another comment is `left unmarked`. Empty, no comment is
    written. Raises `RefusedError`, having written nothing, when the name holds a record of another
    type or more than one CNAME, and on any failed call.
    """
    records_url = f"{api}/zones/{zone}/dns_records"
    query = urllib.parse.urlencode({"name": domain, "per_page": 100})
    records = _call("list the records", "GET", f"{records_url}?{query}", token)
    if not isinstance(records, list) or not all(isinstance(record, dict) for record in records):
        message = "Cloudflare's list of records is not a list of records."
        raise RefusedError(message)
    named = [record for record in records if str(record.get("name", "")).lower() == domain]
    if any(record.get("type") != "CNAME" for record in named):
        message = f"{domain} holds a record of another type than CNAME; nothing was written."
        raise RefusedError(message)
    if len(named) > 1:
        message = f"{domain} holds more than one CNAME; nothing was written."
        raise RefusedError(message)
    wanted: dict[str, object] = {
        "type": "CNAME",
        "name": domain,
        "content": target,
        "proxied": False,
        "ttl": AUTOMATIC_TTL,
    }
    if not named:
        _call("create the record", "POST", records_url, token, wanted | _comment(mark))
        return "created"
    (record,) = named
    right = (
        str(record.get("content", "")).lower() == target
        and record.get("proxied") is False
        and record.get("ttl") == AUTOMATIC_TTL
    )
    comment = record.get("comment")
    if right and (not mark or comment == mark):
        return "already right"
    if right and comment not in {None, ""}:
        # A comment the command did not write is never replaced (D196, 1).
        return UNMARKED
    record_id = record.get("id")
    if not isinstance(record_id, str) or re.fullmatch(r"[0-9a-f]{32}", record_id) is None:
        message = f"Cloudflare's record for {domain} has no id of its shape."
        raise RefusedError(message)
    if right:
        # Only the mark is added: the record is otherwise left exactly as it is (D195, 1).
        _call("mark the record", "PATCH", f"{records_url}/{record_id}", token, _comment(mark))
        return "marked"
    _call("update the record", "PATCH", f"{records_url}/{record_id}", token, wanted)
    return "updated"


def _comment(mark: str) -> dict[str, object]:
    """Return the body's comment, or nothing for no mark."""
    return {"comment": mark} if mark else {}


def _say(line: str) -> None:
    """Write one line of the step's log."""
    sys.stdout.write(line + "\n")


def mark_of(environment: dict[str, str]) -> str:
    """Return the mark for the instance's `domain`, or refuse one missing or not a host name.

    `zone_of` has read the instance's JSON first, so it is an object here.
    """
    values = json.loads(environment[INSTANCE_VARIABLE])
    domain = values.get(DOMAIN_KEY)
    if not isinstance(domain, str) or _HOST_PATTERN.fullmatch(domain) is None:
        message = f"{INSTANCE_VARIABLE}'s {DOMAIN_KEY} is missing, or not a lowercase host name."
        raise RefusedError(message)
    return MARK.format(domain=domain)


def zone_of(environment: dict[str, str]) -> str | None:
    """Return the zone's id from the instance's values, or refuse one missing or not of its shape.

    The instance's JSON was checked whole by synthesis before the deploy; this reads the one value,
    and checks it again, since it becomes part of the calls' URLs. `null` is no zone: the instance's
    DNS is not on Cloudflare.
    """
    text = environment.get(INSTANCE_VARIABLE, "")
    if not text.strip():
        message = f"{INSTANCE_VARIABLE} is not set."
        raise RefusedError(message)
    try:
        values = json.loads(text)
    except json.JSONDecodeError:
        message = f"{INSTANCE_VARIABLE} is not JSON."
        raise RefusedError(message) from None
    if not isinstance(values, dict) or ZONE_KEY not in values:
        message = (
            f"{INSTANCE_VARIABLE}'s {ZONE_KEY} is missing; it is `null` for DNS not on Cloudflare."
        )
        raise RefusedError(message)
    zone = values[ZONE_KEY]
    if zone is None:
        return None
    if not isinstance(zone, str) or _ZONE_PATTERN.fullmatch(zone) is None:
        message = (
            f"{INSTANCE_VARIABLE}'s {ZONE_KEY} is not a zone's id, 32 lowercase hexadecimal"
            " characters, or `null`."
        )
        raise RefusedError(message)
    return zone


def run(outputs_path: Path, environment: dict[str, str], api: str = CLOUDFLARE_API) -> int:
    """Run as the workflow step does, printing its lines, and return its exit status."""
    try:
        outputs = outputs_of(outputs_path)
        if outputs is None:
            _say("::notice::The stack has no custom domain (apiCertificateId is null); skipped.")
            return 0
        domain, target = outputs
        token = environment.get(TOKEN_VARIABLE, "")
        if not token:
            _say(f"::notice::{TOKEN_VARIABLE} is not set; the CNAME {domain} was not checked.")
            return 0
        zone = zone_of(environment)
        if zone is None:
            _say(
                f"::notice::{INSTANCE_VARIABLE}'s {ZONE_KEY} is null, so its DNS is not on"
                f" Cloudflare; the CNAME {domain} was not checked."
            )
            return 0
        done = point(domain, target, zone, token, api, mark_of(environment))
    except RefusedError as refusal:
        _say(f"::error::{refusal}")
        return 1
    if done == UNMARKED:
        # The comment's text is the owner's, and is not printed.
        _say(
            f"::notice::The CNAME {domain} carries a comment the setup command did not write, so"
            " it was not marked, and `itinerarywatch teardown` will leave it; delete it by hand"
            " when you tear the instance down (docs/setup.md 9.9)."
        )
    _say(f"The CNAME {domain} points at {target}, DNS only: {done}.")
    return 0


def main(arguments: list[str]) -> int:
    """Read the outputs file named by the one argument, and the environment."""
    if len(arguments) != 1:
        _say("::error::Usage: python -I scripts/api_cname.py <outputs.json>")
        return 1
    return run(Path(arguments[0]), dict(os.environ))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
