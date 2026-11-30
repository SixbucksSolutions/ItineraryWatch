//! A user's Celebrity search URL, read into the filters the adapter sends and checks.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A search URL MUST be `https://www.celebritycruises.com/cruises` with a non-empty `search=`,
//!   and MAY carry `sort`, `country` and `currency`. Each of those four MUST NOT be given twice,
//!   since the adapter cannot tell which value is meant.
//! - **Every other parameter is ignored**, such as a browser's tracking parameters (`utm_*`,
//!   `gclid`, `fbclid`), which users' pasted URLs carry: Celebrity keeps every filter inside
//!   `search=`, so ignoring them cannot broaden the search (the architect, 2026-11-29).
//! - `country` and `currency`, when present, MUST be `USA` and `USD`; absent, they mean the US
//!   market in US dollars (D33). Another value is a [`SearchUrlError`] the user sees, never a
//!   silent switch of market.
//! - A `nights:` or `startDate:` filter the adapter cannot parse is refused rather than sent
//!   unchecked, since the adapter checks every result against both.
//! - **The adapter maps `sort` as Celebrity's own search page does** ([`sort_variable`]):
//!   `by:X|order:Y` is `{"by": "X", "order": "Y"}`, `by:X` is `{"by": "X"}`, and `by:RECOMMENDED`,
//!   with or without an order, or no `sort`, is `{"by": "RECOMMENDED"}`
//!   (`docs/research/celebrity-days.md`). **Any other `sort` MUST be refused** before anything is
//!   fetched, since the adapter cannot tell what order it asks for.

use serde_json::{Map, Value};
use url::Url;

use crate::SearchUrlError;

/// The only host a search URL MAY name.
const HOST: &str = "www.celebritycruises.com";

/// The only path a search URL MAY name.
const PATH: &str = "/cruises";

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
    /// The search URL's `sort` value as given, such as `by:NIGHTS|order:DESC`, or `None` when it
    /// has none. The adapter maps it with [`sort_variable`].
    pub(crate) sort: Option<String>,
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
    for (name, value) in url.query_pairs() {
        let slot = match name.as_ref() {
            "search" => &mut search,
            "sort" => &mut sort,
            "country" => &mut country,
            "currency" => &mut currency,
            _ => continue,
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
            "The search is for country `{}`, and ItineraryWatch reads only `{COUNTRY}`.",
            shorten(&country, 20)
        )));
    }
    if let Some(currency) = currency.filter(|currency| currency != CURRENCY) {
        return Err(SearchUrlError::new(format!(
            "The search is in currency `{}`, and ItineraryWatch reads only `{CURRENCY}`.",
            shorten(&currency, 20)
        )));
    }
    let filters = search
        .filter(|search| !search.is_empty())
        .ok_or_else(|| SearchUrlError::new("The search URL has no `search=` filters."))?;
    let mut search = read_filters(filters)?;
    search.sort = sort;
    Ok(search)
}

/// The search's canonical form, as [`CelebrityAdapter`](crate::CelebrityAdapter) describes it:
/// `celebrity:country=USA&currency=USD&search=` and the filters as sent, read by [`parse`] and
/// refused, as [`sort_variable`] refuses it, when its `sort` cannot be mapped.
///
/// # Errors
///
/// A [`SearchUrlError`] exactly when the adapter's `read` would refuse the URL.
pub(crate) fn canonical(search_url: &str) -> Result<String, SearchUrlError> {
    let search = parse(search_url)?;
    sort_variable(search.sort.as_deref())?;
    // The market is a constant while the adapter refuses any other (D33); were another allowed,
    // it MUST come from the search as read, and the US market's text MUST stay as it is.
    Ok(format!(
        "celebrity:country={COUNTRY}&currency={CURRENCY}&search={}",
        search.filters
    ))
}

