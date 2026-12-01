//! A user's `/vacations` search URL, checked, and the requests built from it.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A search URL MUST be `https://www.ncl.com/vacations` with `destinations`, `dates` and
//!   `durations`, and MAY have `sort`. Any other scheme, host, port, path or parameter, a user name
//!   or password, an empty or repeated parameter, or a duration other than [`DURATIONS`], is
//!   refused, so that the reader never reads a broader or other search than the user's. An
//!   unknown parameter MAY be one of the site's other filters, so it MUST be refused, by name, and
//!   MUST NOT be dropped.
//! - The one exception is a tracking parameter in [`TRACKING_PARAMETERS`], which a browser, an ad
//!   or a mail tool adds to a link a user pastes. It MUST be ignored, whatever its value or how
//!   often it is given, and MUST NOT be sent.
//! - The search request MUST carry the four parameters over as given, then add
//!   `filterConfig=search-filters-configuration`, `limit=24` and `offset=0` (D24).
//! - Every request MUST carry exactly [`HEADERS`]: the `Cookie` states the market (D33), and no
//!   other cookie is sent.
//! - A search's canonical form MUST be built from the same [`Search::parse`] as the request, so
//!   that it refuses exactly the URLs the request refuses (E0.5-T01-S02).
//!   [`canonical_search`](crate::canonical_search) says what it holds.

use url::Url;

use crate::{HttpRequest, SearchUrlError};

/// The host every search URL and every request is on.
const HOST: &str = "www.ncl.com";

/// The path of a search URL a user would use on Norwegian's site.
const SEARCH_PATH: &str = "/vacations";

/// The search API the site's own app calls (D24, docs/research/norwegian-search.md).
const SEARCH_API: &str = "https://www.ncl.com/api/v2/vacations/search";

/// The sailings API the site's "View Dates" grid calls, one itinerary at a time (D23).
const SAILINGS_API: &str = "https://www.ncl.com/api/vacations/sailings/";

/// The events API the site's itinerary drawer calls, one itinerary and package at a time: a
/// sailing's days (D89, docs/research/norwegian-days.md). It takes no query.
const EVENTS_API: &str = "https://www.ncl.com/api/vacations/events/";

/// The duration buckets the site offers, labelled in days (D24).
pub(crate) const DURATIONS: [&str; 4] = ["1-4", "5-8", "9-14", "15"];

/// How many itineraries the search request asks for.
///
/// D24 records the site's own app asking 12 at a time. This reader asks 24, which v0.1's recorded
/// request used and which got all 13 itineraries of Terry's search, so that one request reads the
/// search whole. A search with more itineraries than this is reported `incomplete`, never paged.
pub(crate) const LIMIT: u32 = 24;

/// The desktop Chrome 142 `User-Agent` v0.1's probes sent (D24), as `http-check` sends it.
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

/// The headers on every request the reader makes, and no others.
pub(crate) const HEADERS: [(&str, &str); 4] = [
    ("user-agent", BROWSER_USER_AGENT),
    ("accept", "application/json, text/plain, */*"),
    // The market the search is for, stated as the site's own cookie states it (D33).
    ("cookie", "ak_country=USA"),
    ("cache-control", "no-cache"),
];

/// The query parameters that track a visit and never change a search, which a search URL MAY carry
/// and the reader ignores. A name matches an entry ending in `*` when it starts with what comes
/// before the `*`, and any other entry when it is that entry; both ignore ASCII case.
///
/// They are the tags that analytics, ad and mail tools add to a link, such as Google's `utm_*`,
/// `gclid` and `_gl`, Meta's `fbclid`, Microsoft's `msclkid` and Mailchimp's `mc_cid`. A name
/// MUST be added here only when it is such a tag, never to let one of the site's filters through.
pub(crate) const TRACKING_PARAMETERS: [&str; 21] = [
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
];

/// Whether `name` is a tracking parameter in [`TRACKING_PARAMETERS`].
fn is_tracking(name: &str) -> bool {
    TRACKING_PARAMETERS
        .iter()
        .any(|entry| match entry.strip_suffix('*') {
            Some(prefix) => name
                .get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix)),
            None => name.eq_ignore_ascii_case(entry),
        })
}

/// The prefix of every canonical form, which is this line's alone ([`Search::canonical`]).
pub(crate) const CANONICAL_PREFIX: &str = "norwegian:";

/// The filters the search URL carries, in the order the request carries them. The response echoes
/// each one's selection (docs/research/norwegian-search.md).
pub(crate) const FILTERS: [&str; 4] = ["destinations", "dates", "durations", "sort"];

/// A search URL that this reader can read: its parameters' values, decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Search {
    /// The values of `destinations`, `dates`, `durations` and `sort`, in [`FILTERS`]'s order;
    /// `sort` is `None` when the URL has none.
    values: [Option<String>; 4],
}

