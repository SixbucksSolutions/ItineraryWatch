//! The sentence a failure's `detail` ends with when the site answered with a redirect.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The sentence MUST name only the redirect target's scheme, host and path. Its query string and
//!   fragment MUST NOT be reported, since they could carry a token, and any user name or password
//!   in the URL MUST NOT be reported either.
//! - It MUST read a `Location` header as v0.1 did, through the WHATWG URL rules that the `url`
//!   crate implements, so that v0.1's and v0.2's records of the same redirect agree.

use url::Url;

/// The longest redirect target a `detail` names, in characters.
pub const MAX_LOCATION_CHARS: usize = 200;

/// A redirect's `Location` header and the URL of the request it answered, which it resolves
/// against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Redirect<'a> {
    /// The response's `Location` header, or `None` when it carried none.
    pub location: Option<&'a str>,
    /// The URL of the request the redirect answered.
    pub request_url: &'a str,
}

/// A sentence saying where a 3xx answer's `Location` header points, to end a failure's `detail`
/// with, or an empty string when the status is not 3xx or no redirect is given.
///
/// It names only the scheme, host and path, cut to [`MAX_LOCATION_CHARS`] characters with "…":
/// the query string and fragment are never reported, since they could carry a token, and neither
/// is any user name or password in the URL. When there was a query or a fragment, the sentence
/// says it was left out.
#[must_use]
pub fn redirect_sentence(status: Option<u16>, redirect: Option<Redirect<'_>>) -> String {
    let (Some(300..=399), Some(redirect)) = (status, redirect) else {
        return String::new();
    };
    let location = redirect
        .location
        .map_or("", |location| location.trim_matches(is_js_space));
    if location.is_empty() {
        return " It carried no Location header.".to_owned();
    }
    let Ok(target) = Url::parse(redirect.request_url).and_then(|base| base.join(location)) else {
        return " Its Location header is not a URL.".to_owned();
    };
    let host = target.host_str().unwrap_or_default();
    let port = target.port().map_or_default(|port| format!(":{port}"));
    let place = format!("{}://{host}{port}{}", target.scheme(), target.path());
    let cut = match place.char_indices().nth(MAX_LOCATION_CHARS) {
        Some((end, _)) => format!("{}…", &place[..end]),
        None => place,
    };
    let has_query = target.query().is_some_and(|query| !query.is_empty());
    let has_fragment = target
        .fragment()
        .is_some_and(|fragment| !fragment.is_empty());
    let dropped = if has_query || has_fragment {
        ", its query left out"
    } else {
        ""
    };
    format!(" Its Location header points to {cut}{dropped}.")
}

/// Whether JavaScript's `String.prototype.trim` strips `c`, as v0.1's `location.trim()` did.
///
/// It differs from [`char::is_whitespace`] in two characters: it strips U+FEFF, the byte order
/// mark, and keeps U+0085, the next-line control.
fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

#[cfg(test)]
mod tests {
    use super::{MAX_LOCATION_CHARS, Redirect, redirect_sentence};

    const REQUEST_URL: &str = "https://www.ncl.com/api/v2/vacations/search?limit=12";

