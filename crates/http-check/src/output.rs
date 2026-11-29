//! How a response is printed.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A header's value MUST be printed only when its name is on [`VALUE_ALLOWLIST`] or names
//!   Akamai; every other header is printed by name only.
//! - A cookie MUST be printed by name only, never its value or attributes.
//! - A `Location` MUST be printed by its scheme, host and path only, through the `report` crate.

use reqwest::header::{HeaderMap, LOCATION, SET_COOKIE};

use crate::client::Exchange;
use crate::utc;

/// The response headers whose values are printed: none carries a secret or a visitor's data.
const VALUE_ALLOWLIST: &[&str] = &[
    "age",
    "cache-control",
    "cf-cache-status",
    "content-encoding",
    "content-length",
    "content-type",
    "date",
    "expires",
    "server",
    "server-timing",
    "vary",
    "via",
    "x-cache",
    "x-envoy-upstream-service-time",
    "x-nclh-country",
];

/// Prints the request and the response's status, version, size and headers.
pub(crate) fn print_exchange(exchange: &Exchange) {
    println!("Backend: {}", exchange.backend.name());
    println!("Request: {}", exchange.request);
    println!(
        "Request headers set: {}",
        exchange.request_headers.join(", ")
    );
    println!("Sent (UTC): {}", utc::iso8601(exchange.sent));
    println!("Elapsed: {} ms", exchange.elapsed.as_millis());
    println!("Status: {}", exchange.status);
    println!("HTTP version: {:?}", exchange.version);
    println!("Body: {} bytes, decompressed", exchange.body.len());
    let url = exchange.request.split_once(' ').map_or("", |(_, url)| url);
    let location = exchange
        .headers
        .get(LOCATION)
        .and_then(|value| value.to_str().ok());
    let sentence = report::redirect_sentence(
        Some(exchange.status.as_u16()),
        Some(report::Redirect {
            location,
            request_url: url,
        }),
    );
    if !sentence.is_empty() {
        println!("Redirect: {sentence}");
    }
    for line in header_lines(&exchange.headers) {
        println!("{line}");
    }
}

/// The lines that print a response's headers: allowed values, then cookie names, then the names
/// of the rest.
fn header_lines(headers: &HeaderMap) -> Vec<String> {
    let mut lines = Vec::new();
    let mut others = Vec::new();
    for name in headers.keys() {
        let name = name.as_str();
        if name == SET_COOKIE.as_str() || name == LOCATION.as_str() {
            continue;
        }
        if VALUE_ALLOWLIST.contains(&name) || name.contains("akamai") {
            for value in headers.get_all(name) {
                lines.push(format!(
                    "Header {name}: {}",
                    String::from_utf8_lossy(value.as_bytes())
                ));
            }
        } else {
            others.push(name.to_owned());
        }
    }
    let cookies = cookie_names(headers);
    lines.push(format!(
        "Set-Cookie names: {}",
        if cookies.is_empty() {
            "None".to_owned()
        } else {
            cookies.join(", ")
        }
    ));
    lines.push(format!(
        "Other header names: {}",
        if others.is_empty() {
            "None".to_owned()
        } else {
            others.join(", ")
        }
    ));
    lines
}

/// The names of the cookies a response sets, in order, without their values.
pub(crate) fn cookie_names(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| {
            let text = String::from_utf8_lossy(value.as_bytes());
            let name = text.split_once('=').map_or("", |(name, _)| name).trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

/// The text cut to `max` characters, with "…" when it was cut.
pub(crate) fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use reqwest::header::{HeaderMap, HeaderValue};

    use super::{header_lines, shorten};

    #[test]
    fn cookie_values_and_unlisted_values_are_never_printed() {
        let mut headers = HeaderMap::new();
        headers.append(
            "set-cookie",
            HeaderValue::from_static("ak_bmsc=SECRET1; Path=/"),
        );
        headers.append("set-cookie", HeaderValue::from_static("bm_sv=SECRET2"));
        headers.append("x-session-token", HeaderValue::from_static("SECRET3"));
        headers.append("server", HeaderValue::from_static("AkamaiGHost"));
        headers.append("akamai-grn", HeaderValue::from_static("0.1234"));
        let text = header_lines(&headers).join("\n");
        assert!(!text.contains("SECRET"), "{text}");
        assert!(text.contains("Set-Cookie names: ak_bmsc, bm_sv"), "{text}");
        assert!(text.contains("Header server: AkamaiGHost"), "{text}");
        assert!(text.contains("Header akamai-grn: 0.1234"), "{text}");
        assert!(
            text.contains("Other header names: x-session-token"),
            "{text}"
        );
    }

    #[test]
    fn shorten_cuts_long_text_only() {
        assert_eq!(shorten("abc", 3), "abc");
        assert_eq!(shorten("abcd", 3), "abc…");
    }
}