impl Search {
    /// Checks `search_url` and reads its parameters.
    pub(crate) fn parse(search_url: &str) -> Result<Self, SearchUrlError> {
        let url = Url::parse(search_url)
            .map_err(|_| SearchUrlError::new("The search URL is not a URL."))?;
        if url.scheme() != "https" {
            return Err(SearchUrlError::new(format!(
                "The search URL is {}, not https.",
                url.scheme()
            )));
        }
        if url.host_str() != Some(HOST) || url.port().is_some() {
            return Err(SearchUrlError::new(
                "The search URL is not on www.ncl.com, Norwegian's site.",
            ));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(SearchUrlError::new(
                "The search URL has a user name or password.",
            ));
        }
        if url.path() != SEARCH_PATH {
            return Err(SearchUrlError::new(
                "The search URL's path is not /vacations, Norwegian's US search.",
            ));
        }
        let mut values: [Option<String>; 4] = Default::default();
        for (name, value) in url.query_pairs() {
            if is_tracking(&name) {
                continue;
            }
            let Some(index) = FILTERS.iter().position(|filter| *filter == name) else {
                return Err(SearchUrlError::new(format!(
                    "The search URL's parameter `{name}` is not one this reader can carry over, \
                     and reading the search without it could read a broader search than the URL's."
                )));
            };
            if value.is_empty() {
                return Err(SearchUrlError::new(format!(
                    "The search URL's `{name}` is empty."
                )));
            }
            if values[index].replace(value.into_owned()).is_some() {
                return Err(SearchUrlError::new(format!(
                    "The search URL gives `{name}` more than once."
                )));
            }
        }
        for (index, name) in FILTERS.iter().enumerate().take(3) {
            if values[index].is_none() {
                return Err(SearchUrlError::new(format!(
                    "The search URL has no `{name}`."
                )));
            }
        }
        let search = Self { values };
        for duration in search.requested("durations").unwrap_or_default() {
            if !DURATIONS.contains(&duration) {
                return Err(SearchUrlError::new(format!(
                    "The search URL's duration `{duration}` is not one of 1-4, 5-8, 9-14 and 15."
                )));
            }
        }
        Ok(search)
    }

    /// The value the URL gives `filter`, decoded, or `None` when it gives none.
    fn value(&self, filter: &str) -> Option<&str> {
        let index = FILTERS.iter().position(|name| *name == filter)?;
        self.values[index].as_deref()
    }

    /// The values the URL asks of `filter`, split at its commas as the site's app joins them, or
    /// `None` when the URL does not give `filter`.
    pub(crate) fn requested(&self, filter: &str) -> Option<Vec<&str>> {
        self.value(filter)
            .map(|value| value.split(',').collect::<Vec<_>>())
    }

    /// The search's canonical form, as [`canonical_search`](crate::canonical_search) describes
    /// it: [`CANONICAL_PREFIX`], then `destinations`, `dates` and `durations` in that order, each
    /// value as the URL gives it, decoded, then encoded as the request encodes it. `sort` is left
    /// out.
    pub(crate) fn canonical(&self) -> String {
        let mut canonical = String::from(CANONICAL_PREFIX);
        for (index, (name, value)) in FILTERS.iter().zip(&self.values).take(3).enumerate() {
            if index > 0 {
                canonical.push('&');
            }
            canonical.push_str(name);
            canonical.push('=');
            canonical.push_str(&encode(value.as_deref().unwrap_or_default()));
        }
        canonical
    }

    /// The search request's URL.
    pub(crate) fn request_url(&self) -> String {
        let mut url = format!("{SEARCH_API}?");
        for (name, value) in FILTERS.iter().zip(&self.values) {
            if let Some(value) = value {
                url.push_str(name);
                url.push('=');
                url.push_str(&encode(value));
                url.push('&');
            }
        }
        url.push_str("filterConfig=search-filters-configuration&limit=");
        url.push_str(&LIMIT.to_string());
        url.push_str("&offset=0");
        url
    }

    /// The search request, unsent.
    pub(crate) fn request(&self) -> Result<HttpRequest, SearchUrlError> {
        get(&self.request_url())
            .map_err(|_| SearchUrlError::new("The search request could not be built."))
    }

    /// The sailings request for one itinerary of the search's results, with the search's `dates`.
    pub(crate) fn sailings_request(&self, itinerary_code: &str) -> Result<HttpRequest, String> {
        let dates = self.value("dates").unwrap_or_default();
        let url = format!(
            "{SAILINGS_API}{}?dates={}",
            encode(itinerary_code),
            encode(dates)
        );
        get(&url).map_err(|_| url)
    }
}

/// The events request for one itinerary's package, with no query (D89). The adapter MUST check
/// that both values are non-empty ASCII alphanumeric before it calls this; each is still encoded.
pub(crate) fn events_request(
    itinerary_code: &str,
    package_id: &str,
) -> Result<HttpRequest, String> {
    let url = format!(
        "{EVENTS_API}{}/package/{}",
        encode(itinerary_code),
        encode(package_id)
    );
    get(&url).map_err(|_| url)
}

