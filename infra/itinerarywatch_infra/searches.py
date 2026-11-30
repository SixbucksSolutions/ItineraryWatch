"""The search URLs the checker reads (E0.4-T03-S01, E0.5-T01-S02), checked at synthesis.

RFC 2119 keywords; the capitals are load-bearing.

- **`cdk synth` MUST refuse a search URL that no cruise line's adapter reads**: Celebrity and
  Norwegian are the lines with one, so any other site's URL is refused.
- **It MUST refuse a URL its line's adapter would refuse.** The adapters are Rust, and this module
  mirrors their rules in Python. For Celebrity (`crates/celebrity/src/search.rs`): the scheme, the
  host, no port, no user name, the path, `search`, `sort`, `country` and `currency` each at most
  once, the US market, a non-empty `search` whose filters are each `key:value` with no key twice,
  the `nights:` and `startDate:` filters it checks, and the `sort` forms it maps. For Norwegian
  (`crates/norwegian/src/search.rs`): the scheme, the host `www.ncl.com`, no port, no user name,
  the path `/vacations`, `destinations`, `dates` and `durations` each exactly once and not empty,
  `sort` at most once and not empty, each duration one of `NORWEGIAN_DURATIONS`, and no other
  parameter but a tracking one in `NORWEGIAN_TRACKING_PARAMETERS`, which is ignored. **It gives the
  same canonical form as the adapter**, so that a duplicate is found by the same rule as the
  search's id.
- **Where the two could differ, this module MUST be the stricter**: a URL it accepts, the adapter
  MUST accept with the same canonical form. A URL that only the WHATWG URL parser the adapters use
  would make sense of, such as one with a raw space, a dot segment in its path, a port written
  `0443` or a query that is not UTF-8 once percent-decoded, is refused here, though the adapter
  would read it.
- **One table of cases for each line is run by both sides**: `fixtures/celebrity/search-urls.json`
  by the `celebrity` crate's test through the adapter's `canonical_search`, and
  `fixtures/norwegian/search-urls.json` by the `norwegian` crate's test through its
  `canonical_search`, and both by `tests/test_searches.py` through `canonical_search` here, so that
  the two sides cannot drift without a test failing.
"""

import re
from urllib.parse import SplitResult, parse_qsl, quote, urlsplit

CELEBRITY_HOST = "www.celebritycruises.com"
CELEBRITY_PATH = "/cruises"
# The market the adapter reads, and the only one a URL MAY name (D33).
CELEBRITY_COUNTRY = "USA"
CELEBRITY_CURRENCY = "USD"
# The prefix of every Celebrity canonical form: the market is a constant while no other is read.
CELEBRITY_CANONICAL_PREFIX = (
    f"celebrity:country={CELEBRITY_COUNTRY}&currency={CELEBRITY_CURRENCY}&search="
)
# Norwegian's search URL: its one host, of the hosts that are Norwegian's, and its path.
NORWEGIAN_HOST = "www.ncl.com"
NORWEGIAN_HOSTS = frozenset({NORWEGIAN_HOST, "ncl.com"})
NORWEGIAN_PATH = "/vacations"
# The prefix of every Norwegian canonical form, which is that line's alone.
NORWEGIAN_CANONICAL_PREFIX = "norwegian:"
# The filters a Norwegian search URL MUST give, in the canonical form's order, and the one it MAY.
NORWEGIAN_FILTERS = ("destinations", "dates", "durations")
NORWEGIAN_SORT = "sort"
# The duration buckets Norwegian's site offers, labelled in days (D24): the crate's `DURATIONS`.
NORWEGIAN_DURATIONS = frozenset({"1-4", "5-8", "9-14", "15"})
# The parameters that track a visit, which a Norwegian URL MAY carry and the adapter ignores: the
# crate's `TRACKING_PARAMETERS`. An entry ending in `*` matches a name that starts with what comes
# before it; both ignore ASCII case only.
NORWEGIAN_TRACKING_PARAMETERS = (
    "utm_*",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "_ga",
    "_gl",
    "srsltid",
    "fbclid",
    "igshid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "yclid",
    "ttclid",
    "twclid",
    "li_fat_id",
)
# The characters the adapter's request keeps in a value besides RFC 3986's unreserved ones, which
# `quote` always keeps; every other byte is written `%XX` in uppercase.
_NORWEGIAN_KEPT = ","
# Lowers ASCII letters only, as Rust's `eq_ignore_ascii_case` compares, and no other character.
_ASCII_LOWER = str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz")
# The parameters the adapter reads; it ignores every other one, such as `utm_source`.
_READ_PARAMETERS = ("search", "sort", "country", "currency")
# The default port of `https`, which the URL parser drops, so that the adapter sees no port.
_HTTPS_PORT = "443"
# A URL MAY hold only these characters: RFC 3986's unreserved, reserved and `%`, and the `|`
# Celebrity's filters use. Anything else, such as a space, a quote or `\`, is refused.
_URL_CHARACTERS = re.compile(r"[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%|]*")
_DIGITS = re.compile(r"[0-9]+")
# The largest number the adapter reads, a `u64`.
_MAX_NUMBER = 2**64 - 1
_DATE_LENGTH = 10
_MONTHS = range(1, 13)
_DAYS = range(1, 32)


