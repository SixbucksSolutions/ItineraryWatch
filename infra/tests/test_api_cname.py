"""Tests of `scripts/api_cname.py`, the deploy's `api` CNAME step (E0.7-T04-S02, D116).

Every Cloudflare answer is served by a local HTTP server on 127.0.0.1: no test reaches Cloudflare,
and no token is real. The answers are those of Cloudflare's DNS records API: list
(https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/list/), create
(.../records/methods/create/) and edit (.../records/methods/edit/), whose `PATCH` body MAY hold
the record's `comment` alone, changing nothing else.
"""

import importlib.util
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import TYPE_CHECKING, Any, ClassVar

import pytest

from itinerarywatch_setup import dns_writer

if TYPE_CHECKING:
    from collections.abc import Iterator
    from types import ModuleType

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "api_cname.py"
DOMAIN = "api.example.com"
TARGET = "d-abc123xyz0.execute-api.eu-west-1.amazonaws.com"
ZONE = "0123456789abcdef0123456789abcdef"
RECORD_ID = "fedcba9876543210fedcba9876543210"
TOKEN = "not-a-real-token-0000"  # noqa: S105 - A placeholder, never a real token.
# A marker in every body the stub serves, which no line the script prints MAY hold.
BODY_MARK = "account-detail-marker"


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("api_cname", SCRIPT)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


cname = _load()


class Stub(BaseHTTPRequestHandler):
    """Cloudflare's API, as the test sets it: each call is recorded, and answered from `replies`."""

    calls: ClassVar[list[tuple[str, str, dict[str, Any] | None, str | None]]] = []
    replies: ClassVar[dict[str, tuple[int, object]]] = {}

    def _answer(self) -> None:
        length = int(self.headers.get("Content-Length") or 0)
        body = json.loads(self.rfile.read(length)) if length else None
        Stub.calls.append((self.command, self.path, body, self.headers.get("Authorization")))
        status, answer = Stub.replies.get(self.command, (404, {"success": False}))
        raw = answer if isinstance(answer, bytes) else json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    do_GET = _answer  # noqa: N815 - http.server's names.
    do_POST = _answer  # noqa: N815
    do_PATCH = _answer  # noqa: N815

    def log_message(self, *_: object) -> None:  # noqa: D102 - Silences the server's log.
        return


@pytest.fixture
def api() -> Iterator[str]:
    """A local Cloudflare API, its calls and replies empty, at its base URL."""
    Stub.calls = []
    Stub.replies = {}
    server = ThreadingHTTPServer(("127.0.0.1", 0), Stub)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    yield f"http://127.0.0.1:{server.server_address[1]}/client/v4"
    server.shutdown()
    server.server_close()


def _listed(*records: dict[str, object]) -> tuple[int, object]:
    return 200, {"success": True, "result": list(records), "errors": [BODY_MARK]}


def _record(**fields: object) -> dict[str, object]:
    record: dict[str, object] = {
        "id": RECORD_ID,
        "type": "CNAME",
        "name": DOMAIN,
        "content": TARGET,
        "proxied": False,
        "ttl": 1,
        "comment": BODY_MARK,
    }
    record.update(fields)
    return record


def _outputs(tmp_path: Path, outputs: dict[str, str] | None = None) -> Path:
    path = tmp_path / "outputs.json"
    stack = {"DkimRecord1Name": "x"} | (
        {"ApiDomainName": DOMAIN, "ApiDomainTarget": TARGET} if outputs is None else outputs
    )
    path.write_text(json.dumps({"itinerarywatch-app": stack}), encoding="utf-8")
    return path


# The instance's values hold the zone's id (D147, 6); the script reads that one key.
INSTANCE = json.dumps({"domain": "example.com", "cloudflareZoneId": ZONE})
# An instance whose DNS is not on Cloudflare: no zone, and the step skips (D116).
NULL_ZONE = json.dumps({"domain": "example.com", "cloudflareZoneId": None})
ENVIRONMENT = {"CLOUDFLARE_API_TOKEN": TOKEN, "ITINERARYWATCH_INSTANCE": INSTANCE}
WANTED = {"type": "CNAME", "name": DOMAIN, "content": TARGET, "proxied": False, "ttl": 1}
# The setup command's mark for the instance's domain, `example.com` (D195, 1).
MARK = "itinerarywatch example.com"