/// A GET of `url` with [`HEADERS`] and an empty body.
fn get(url: &str) -> Result<HttpRequest, http::Error> {
    let mut builder = http::Request::get(url);
    for (name, value) in HEADERS {
        builder = builder.header(name, value);
    }
    builder.body(Vec::new())
}

/// The digits of a percent-encoded byte.
const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// `value` percent-encoded for a query or a path segment, keeping RFC 3986's unreserved
/// characters and the comma, which the site's own URLs use between a filter's values.
fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b',') {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::{Search, encode, is_tracking};

    const TERRY: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

    #[test]
    fn terrys_search_carries_over_as_given() {
        let search = Search::parse(TERRY).unwrap();
        assert_eq!(
            search.request_url(),
            "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0"
        );
        assert_eq!(search.requested("durations"), Some(vec!["15", "9-14"]));
    }

    #[test]
    fn the_parameters_go_in_the_sites_order_and_an_encoded_comma_reads_the_same() {
        let search = Search::parse(
            "https://www.ncl.com/vacations?durations=15%2C9-14&dates=Jan-2028&destinations=CARIBBEAN",
        )
        .unwrap();
        assert_eq!(
            search.request_url(),
            "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&filterConfig=search-filters-configuration&limit=24&offset=0"
        );
        assert_eq!(search.requested("sort"), None);
    }

    /// Terry's search's canonical form (E0.5-T01-S02).
    const TERRY_CANONICAL: &str =
        "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

    #[test]
    fn terrys_search_has_its_canonical_form() {
        assert_eq!(Search::parse(TERRY).unwrap().canonical(), TERRY_CANONICAL);
    }

    #[test]
    fn what_does_not_decide_the_search_is_left_out_of_its_canonical_form() {
        for url in [
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14",
            "https://www.ncl.com/vacations?sort=price_asc&durations=15%2C9-14&dates=Jan-2028&destinations=CARIBBEAN",
            "HTTPS://WWW.NCL.COM:443/vacations?utm_source=mail&destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&gclid=x&gclid=y#top",
            "https://www.ncl.com/vacations?%64estinations=CARIBBEAN&&dates=Jan-2028&durations=15,9-14",
        ] {
            assert_eq!(
                Search::parse(url).unwrap().canonical(),
                TERRY_CANONICAL,
                "{url}"
            );
        }
    }

    #[test]
    fn a_canonical_forms_values_are_kept_as_given_and_encoded_as_the_request_encodes_them() {
        let canonical = |url: &str| Search::parse(url).unwrap().canonical();
        assert_eq!(
            canonical(
                "https://www.ncl.com/vacations?destinations=caribbean&dates=Jan-2028&durations=9-14,15"
            ),
            "norwegian:destinations=caribbean&dates=Jan-2028&durations=9-14,15"
        );
        assert_eq!(
            canonical(
                "https://www.ncl.com/vacations?destinations=A+B%2FC%26d%3D%C3%A9&dates=Jan-2028&durations=15"
            ),
            "norwegian:destinations=A%20B%2FC%26d%3D%C3%A9&dates=Jan-2028&durations=15"
        );
    }

    #[test]
    fn a_sailings_request_carries_the_searchs_dates() {
        let search = Search::parse(TERRY).unwrap();
        let request = search
            .sailings_request("GEM9MIANPICBRORJWILFMHMIA")
            .unwrap();
        assert_eq!(
            request.uri().to_string(),
            "https://www.ncl.com/api/vacations/sailings/GEM9MIANPICBRORJWILFMHMIA?dates=Jan-2028"
        );
        assert_eq!(request.headers()["cookie"], "ak_country=USA");
    }

    #[test]
    fn other_urls_are_refused() {
        for url in [
            "not a url",
            "http://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://www.ncl.com:8443/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://user@www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://www.ncl.com/uk/en/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://www.ncl.com/vacations/?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
            "https://www.ncl.com/vacations?dates=Jan-2028&durations=15",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&durations=15",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=10-14",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=&durations=15",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&dates=Feb-2028&durations=15",
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&ships=GEM",
        ] {
            let error = Search::parse(url).unwrap_err();
            let text = error.to_string();
            assert!(text.starts_with(char::is_uppercase), "{url}: {text}");
            assert!(text.ends_with('.'), "{url}: {text}");
        }
    }

    #[test]
    fn tracking_parameters_are_matched_by_name_or_prefix() {
        for name in [
            "utm_source",
            "UTM_Campaign",
            "utm_",
            "gclid",
            "fbclid",
            "msclkid",
            "_ga",
            "_gl",
        ] {
            assert!(is_tracking(name), "{name}");
        }
        for name in ["utm", "ships", "gclid2", "xgclid", "ga", "sort", "é"] {
            assert!(!is_tracking(name), "{name}");
        }
    }

    #[test]
    fn encoding_keeps_unreserved_characters_and_commas() {
        assert_eq!(encode("Jan-2028,Feb-2028"), "Jan-2028,Feb-2028");
        assert_eq!(encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
    }
}