    fn to(location: &str) -> Redirect<'_> {
        Redirect {
            location: Some(location),
            request_url: REQUEST_URL,
        }
    }

    #[test]
    fn says_nothing_when_the_status_is_not_3xx() {
        for status in [None, Some(200), Some(299), Some(400), Some(404), Some(500)] {
            assert_eq!(
                redirect_sentence(status, Some(to("https://www.ncl.com/x"))),
                ""
            );
        }
    }

    #[test]
    fn says_nothing_when_no_redirect_is_given() {
        assert_eq!(redirect_sentence(Some(301), None), "");
    }

    #[test]
    fn covers_every_3xx_status() {
        for status in [300, 301, 302, 303, 307, 308, 399] {
            assert_eq!(
                redirect_sentence(Some(status), Some(to("https://www.ncl.com/maintenance"))),
                " Its Location header points to https://www.ncl.com/maintenance.",
            );
        }
    }

    #[test]
    fn says_when_there_was_no_location_header() {
        let none = Redirect {
            location: None,
            request_url: REQUEST_URL,
        };
        assert_eq!(
            redirect_sentence(Some(301), Some(none)),
            " It carried no Location header."
        );
        assert_eq!(
            redirect_sentence(Some(301), Some(to("  "))),
            " It carried no Location header."
        );
    }

    #[test]
    fn says_when_the_location_is_not_a_url() {
        assert_eq!(
            redirect_sentence(Some(302), Some(to("http://[not-a-host"))),
            " Its Location header is not a URL.",
        );
        let bad_base = Redirect {
            location: Some("/vacations"),
            request_url: "not a url",
        };
        assert_eq!(
            redirect_sentence(Some(302), Some(bad_base)),
            " Its Location header is not a URL.",
        );
    }

    #[test]
    fn leaves_out_the_query() {
        assert_eq!(
            redirect_sentence(
                Some(301),
                Some(to(
                    "https://www.ncl.com/uk/en/api/v2/vacations/search?destinations=X"
                )),
            ),
            " Its Location header points to https://www.ncl.com/uk/en/api/v2/vacations/search, \
             its query left out.",
        );
    }

    #[test]
    fn leaves_out_a_fragment_alone() {
        assert_eq!(
            redirect_sentence(Some(302), Some(to("https://www.ncl.com/x#token"))),
            " Its Location header points to https://www.ncl.com/x, its query left out.",
        );
    }

    #[test]
    fn never_names_the_userinfo_query_or_fragment() {
        let sentence = redirect_sentence(
            Some(301),
            Some(to(
                "https://user:pass@www.ncl.com:8443/api/v2/vacations/search/?token=SECRET#frag",
            )),
        );
        assert_eq!(
            sentence,
            " Its Location header points to https://www.ncl.com:8443/api/v2/vacations/search/, \
             its query left out.",
        );
        for secret in ["SECRET", "frag", "user", "pass@"] {
            assert!(
                !sentence.contains(secret),
                "{secret} leaked into {sentence}"
            );
        }
    }

    #[test]
    fn resolves_a_relative_location_against_the_request() {
        assert_eq!(
            redirect_sentence(Some(308), Some(to("/vacations/search?x=1"))),
            " Its Location header points to https://www.ncl.com/vacations/search, \
             its query left out.",
        );
    }

    #[test]
    fn leaves_out_a_default_port() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("https://www.ncl.com:443/x"))),
            " Its Location header points to https://www.ncl.com/x.",
        );
    }

    #[test]
    fn trims_the_location_as_javascript_does() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("\u{feff}\u{a0} /x\t\n"))),
            " Its Location header points to https://www.ncl.com/x.",
        );
        assert_eq!(
            redirect_sentence(Some(301), Some(to("\u{feff}"))),
            " It carried no Location header."
        );
        assert_eq!(
            redirect_sentence(Some(301), Some(to("/x\u{85}"))),
            " Its Location header points to https://www.ncl.com/x%C2%85.",
        );
    }

    #[test]
    fn names_an_ipv6_host_and_its_port() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("https://[::1]:8443/x?y"))),
            " Its Location header points to https://[::1]:8443/x, its query left out.",
        );
        assert_eq!(
            redirect_sentence(Some(301), Some(to("https://[::1]:443/x"))),
            " Its Location header points to https://[::1]/x.",
        );
    }

    #[test]
    fn a_port_is_default_only_for_the_target_s_own_scheme() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("//other.example:80/p"))),
            " Its Location header points to https://other.example:80/p.",
        );
        assert_eq!(
            redirect_sentence(Some(301), Some(to("http://other.example:80/p"))),
            " Its Location header points to http://other.example/p.",
        );
    }

    #[test]
    fn an_empty_query_or_fragment_is_not_said_to_be_left_out() {
        for location in [
            "https://www.ncl.com/x?",
            "https://www.ncl.com/x#",
            "https://www.ncl.com/x?#",
        ] {
            assert_eq!(
                redirect_sentence(Some(301), Some(to(location))),
                " Its Location header points to https://www.ncl.com/x.",
            );
        }
    }

    #[test]
    fn a_query_or_fragment_alone_resolves_against_the_request() {
        for location in ["?only=query", "#fragment"] {
            assert_eq!(
                redirect_sentence(Some(301), Some(to(location))),
                " Its Location header points to https://www.ncl.com/api/v2/vacations/search, \
                 its query left out.",
            );
        }
    }

    #[test]
    fn names_an_international_host_and_path_in_ascii() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("https://bücher.example/straße"))),
            " Its Location header points to https://xn--bcher-kva.example/stra%C3%9Fe.",
        );
    }

    #[test]
    fn names_a_non_hierarchical_target_as_v0_1_did() {
        assert_eq!(
            redirect_sentence(Some(301), Some(to("mailto:someone@example.com"))),
            " Its Location header points to mailto://someone@example.com.",
        );
    }

    #[test]
    fn cuts_a_long_location() {
        let long = format!("/{}", "a".repeat(500));
        let sentence = redirect_sentence(Some(302), Some(to(&long)));
        let target = sentence
            .strip_prefix(" Its Location header points to ")
            .and_then(|rest| rest.strip_suffix('.'))
            .expect("A sentence that names the target");
        assert!(target.ends_with('…'));
        assert_eq!(target.chars().count(), MAX_LOCATION_CHARS + 1);
        assert!(target.starts_with("https://www.ncl.com/aaa"));
    }

    #[test]
    fn does_not_cut_a_location_of_exactly_the_limit() {
        let prefix = "https://www.ncl.com/";
        let path = "b".repeat(MAX_LOCATION_CHARS - prefix.len());
        let location = format!("{prefix}{path}");
        assert_eq!(
            redirect_sentence(Some(302), Some(to(&location))),
            format!(" Its Location header points to {location}."),
        );
    }
}
