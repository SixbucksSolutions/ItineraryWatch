//! The Celebrity adapter's canonical search form (E0.4-T02-S02), through
//! `Adapter::canonical_search`: what two URLs share exactly when the adapter reads them as one search, and what keeps two
//! searches that could list different sailings apart. A search's id is a hash of it, so a test
//! here pins the text itself. No test makes a request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use celebrity::{CelebrityAdapter, Fetch, FetchError, HttpRequest, HttpResponse};
use sailing::{Adapter, ReadError};

/// Terry's example search (D2).
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The `search=` value of Terry's search.
const TERRY_FILTERS: &str = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// Terry's search's canonical form, as the adapter's rustdoc gives it. A search's id is a hash of
/// this text, so a change to it splits every stored search's history.
const TERRY_CANONICAL: &str = "celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// A transport that panics if it is asked for anything.
struct NeverFetch;

impl Fetch for NeverFetch {
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        panic!("A request was made, and this check MUST make none");
    }
}

/// The canonical form of a URL that is a search.
fn canonical(url: &str) -> String {
    CelebrityAdapter
        .canonical_search(url)
        .unwrap_or_else(|error| panic!("{url} is a search: {error:?}"))
}

/// A search URL with these `search=` filters, and nothing else.
fn with_filters(filters: &str) -> String {
    format!("https://www.celebritycruises.com/cruises?search={filters}")
}

#[test]
fn the_form_starts_with_celebrity_and_holds_the_filters_and_the_market() {
    let form = canonical(TERRY);

    assert!(form.starts_with("celebrity:"), "{form}");
    assert!(form.contains(TERRY_FILTERS), "The filters, as sent: {form}");
    assert!(form.contains("USA"), "The market's country: {form}");
    assert!(form.contains("USD"), "The market's currency: {form}");
}

#[test]
fn terrys_search_has_the_form_its_rustdoc_gives() {
    assert_eq!(canonical(TERRY), TERRY_CANONICAL);
}

#[test]
fn the_form_is_the_same_each_time() {
    assert_eq!(canonical(TERRY), canonical(TERRY));
}

#[test]
fn tracking_parameters_do_not_change_the_form() {
    let base = canonical(TERRY);
    for url in [
        format!("{TERRY}&utm_source=x&gclid=y"),
        format!("{TERRY}&fbclid=z"),
        format!("{TERRY}&utm_source=x&utm_source=y"),
        format!("{TERRY}&=blank&unknown=1"),
        TERRY.replacen("cruises?", "cruises?utm_medium=mail&gclid=abc&", 1),
        format!("{TERRY}#results"),
    ] {
        assert_eq!(canonical(&url), base, "{url}");
    }
    assert!(!base.contains("utm_"), "{base}");
    assert!(!base.contains("gclid"), "{base}");
}

#[test]
fn the_order_of_the_parameters_does_not_change_the_form() {
    let base = canonical(TERRY);
    for url in [
        format!(
            "https://www.celebritycruises.com/cruises?currency=USD&country=USA&sort=by:NIGHTS|order:DESC&search={TERRY_FILTERS}"
        ),
        format!(
            "https://www.celebritycruises.com/cruises?sort=by:NIGHTS|order:DESC&search={TERRY_FILTERS}&currency=USD&country=USA"
        ),
        format!(
            "https://www.celebritycruises.com/cruises?country=USA&search={TERRY_FILTERS}&currency=USD&sort=by:NIGHTS|order:DESC"
        ),
    ] {
        assert_eq!(canonical(&url), base, "{url}");
    }
}

#[test]
fn a_percent_encoded_search_gives_the_same_form_as_a_plain_one() {
    let base = canonical(TERRY);
    for url in [
        "https://www.celebritycruises.com/cruises?search=nights%3A9~11%2Cgte12%7CstartDate%3A2028-01-01~2028-01-31%7Cvisiting%3ACARI&sort=by%3ANIGHTS%7Corder%3ADESC&country=USA&currency=USD",
        // The hexadecimal digits in lowercase.
        "https://www.celebritycruises.com/cruises?search=nights%3a9~11%2cgte12%7cstartDate%3a2028-01-01~2028-01-31%7cvisiting%3aCARI&country=USA&currency=USD",
    ] {
        assert_eq!(canonical(url), base, "{url}");
    }
    assert!(
        !base.contains('%'),
        "The form holds the decoded filters: {base}"
    );
}

#[test]
fn an_absent_market_gives_the_same_form_as_the_us_market() {
    let plain = with_filters(TERRY_FILTERS);
    let explicit = format!("{plain}&country=USA&currency=USD");
    let only_country = format!("{plain}&country=USA");
    let only_currency = format!("{plain}&currency=USD");

    let base = canonical(&explicit);
    assert_eq!(canonical(&plain), base);
    assert_eq!(canonical(&only_country), base);
    assert_eq!(canonical(&only_currency), base);
}