class SearchUrlError(ValueError):
    """A search URL that no adapter reads, as a sentence for a person."""


def canonical_search(url: str) -> str:
    """Return the search's canonical form, as its line's adapter gives it.

    Raises `SearchUrlError` when no adapter reads the URL, or its line's adapter would refuse it.
    """
    if _URL_CHARACTERS.fullmatch(url) is None:
        message = (
            "The search URL holds a character that MUST be percent-encoded, such as a space or a"
            " quote."
        )
        raise SearchUrlError(message)
    try:
        parts = urlsplit(url)
    except ValueError as error:
        message = "The search URL is not a URL."
        raise SearchUrlError(message) from error
    host, _, port = parts.netloc.rpartition("@")[2].partition(":")
    host = host.lower()
    if host == CELEBRITY_HOST:
        return _celebrity(parts.scheme, parts.netloc, parts.path, parts.query, port)
    if host in NORWEGIAN_HOSTS:
        return _norwegian(parts, host, port)
    message = (
        "The search URL is not on a cruise line's site with an adapter: only Celebrity's and"
        " Norwegian's."
    )
    raise SearchUrlError(message)


def _celebrity(scheme: str, netloc: str, path: str, query: str, port: str) -> str:
    if scheme != "https":
        message = "The search URL is not an https URL."
        raise SearchUrlError(message)
    if "@" in netloc:
        message = "The search URL carries a user name or password."
        raise SearchUrlError(message)
    if ":" in netloc and port != _HTTPS_PORT:
        message = f"The search URL names a port; it MUST be on {CELEBRITY_HOST}."
        raise SearchUrlError(message)
    if path != CELEBRITY_PATH:
        message = f"The search URL's path is not {CELEBRITY_PATH}."
        raise SearchUrlError(message)
    read = _read_parameters(query)
    if read.get("country", CELEBRITY_COUNTRY) != CELEBRITY_COUNTRY:
        message = f"The search is for another country; ItineraryWatch reads `{CELEBRITY_COUNTRY}`."
        raise SearchUrlError(message)
    if read.get("currency", CELEBRITY_CURRENCY) != CELEBRITY_CURRENCY:
        message = f"The search is in another currency; ItineraryWatch reads `{CELEBRITY_CURRENCY}`."
        raise SearchUrlError(message)
    filters = read.get("search", "")
    if not filters:
        message = "The search URL has no `search=` filters."
        raise SearchUrlError(message)
    _check_filters(filters)
    _check_sort(read.get("sort"))
    return CELEBRITY_CANONICAL_PREFIX + filters


def _norwegian(parts: SplitResult, host: str, port: str) -> str:
    if parts.scheme != "https":
        message = "The search URL is not an https URL."
        raise SearchUrlError(message)
    if "@" in parts.netloc:
        message = "The search URL carries a user name or password."
        raise SearchUrlError(message)
    if host != NORWEGIAN_HOST:
        message = f"The search URL is not on {NORWEGIAN_HOST}, Norwegian's site."
        raise SearchUrlError(message)
    if ":" in parts.netloc and port != _HTTPS_PORT:
        message = f"The search URL names a port; it MUST be on {NORWEGIAN_HOST}."
        raise SearchUrlError(message)
    if parts.path != NORWEGIAN_PATH:
        message = f"The search URL's path is not {NORWEGIAN_PATH}, Norwegian's US search."
        raise SearchUrlError(message)
    values = _norwegian_parameters(parts.query)
    for name in NORWEGIAN_FILTERS:
        if name not in values:
            message = f"The search URL has no `{name}`."
            raise SearchUrlError(message)
    for duration in values["durations"].split(","):
        if duration not in NORWEGIAN_DURATIONS:
            message = (
                "A duration in the search URL's `durations` is not one of 1-4, 5-8, 9-14 and 15."
            )
            raise SearchUrlError(message)
    return NORWEGIAN_CANONICAL_PREFIX + "&".join(
        f"{name}={quote(values[name], safe=_NORWEGIAN_KEPT)}" for name in NORWEGIAN_FILTERS
    )


