//! A user's Celebrity search URL, read into the filters the reader sends and checks.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A search URL MUST be `https://www.celebritycruises.com/cruises` with a non-empty `search=`,
//!   and MAY carry `sort`, `country` and `currency`. Each of those four MUST NOT be given twice,
//!   since the reader cannot tell which value is meant.
//! - **Every other parameter is ignored**, such as a browser's tracking parameters (`utm_*`,
//!   `gclid`, `fbclid`), which users' pasted URLs carry: Celebrity keeps every filter inside
//!   `search=`, so ignoring them cannot broaden the search (the architect, 2026-11-29). The report
//!   notes their names, never their values.
//! - `country` and `currency`, when present, MUST be `USA` and `USD`; absent, they mean the US
//!   market in US dollars (D33). Another value is a [`SearchUrlError`] the user sees, never a
//!   silent switch of market.
//! - A `nights:` or `startDate:` filter the reader cannot parse is refused rather than sent
//!   unchecked, since the reader checks every result against both.
//! - **The adapter maps `sort` as Celebrity's own search page does** ([`sort_variable`]):
//!   `by:X|order:Y` is `{"by": "X", "order": "Y"}`, `by:X` is `{"by": "X"}`, and `by:RECOMMENDED`,
//!   with or without an order, or no `sort`, is `{"by": "RECOMMENDED"}`
//!   (`docs/research/celebrity-days.md`). **Any other `sort` MUST be refused** before anything is
//!   fetched, since the adapter cannot tell what order it asks for. The one-request reader does
//!   not send a sort, and does not refuse one.

use serde_json::{Map, Value};
use url::Url;

use crate::SearchUrlError;

/// The only host a search URL MAY name.
const HOST: &str = "www.celebritycruises.com";

/// The only path a search URL MAY name.
const PATH: &str = "/cruises";

/// The most ignored parameter names a search keeps for its note.
const MAX_IGNORED: usize = 8;

/// The country a search MUST be for, as the search URL names it (D33).
const COUNTRY: &str = "USA";

/// The currency a search MUST be priced in, as the search URL names it (D33).
const CURRENCY: &str = "USD";

/// A search URL, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Search {
    /// The `search=` value as given, which `cruiseSearch` takes as its `filters`.
    pub(crate) filters: String,
    /// The `nights:` filter's alternatives, or `None` when the search has none.
    pub(crate) nights: Option<Vec<Nights>>,
    /// The `startDate:` filter's first and last days, inclusive, or `None` when it has none.
    pub(crate) start_dates: Option<(String, String)>,
    /// The keys of the filters the response does not echo, such as `visiting`, in their order.
    pub(crate) unchecked: Vec<String>,
    /// The search URL's `sort` value as given, such as `by:NIGHTS|order:DESC`, or `None` when it
    /// has none. The adapter maps it with [`sort_variable`]; the one-request reader does not send
    /// it.
    pub(crate) sort: Option<String>,
    /// The names of the parameters the reader ignored, such as `utm_source`, each once, in their
    /// order.
    pub(crate) ignored: Vec<String>,
}

/// One alternative of a `nights:` filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nights {
    /// Exactly this many nights, written `10`.
    Exactly(u64),
    /// From the first to the second, inclusive, written `9~11`.
    Between(u64, u64),
    /// This many or more, written `gte12`.
    AtLeast(u64),
}

impl Nights {
    /// Whether a sailing of `nights` nights matches this alternative.
    pub(crate) const fn matches(self, nights: u64) -> bool {
        match self {
            Self::Exactly(exact) => nights == exact,
            Self::Between(low, high) => low <= nights && nights <= high,
            Self::AtLeast(low) => nights >= low,
        }
    }
}

/// Whether a sailing of `nights` nights matches any of a filter's alternatives.
pub(crate) fn nights_match(alternatives: &[Nights], nights: u64) -> bool {
    alternatives
        .iter()
        .any(|alternative| alternative.matches(nights))
}