def _run(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    environment: dict[str, str] = ENVIRONMENT,
    outputs: dict[str, str] | None = None,
) -> tuple[int, str]:
    status = cname.run(_outputs(tmp_path, outputs), environment, api)
    printed = capsys.readouterr()
    text = printed.out + printed.err
    assert TOKEN not in text
    assert BODY_MARK not in text
    return status, text


def test_no_record_is_created(tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str) -> None:
    """With no record of the name, one CNAME is made, DNS only, with the token as a Bearer."""
    Stub.replies = {"GET": _listed(), "POST": (200, {"success": True, "result": _record()})}
    status, text = _run(tmp_path, capsys, api)
    assert status == 0
    assert text == f"The CNAME {DOMAIN} points at {TARGET}, DNS only: created.\n"
    (listing, creation) = Stub.calls
    assert listing[0] == "GET"
    assert listing[1] == f"/client/v4/zones/{ZONE}/dns_records?name={DOMAIN}&per_page=100"
    assert listing[3] == f"Bearer {TOKEN}"
    assert creation[:3] == (
        "POST",
        f"/client/v4/zones/{ZONE}/dns_records",
        WANTED | {"comment": MARK},
    )


@pytest.mark.parametrize(
    "fields",
    [
        {"content": "d-old.execute-api.eu-west-1.amazonaws.com"},
        {"proxied": True},
        {"ttl": 300},
    ],
)
def test_a_wrong_record_is_updated(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    fields: dict[str, object],
) -> None:
    """The one CNAME of another target, proxied or of another TTL is patched, and only it."""
    Stub.replies = {
        "GET": _listed(_record(**fields)),
        "PATCH": (200, {"success": True, "result": _record()}),
    }
    status, text = _run(tmp_path, capsys, api)
    assert (status, text.endswith(": updated.\n")) == (0, True)
    assert Stub.calls[1][:3] == (
        "PATCH",
        f"/client/v4/zones/{ZONE}/dns_records/{RECORD_ID}",
        WANTED,
    )


def test_a_right_record_is_left_alone(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str
) -> None:
    """Nothing is written when the record is already right and marked, in any case of its target."""
    Stub.replies = {"GET": _listed(_record(content=TARGET.upper(), comment=MARK))}
    status, text = _run(tmp_path, capsys, api)
    assert (status, text.endswith(": already right.\n")) == (0, True)
    assert [call[0] for call in Stub.calls] == ["GET"]


@pytest.mark.parametrize("comment", [None, ""])
def test_a_right_record_without_a_comment_gains_the_mark_and_nothing_else(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str, comment: str | None
) -> None:
    """D195 (1): a record of exactly the wanted content, uncommented, gets the comment alone."""
    Stub.replies = {
        "GET": _listed(_record(comment=comment)),
        "PATCH": (200, {"success": True, "result": _record(comment=MARK)}),
    }
    status, text = _run(tmp_path, capsys, api)
    assert (status, text.endswith(": marked.\n")) == (0, True)
    assert Stub.calls[1][:3] == (
        "PATCH",
        f"/client/v4/zones/{ZONE}/dns_records/{RECORD_ID}",
        {"comment": MARK},
    )
    assert len(Stub.calls) == 2  # noqa: PLR2004 - The list, then the one patch.


@pytest.mark.parametrize("comment", [BODY_MARK, "itinerarywatch other.example.com"])
def test_a_right_record_with_an_owners_comment_is_left_unmarked_with_a_notice(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str, comment: str
) -> None:
    """D196 (1): nothing is written, the comment survives, and the notice does not repeat it."""
    Stub.replies = {"GET": _listed(_record(comment=comment))}
    status, text = _run(tmp_path, capsys, api)
    assert status == 0
    assert [call[0] for call in Stub.calls] == ["GET"]
    (notice, done) = text.splitlines()
    assert notice.startswith("::notice::")
    assert "not marked" in notice
    assert comment not in text
    assert done.endswith(": left unmarked.")