def _norwegian_parameters(query: str) -> dict[str, str]:
    """Return the filters and the sort, each given once and not empty, percent-decoded.

    A tracking parameter is skipped; any other parameter is refused, by name, since on Norwegian's
    site it MAY be a filter, and reading the search without it could read a broader one.
    """
    values: dict[str, str] = {}
    for name, value in _pairs(query):
        if _is_norwegian_tracking(name):
            continue
        if name not in NORWEGIAN_FILTERS and name != NORWEGIAN_SORT:
            message = f"The search URL's parameter `{name[:40]}` is not one the adapter reads."
            raise SearchUrlError(message)
        if not value:
            message = f"The search URL's `{name}` is empty."
            raise SearchUrlError(message)
        if name in values:
            message = f"The search URL gives `{name}` more than once."
            raise SearchUrlError(message)
        values[name] = value
    return values


def _is_norwegian_tracking(name: str) -> bool:
    """Whether `name` is in `NORWEGIAN_TRACKING_PARAMETERS`, ignoring ASCII case only."""
    lowered = name.translate(_ASCII_LOWER)
    return any(
        lowered.startswith(entry.removesuffix("*")) if entry.endswith("*") else lowered == entry
        for entry in NORWEGIAN_TRACKING_PARAMETERS
    )


def _pairs(query: str) -> list[tuple[str, str]]:
    """Return the query's parameters in order, percent-decoded, refusing one that is not UTF-8."""
    try:
        return parse_qsl(query, keep_blank_values=True, encoding="utf-8", errors="strict")
    except UnicodeDecodeError as error:
        message = "The search URL's query is not UTF-8 once percent-decoded."
        raise SearchUrlError(message) from error


def _read_parameters(query: str) -> dict[str, str]:
    """Return the parameters the adapter reads, each given at most once, percent-decoded."""
    read: dict[str, str] = {}
    for name, value in _pairs(query):
        if name not in _READ_PARAMETERS:
            continue
        if name in read:
            message = f"The search URL gives its `{name}` parameter more than once."
            raise SearchUrlError(message)
        read[name] = value
    return read


def _check_filters(filters: str) -> None:
    seen: set[str] = set()
    for part in filters.split("|"):
        key, colon, value = part.partition(":")
        if not colon:
            message = "A filter in the search URL's `search=` is not `key:value`."
            raise SearchUrlError(message)
        if not key or not value:
            message = "A filter in the search URL's `search=` has an empty key or value."
            raise SearchUrlError(message)
        if key in seen:
            message = f"The search URL's `search=` gives its `{key}:` filter more than once."
            raise SearchUrlError(message)
        seen.add(key)
        if key == "nights" and not _nights(value):
            message = "The search's `nights:` filter is not one ItineraryWatch can check."
            raise SearchUrlError(message)
        if key == "startDate" and not _start_dates(value):
            message = "The search's `startDate:` filter is not one ItineraryWatch can check."
            raise SearchUrlError(message)


def _number(text: str) -> int | None:
    """Return a whole number written in ASCII digits only, as the adapter reads one."""
    if _DIGITS.fullmatch(text) is None:
        return None
    number = int(text)
    return number if number <= _MAX_NUMBER else None


def _nights(value: str) -> bool:
    """Whether the adapter reads a `nights:` value: alternatives `10`, `9~11` or `gte12`."""
    for alternative in value.split(","):
        if alternative.startswith("gte"):
            if _number(alternative.removeprefix("gte")) is None:
                return False
        elif "~" in alternative:
            low_text, _, high_text = alternative.partition("~")
            low, high = _number(low_text), _number(high_text)
            if low is None or high is None or low > high:
                return False
        elif _number(alternative) is None:
            return False
    return True


def _is_date(text: str) -> bool:
    """Whether `text` is `YYYY-MM-DD` with a month and a day in range, as the adapter checks."""
    if not text.isascii() or len(text) != _DATE_LENGTH or text[4] != "-" or text[7] != "-":
        return False
    year, month, day = _number(text[0:4]), _number(text[5:7]), _number(text[8:10])
    return year is not None and month in _MONTHS and day in _DAYS


def _start_dates(value: str) -> bool:
    """Whether the adapter reads a `startDate:` value: `first~last`, inclusive, in order."""
    first, tilde, last = value.partition("~")
    return bool(tilde) and _is_date(first) and _is_date(last) and first <= last


def _check_sort(sort: str | None) -> None:
    """Refuse a `sort` the adapter cannot map: `by:<key>` with an optional `|order:<order>`."""
    if sort is None:
        return
    message = "The search URL's `sort` is not `by:<key>` with an optional `|order:<order>`."
    slots: dict[str, str] = {}
    for part in sort.split("|"):
        key, colon, value = part.partition(":")
        if not colon or key not in {"by", "order"} or not value or key in slots:
            raise SearchUrlError(message)
        slots[key] = value
    if "by" not in slots:
        raise SearchUrlError(message)