/// Reads a search URL.
pub(crate) fn parse(search_url: &str) -> Result<Search, SearchUrlError> {
    let url =
        Url::parse(search_url).map_err(|_| SearchUrlError::new("The search URL is not a URL."))?;
    if url.scheme() != "https" {
        return Err(SearchUrlError::new("The search URL is not an https URL."));
    }
    if url.host_str() != Some(HOST) || url.port().is_some() {
        return Err(SearchUrlError::new(format!(
            "The search URL is not on {HOST}."
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(SearchUrlError::new(
            "The search URL carries a user name or password.",
        ));
    }
    if url.path() != PATH {
        return Err(SearchUrlError::new(format!(
            "The search URL's path is not {PATH}."
        )));
    }

    let mut search = None;
    let mut sort = None;
    let mut country = None;
    let mut currency = None;
    let mut ignored: Vec<String> = Vec::new();
    for (name, value) in url.query_pairs() {
        let slot = match name.as_ref() {
            "search" => &mut search,
            "sort" => &mut sort,
            "country" => &mut country,
            "currency" => &mut currency,
            other => {
                let other = shorten(other, 40);
                if !other.is_empty() && !ignored.contains(&other) && ignored.len() < MAX_IGNORED {
                    ignored.push(other);
                }
                continue;
            }
        };
        if slot.is_some() {
            return Err(SearchUrlError::new(format!(
                "The search URL gives its `{name}` parameter more than once."
            )));
        }
        *slot = Some(value.into_owned());
    }

    if let Some(country) = country.filter(|country| country != COUNTRY) {
        return Err(SearchUrlError::new(format!(
            "The search is for country `{}`, and this reader reads only `{COUNTRY}`.",
            shorten(&country, 20)
        )));
    }
    if let Some(currency) = currency.filter(|currency| currency != CURRENCY) {
        return Err(SearchUrlError::new(format!(
            "The search is in currency `{}`, and this reader reads only `{CURRENCY}`.",
            shorten(&currency, 20)
        )));
    }
    let filters = search
        .filter(|search| !search.is_empty())
        .ok_or_else(|| SearchUrlError::new("The search URL has no `search=` filters."))?;
    let mut search = read_filters(filters)?;
    search.sort = sort;
    search.ignored = ignored;
    Ok(search)
}

/// Reads the `search=` value: filters separated by `|`, each `key:value`.
fn read_filters(filters: String) -> Result<Search, SearchUrlError> {
    let mut nights = None;
    let mut start_dates = None;
    let mut unchecked: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for part in filters.split('|') {
        let Some((key, value)) = part.split_once(':') else {
            return Err(SearchUrlError::new(
                "A filter in the search URL's `search=` is not `key:value`.",
            ));
        };
        if key.is_empty() || value.is_empty() {
            return Err(SearchUrlError::new(
                "A filter in the search URL's `search=` has an empty key or value.",
            ));
        }
        if seen.contains(&key) {
            return Err(SearchUrlError::new(format!(
                "The search URL's `search=` gives its `{}:` filter more than once.",
                shorten(key, 40)
            )));
        }
        seen.push(key);
        match key {
            "nights" => nights = Some(read_nights(value)?),
            "startDate" => start_dates = Some(read_start_dates(value)?),
            other => unchecked.push(other.to_owned()),
        }
    }
    Ok(Search {
        filters,
        nights,
        start_dates,
        unchecked,
        sort: None,
        ignored: Vec::new(),
    })
}

/// Reads a `nights:` value, such as `9~11,gte12`.
fn read_nights(value: &str) -> Result<Vec<Nights>, SearchUrlError> {
    value
        .split(',')
        .map(|alternative| {
            if let Some(low) = alternative.strip_prefix("gte") {
                number(low).map(Nights::AtLeast)
            } else if let Some((low, high)) = alternative.split_once('~') {
                match (number(low), number(high)) {
                    (Some(low), Some(high)) if low <= high => Some(Nights::Between(low, high)),
                    _ => None,
                }
            } else {
                number(alternative).map(Nights::Exactly)
            }
            .ok_or_else(|| {
                SearchUrlError::new(format!(
                    "The search's `nights:` filter `{}` is not one this reader can check.",
                    shorten(value, 40)
                ))
            })
        })
        .collect()
}

/// Reads a `startDate:` value, such as `2028-01-01~2028-01-31`.
fn read_start_dates(value: &str) -> Result<(String, String), SearchUrlError> {
    match value.split_once('~') {
        Some((first, last)) if is_date(first) && is_date(last) && first <= last => {
            Ok((first.to_owned(), last.to_owned()))
        }
        _ => Err(SearchUrlError::new(format!(
            "The search's `startDate:` filter `{}` is not one this reader can check.",
            shorten(value, 40)
        ))),
    }
}

/// The sort Celebrity's own search page sends when its URL names none, or names this one.
const RECOMMENDED: &str = "RECOMMENDED";

/// The `sort` variable the adapter sends for a search URL's `sort` value, or for none.
///
/// # Errors
///
/// A [`SearchUrlError`] when `sort` is not `by:<key>`, optionally with `|order:<order>`, in either
/// order: a part that is not `key:value`, an empty key or value, a key other than `by` and
/// `order`, a key given twice, or no `by`.
pub(crate) fn sort_variable(sort: Option<&str>) -> Result<Value, SearchUrlError> {
    let refused = || {
        SearchUrlError::new(format!(
            "The search URL's `sort` `{}` is not `by:<key>` with an optional `|order:<order>`.",
            shorten(sort.unwrap_or_default(), 40)
        ))
    };
    let Some(sort) = sort else {
        return Ok(recommended());
    };
    let mut by = None;
    let mut order = None;
    for part in sort.split('|') {
        let (key, value) = part.split_once(':').ok_or_else(refused)?;
        let slot = match key {
            "by" => &mut by,
            "order" => &mut order,
            _ => return Err(refused()),
        };
        if value.is_empty() || slot.is_some() {
            return Err(refused());
        }
        *slot = Some(value);
    }
    match (by.ok_or_else(refused)?, order) {
        (RECOMMENDED, _) => Ok(recommended()),
        (by, order) => {
            let mut variable = Map::new();
            variable.insert("by".to_owned(), Value::from(by));
            if let Some(order) = order {
                variable.insert("order".to_owned(), Value::from(order));
            }
            Ok(Value::Object(variable))
        }
    }
}

/// `{"by": "RECOMMENDED"}`, the sort of a search URL with none.
fn recommended() -> Value {
    let mut variable = Map::new();
    variable.insert("by".to_owned(), Value::from(RECOMMENDED));
    Value::Object(variable)
}

/// A whole number written in ASCII digits only.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Whether `text` is a date written `YYYY-MM-DD`, with a month and a day in range.
pub(crate) fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (Some(_), Some(month), Some(day)) = (
        number(&text[0..4]),
        number(&text[5..7]),
        number(&text[8..10]),
    ) else {
        return false;
    };
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// `text` cut to `max` characters, with "…" when it was cut.
pub(crate) fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Nights, is_date, nights_match, parse, shorten, sort_variable};

    const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

    #[test]
    fn terrys_example_is_read() {
        let search = parse(TERRY).expect("Terry's example is a search");
        assert_eq!(
            search.filters,
            "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI"
        );
        assert_eq!(
            search.nights,
            Some(vec![Nights::Between(9, 11), Nights::AtLeast(12)])
        );
        assert_eq!(
            search.start_dates,
            Some(("2028-01-01".to_owned(), "2028-01-31".to_owned()))
        );
        assert_eq!(search.unchecked, vec!["visiting".to_owned()]);
        assert_eq!(search.sort.as_deref(), Some("by:NIGHTS|order:DESC"));
    }

    #[test]
    fn a_percent_encoded_search_reads_the_same() {
        let encoded = "https://www.celebritycruises.com/cruises?search=nights%3A9~11%2Cgte12%7CstartDate%3A2028-01-01~2028-01-31%7Cvisiting%3ACARI";
        let search = parse(encoded).expect("An encoded search is a search");
        assert_eq!(
            search.filters,
            "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI"
        );
        assert_eq!(search.sort, None);
    }

    #[test]
    fn other_sites_paths_and_markets_are_refused() {
        for url in [
            "http://www.celebritycruises.com/cruises?search=nights:7",
            "https://www.royalcaribbean.com/cruises?search=nights:7",
            "https://celebritycruises.com/cruises?search=nights:7",
            "https://www.celebritycruises.com:8443/cruises?search=nights:7",
            "https://user@www.celebritycruises.com/cruises?search=nights:7",
            "https://www.celebritycruises.com/gb/cruises?search=nights:7",
            "https://www.celebritycruises.com/cruises",
            "https://www.celebritycruises.com/cruises?search=",
            "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
            "https://www.celebritycruises.com/cruises?search=nights:7&currency=GBP",
            "https://www.celebritycruises.com/cruises?search=nights:7&search=nights:8",
            "https://www.celebritycruises.com/cruises?search=nights:7&currency=USD&currency=GBP",
            "https://www.celebritycruises.com/cruises?search=nights:7&utm_source=x&currency=GBP",
            "https://www.celebritycruises.com/cruises?utm_source=x&gclid=y",
            "https://www.celebritycruises.com/cruises?search=nights",
            "https://www.celebritycruises.com/cruises?search=nights:lte7",
            "https://www.celebritycruises.com/cruises?search=nights:9~7",
            "https://www.celebritycruises.com/cruises?search=startDate:2028-01",
            "https://www.celebritycruises.com/cruises?search=nights:7|nights:8",
            "not a url",
        ] {
            assert!(parse(url).is_err(), "{url} is refused");
        }
    }

    #[test]
    fn other_parameters_are_ignored_and_named() {
        let search = parse(
            "https://www.celebritycruises.com/cruises?utm_source=mail&search=nights:7&gclid=a&utm_source=b&=c&fbclid=d",
        )
        .expect("Tracking parameters do not stop a search");
        assert_eq!(search.filters, "nights:7");
        assert_eq!(search.ignored, vec!["utm_source", "gclid", "fbclid"]);
    }

    #[test]
    fn an_absent_market_is_the_us_market() {
        let search = parse("https://www.celebritycruises.com/cruises?search=nights:7")
            .expect("A search with no market named is a US search");
        assert_eq!(search.nights, Some(vec![Nights::Exactly(7)]));
        assert_eq!(search.unchecked, Vec::<String>::new());
    }

    #[test]
    fn nights_alternatives_match() {
        let alternatives = [
            Nights::Between(9, 11),
            Nights::AtLeast(12),
            Nights::Exactly(5),
        ];
        for (nights, expected) in [(5, true), (6, false), (8, false), (9, true), (11, true)] {
            assert_eq!(nights_match(&alternatives, nights), expected, "{nights}");
        }
        assert!(nights_match(&alternatives, 40));
    }

    #[test]
    fn sorts_map_as_the_site_maps_them() {
        for (sort, expected) in [
            (None, json!({"by": "RECOMMENDED"})),
            (
                Some("by:NIGHTS|order:DESC"),
                json!({"by": "NIGHTS", "order": "DESC"}),
            ),
            (
                Some("order:ASC|by:PRICE"),
                json!({"by": "PRICE", "order": "ASC"}),
            ),
            (Some("by:NIGHTS"), json!({"by": "NIGHTS"})),
            (Some("by:RECOMMENDED"), json!({"by": "RECOMMENDED"})),
            (
                Some("by:RECOMMENDED|order:DESC"),
                json!({"by": "RECOMMENDED"}),
            ),
        ] {
            assert_eq!(sort_variable(sort), Ok(expected), "{sort:?}");
        }
    }

    #[test]
    fn any_other_sort_is_refused() {
        for sort in [
            "",
            "NIGHTS",
            "by",
            "by:",
            ":NIGHTS",
            "order:DESC",
            "by:NIGHTS|order:",
            "by:NIGHTS|",
            "by:NIGHTS|order:DESC|by:PRICE",
            "by:NIGHTS|order:DESC|order:ASC",
            "by:NIGHTS|direction:DESC",
            "sort:NIGHTS",
        ] {
            let refused = sort_variable(Some(sort)).expect_err(sort);
            assert!(refused.to_string().starts_with("The search URL's `sort`"));
        }
    }

    #[test]
    fn the_sort_is_kept_as_given() {
        let search = parse(
            "https://www.celebritycruises.com/cruises?search=nights:7&sort=by%3ANIGHTS%7Corder%3AASC",
        )
        .expect("A sorted search is a search");
        assert_eq!(search.sort.as_deref(), Some("by:NIGHTS|order:ASC"));
        let search = parse("https://www.celebritycruises.com/cruises?search=nights:7&sort=bogus")
            .expect("The one-request reader does not refuse a sort");
        assert_eq!(search.sort.as_deref(), Some("bogus"));
    }

    #[test]
    fn dates_and_shortening() {
        assert!(is_date("2028-01-17"));
        assert!(!is_date("2028-13-01"));
        assert!(!is_date("2028-1-17"));
        assert!(!is_date("2028-01-17T00:00:00"));
        assert_eq!(shorten("abcd", 3), "abc…");
        assert_eq!(shorten("abc", 3), "abc");
    }
}