def test_a_wrong_record_keeps_an_owners_comment(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str
) -> None:
    """The update of a record of other content sends no `comment`, so the owner's survives."""
    Stub.replies = {
        "GET": _listed(_record(content="d-old.execute-api.eu-west-1.amazonaws.com")),
        "PATCH": (200, {"success": True, "result": _record()}),
    }
    status, text = _run(tmp_path, capsys, api)
    assert (status, text.endswith(": updated.\n")) == (0, True)
    body = Stub.calls[1][2]
    assert body == WANTED
    assert "comment" not in body


def test_the_mark_is_the_setup_commands() -> None:
    """The script imports nothing of infra/, so its mark is pinned to the DNS writer's here."""
    assert cname.MARK == dns_writer.MARK
    assert cname.MARK.format(domain="example.com") == dns_writer.mark("example.com") == MARK


@pytest.mark.parametrize(
    "instance",
    [
        json.dumps({"cloudflareZoneId": ZONE}),
        json.dumps({"cloudflareZoneId": ZONE, "domain": "Example.com"}),
        json.dumps({"cloudflareZoneId": ZONE, "domain": 7}),
    ],
)
def test_a_domain_missing_or_not_a_host_name_fails_before_any_call(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], api: str, instance: str
) -> None:
    """Without the domain there is no mark to write: refused by name, nothing called."""
    environment = {"CLOUDFLARE_API_TOKEN": TOKEN, "ITINERARYWATCH_INSTANCE": instance}
    status, text = _run(tmp_path, capsys, api, environment)
    assert (status, text.startswith("::error::"), "domain" in text, Stub.calls) == (
        1,
        True,
        True,
        [],
    )


@pytest.mark.parametrize(
    ("environment", "outputs", "notice"),
    [
        (ENVIRONMENT, {}, "no custom domain"),
        ({"ITINERARYWATCH_INSTANCE": INSTANCE}, None, "CLOUDFLARE_API_TOKEN is not set"),
        ({"CLOUDFLARE_API_TOKEN": "", "ITINERARYWATCH_INSTANCE": INSTANCE}, None, "TOKEN"),
        (
            {"CLOUDFLARE_API_TOKEN": TOKEN, "ITINERARYWATCH_INSTANCE": NULL_ZONE},
            None,
            "cloudflareZoneId is null",
        ),
    ],
)
def test_no_domain_or_no_token_skips_with_a_notice(  # noqa: PLR0913, PLR0917 - Fixtures.
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    environment: dict[str, str],
    outputs: dict[str, str] | None,
    notice: str,
) -> None:
    """The step succeeds, says why, and calls nothing."""
    status, text = _run(tmp_path, capsys, api, environment, outputs)
    assert status == 0
    assert text.startswith("::notice::")
    assert notice in text
    assert Stub.calls == []


@pytest.mark.parametrize(
    ("records", "why"),
    [
        ((_record(), _record(id="0" * 32)), "more than one CNAME"),
        ((_record(type="A", content="192.0.2.1"),), "another type"),
        ((_record(), _record(type="TXT", content="x")), "another type"),
    ],
)
def test_more_than_one_cname_or_another_type_fails_and_writes_nothing(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    records: tuple[dict[str, object], ...],
    why: str,
) -> None:
    """No record is touched: the job fails with the reason."""
    Stub.replies = {"GET": _listed(*records)}
    status, text = _run(tmp_path, capsys, api)
    assert status == 1
    assert text.startswith("::error::")
    assert why in text
    assert [call[0] for call in Stub.calls] == ["GET"]