/// Reads the `search=` value: filters separated by `|`, each `key:value`.
fn read_filters(filters: String) -> Result<Search, SearchUrlError> {
    let mut nights = None;
    let mut start_dates = None;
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
            _ => {}
        }
    }
    Ok(Search {
        filters,
        nights,
        start_dates,
        sort: None,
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
                    "The search's `nights:` filter `{}` is not one ItineraryWatch can check.",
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
            "The search's `startDate:` filter `{}` is not one ItineraryWatch can check.",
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

    use super::{Nights, canonical, is_date, nights_match, parse, shorten, sort_variable};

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
    fn other_parameters_are_ignored() {
        let search = parse(
            "https://www.celebritycruises.com/cruises?utm_source=mail&search=nights:7&gclid=a&utm_source=b&=c&fbclid=d",
        )
        .expect("Tracking parameters do not stop a search");
        assert_eq!(search.filters, "nights:7");
    }

    #[test]
    fn an_absent_market_is_the_us_market() {
        let search = parse("https://www.celebritycruises.com/cruises?search=nights:7")
            .expect("A search with no market named is a US search");
        assert_eq!(search.nights, Some(vec![Nights::Exactly(7)]));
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
            .expect("Parsing does not refuse a sort; the adapter maps it");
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

    /// Terry's search's canonical form (D2), which `docs/history-table.md` quotes.
    const TERRY_CANONICAL: &str = "celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

    #[test]
    fn terrys_search_has_its_canonical_form() {
        assert_eq!(canonical(TERRY).as_deref(), Ok(TERRY_CANONICAL));
    }

    #[test]
    fn what_does_not_reach_the_request_is_left_out() {
        for url in [
            // No sort, another sort, and the sort first.
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&country=USA&currency=USD",
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:PRICE|order:ASC",
            "https://www.celebritycruises.com/cruises?sort=by:RECOMMENDED&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
            // No market: the US market the adapter assumes.
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
            // Tracking parameters and a fragment.
            "https://www.celebritycruises.com/cruises?utm_source=mail&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&gclid=abc&fbclid=x#results",
            // The scheme's and host's case, and the default port.
            "HTTPS://WWW.CelebrityCruises.COM:443/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
            // The filters percent-encoded.
            "https://www.celebritycruises.com/cruises?search=nights%3A9~11%2Cgte12%7CstartDate%3A2028-01-01~2028-01-31%7Cvisiting%3ACARI",
        ] {
            assert_eq!(canonical(url).as_deref(), Ok(TERRY_CANONICAL), "{url}");
        }
    }

    #[test]
    fn searches_that_could_differ_are_kept_apart() {
        let base = canonical(TERRY).expect("A search");
        for url in [
            // The filters in another order.
            "https://www.celebritycruises.com/cruises?search=visiting:CARI|nights:9~11,gte12|startDate:2028-01-01~2028-01-31",
            // Alternatives in another order.
            "https://www.celebritycruises.com/cruises?search=nights:gte12,9~11|startDate:2028-01-01~2028-01-31|visiting:CARI",
            // Another filter's value, and one filter fewer.
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:ALAS",
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31",
            // The filters' case.
            "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:cari",
        ] {
            let other = canonical(url).expect("A search");
            assert_ne!(other, base, "{url}");
        }
    }

    #[test]
    fn the_filters_are_kept_byte_for_byte_and_last() {
        // `+` is a space and `%26` an `&`, as the request sends them.
        assert_eq!(
            canonical("https://www.celebritycruises.com/cruises?search=visiting:CARI%26x|ship:A+B")
                .as_deref(),
            Ok("celebrity:country=USA&currency=USD&search=visiting:CARI&x|ship:A B")
        );
    }

    #[test]
    fn a_url_read_refuses_has_no_canonical_form() {
        for url in [
            "not a url",
            "http://www.celebritycruises.com/cruises?search=visiting:CARI",
            "https://www.royalcaribbean.com/cruises?search=visiting:CARI",
            "https://www.celebritycruises.com/cruise?search=visiting:CARI",
            "https://www.celebritycruises.com/cruises",
            "https://www.celebritycruises.com/cruises?search=visiting:CARI&country=GBR",
            "https://www.celebritycruises.com/cruises?search=visiting:CARI&currency=GBP",
            "https://www.celebritycruises.com/cruises?search=visiting:CARI&search=visiting:ALAS",
            "https://www.celebritycruises.com/cruises?search=nights:many",
            "https://www.celebritycruises.com/cruises?search=visiting:CARI&sort=NIGHTS",
        ] {
            let refused = canonical(url).expect_err(url);
            let read = parse(url).and_then(|search| sort_variable(search.sort.as_deref()));
            assert_eq!(read.err(), Some(refused), "{url}");
        }
    }
}