#[test]
fn the_sort_does_not_change_the_form_as_the_rustdoc_says() {
    // The adapter's rustdoc leaves the sort out: it orders the pages but cannot change the
    // sailings of a complete read, since a read that cannot hold every page fails `incomplete`.
    let plain = with_filters(TERRY_FILTERS);
    let base = canonical(&plain);
    for sort in [
        "by:NIGHTS|order:DESC",
        "by:NIGHTS|order:ASC",
        "by:NIGHTS",
        "by:PRICE|order:ASC",
        "order:ASC|by:PRICE",
        "by:RECOMMENDED",
        "by%3ANIGHTS%7Corder%3ADESC",
    ] {
        assert_eq!(canonical(&format!("{plain}&sort={sort}")), base, "{sort}");
    }
}

#[test]
fn a_different_filter_value_gives_a_different_form() {
    let base = canonical(&with_filters("nights:7|visiting:CARI"));
    for filters in [
        "nights:8|visiting:CARI",
        "nights:7|visiting:ALAS",
        "nights:7|visiting:cari",
        "nights:7,9|visiting:CARI",
    ] {
        assert_ne!(canonical(&with_filters(filters)), base, "{filters}");
    }
}

#[test]
fn an_added_or_removed_filter_gives_a_different_form() {
    let base = canonical(&with_filters("nights:7|visiting:CARI"));
    for filters in [
        "nights:7",
        "visiting:CARI",
        "nights:7|visiting:CARI|startDate:2028-01-01~2028-01-31",
        "nights:7|visiting:CARI|ship:EC",
    ] {
        assert_ne!(canonical(&with_filters(filters)), base, "{filters}");
    }
}

#[test]
fn the_filters_in_another_order_give_a_different_form() {
    // Nothing shows Celebrity reads them as one search, so they are not merged.
    let base = canonical(&with_filters(
        "nights:7|visiting:CARI|startDate:2028-01-01~2028-01-31",
    ));
    for filters in [
        "visiting:CARI|nights:7|startDate:2028-01-01~2028-01-31",
        "startDate:2028-01-01~2028-01-31|nights:7|visiting:CARI",
        "nights:7|startDate:2028-01-01~2028-01-31|visiting:CARI",
    ] {
        assert_ne!(canonical(&with_filters(filters)), base, "{filters}");
    }
}

#[test]
fn two_searches_never_share_a_form_however_the_filters_end() {
    // The filters come last after a fixed prefix, so what they hold cannot read as the market.
    let forms: Vec<String> = [
        "nights:7",
        "nights:7|visiting:CARI",
        "nights:7|visiting:CARI%26currency=GBP",
        "nights:7|country:USA",
    ]
    .iter()
    .map(|filters| canonical(&with_filters(filters)))
    .collect();
    for (index, form) in forms.iter().enumerate() {
        for other in &forms[index + 1..] {
            assert_ne!(form, other);
        }
    }
}

/// Every URL the adapter refuses as not a search, taken from `src/search.rs`'s tests, and one with
/// a `sort` it cannot map.
const NOT_SEARCHES: [&str; 25] = [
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
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=bogus",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=by:NIGHTS|order:",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=order:DESC",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=by:NIGHTS|direction:DESC",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=by:NIGHTS&sort=by:PRICE",
    "not a url",
];

#[test]
fn every_url_read_refuses_is_refused_by_the_canonical_form_too() {
    for url in NOT_SEARCHES {
        assert!(
            matches!(
                CelebrityAdapter.read(url, &NeverFetch),
                Err(ReadError::NotASearch(_))
            ),
            "`read` refuses {url} as not a search, before any request"
        );
        match CelebrityAdapter.canonical_search(url) {
            Err(ReadError::NotASearch(sentence)) => assert!(
                sentence.chars().next().is_some_and(char::is_uppercase),
                "The sentence for {url} starts with a capital: {sentence:?}"
            ),
            other => panic!("Expected NotASearch for {url}, got {other:?}"),
        }
    }
}

#[test]
fn a_refusal_is_never_a_failed_read() {
    for url in NOT_SEARCHES {
        assert!(
            !matches!(
                CelebrityAdapter.canonical_search(url),
                Err(ReadError::Failed(_))
            ),
            "{url}"
        );
    }
}

#[test]
fn a_search_the_adapter_reads_has_a_canonical_form_in_every_spelling_it_accepts() {
    for url in [
        TERRY.to_owned(),
        with_filters("nights:7"),
        format!("{}&utm_source=x", with_filters("nights:7")),
        format!(
            "{}&sort=by:RECOMMENDED|order:DESC",
            with_filters("nights:7")
        ),
        format!("{}&country=USA&currency=USD", with_filters("nights:7")),
    ] {
        assert!(CelebrityAdapter.canonical_search(&url).is_ok(), "{url}");
    }
}