@pytest.mark.parametrize(
    ("replies", "said"),
    [
        ({"GET": (403, {"success": False, "errors": [BODY_MARK]})}, "HTTP 403"),
        ({"GET": (500, b"<html>" + BODY_MARK.encode())}, "HTTP 500"),
        ({"GET": (200, {"success": False, "errors": [BODY_MARK]})}, "not a success"),
        ({"GET": (200, b"not json " + BODY_MARK.encode())}, "not JSON"),
        ({"GET": (200, {"success": True, "result": BODY_MARK})}, "not a list"),
        ({"GET": _listed(), "POST": (400, {"success": False})}, "create the record: HTTP 400"),
        ({"GET": _listed(), "POST": (200, {"success": False})}, "not a success"),
        (
            {"GET": _listed(_record(proxied=True)), "PATCH": (200, {"success": False})},
            "update the record",
        ),
    ],
)
def test_a_failed_call_fails_the_job_naming_only_the_call_and_status(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    replies: dict[str, tuple[int, object]],
    said: str,
) -> None:
    """An HTTP error, `success` not true or a body not JSON fails it, with no body printed."""
    Stub.replies = replies
    status, text = _run(tmp_path, capsys, api)
    assert status == 1
    assert text.startswith("::error::")
    assert said in text


def test_an_unreachable_api_fails_the_job(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A connection refused is a failure, not a skip."""
    status, text = _run(tmp_path, capsys, "http://127.0.0.1:1/client/v4")
    assert status == 1
    assert "could not be reached" in text


@pytest.mark.parametrize(
    ("content", "said"),
    [
        ("{", "cannot be read"),
        ("[]", "no outputs"),
        (json.dumps({"itinerarywatch-app": {"ApiDomainName": DOMAIN}}), "ApiDomainTarget"),
        (
            json.dumps(
                {"itinerarywatch-app": {"ApiDomainName": "API.x.com", "ApiDomainTarget": TARGET}}
            ),
            "ApiDomainName",
        ),
    ],
)
def test_a_bad_outputs_file_fails_the_job(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], content: str, said: str
) -> None:
    """The outputs are checked before any call."""
    path = tmp_path / "outputs.json"
    path.write_text(content, encoding="utf-8")
    assert cname.run(path, ENVIRONMENT, "http://127.0.0.1:1") == 1
    assert said in capsys.readouterr().out


@pytest.mark.parametrize(
    ("instance", "named"),
    [
        (json.dumps({"cloudflareZoneId": "../zones"}), "cloudflareZoneId"),
        (json.dumps({"cloudflareZoneId": ZONE.upper()}), "cloudflareZoneId"),
        (json.dumps({"cloudflareZoneId": 7}), "cloudflareZoneId"),
        (json.dumps({"cloudflareZoneId": ""}), "cloudflareZoneId is not a zone's id"),
        (json.dumps({"domain": "example.com"}), "cloudflareZoneId is missing"),
        (json.dumps([ZONE]), "cloudflareZoneId is missing"),
        ("{", "ITINERARYWATCH_INSTANCE is not JSON"),
        ("", "ITINERARYWATCH_INSTANCE is not set"),
        (None, "ITINERARYWATCH_INSTANCE is not set"),
    ],
)
def test_a_zone_id_missing_or_not_of_its_shape_fails_before_any_call(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    api: str,
    instance: str | None,
    named: str,
) -> None:
    """A zone id that is missing, or not 32 lowercase hexadecimal characters, is refused by name."""
    environment = {"CLOUDFLARE_API_TOKEN": TOKEN}
    if instance is not None:
        environment["ITINERARYWATCH_INSTANCE"] = instance
    status, text = _run(tmp_path, capsys, api, environment)
    assert (status, text.startswith("::error::"), named in text, Stub.calls) == (1, True, True, [])
    assert TOKEN not in text


def test_the_token_is_never_an_argument() -> None:
    """`main` takes the outputs file alone; the token comes from the environment."""
    assert cname.main([]) == 1
    assert cname.main(["a", "b"]) == 1
    assert cname.CLOUDFLARE_API == "https://api.cloudflare.com/client/v4"
