//! The web app's origin, and the URL of a sailing's history page under it (E0.8-T01-S03).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An origin MUST be an `https` origin**: the scheme `https` in lowercase, a host, an optional
//!   port, and nothing more. **The host MUST be a name: an IPv4 or IPv6 literal is refused.** It
//!   MUST NOT hold userinfo, a path other than one trailing `/`, a query or a fragment. A trailing
//!   `/` is dropped.
//! - **A sailing's page is `<origin>/sailings/<line>/<ship>/<date>`**: `<line>` the snake-case line,
//!   `<ship>` the ship's name as one path segment, and `<date>` `YYYY-MM-DD`. **Every byte of the
//!   ship's UTF-8 name but RFC 3986's unreserved characters (`A-Z a-z 0-9 - . _ ~`) MUST be written
//!   as `%` and two uppercase hexadecimal digits**, so a space is `%20`.

use std::fmt;

use report::CruiseLine;
use sailing::SailingKey;

/// Why a text is not an `https` origin. **It holds nothing of the text.**
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebOriginError {
    /// The text is empty.
    Empty,
    /// The text does not start with `https://`.
    NotHttps,
    /// The text holds userinfo (an `@`).
    Userinfo,
    /// The text holds a path other than one trailing `/`, a query or a fragment.
    PathQueryOrFragment,
    /// The host is empty, is not a dotted name of letters, digits and hyphens, or is an IP literal.
    Host,
    /// The port is empty, not whole digits, or beyond 65535.
    Port,
}

impl fmt::Display for WebOriginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "It is empty",
            Self::NotHttps => "It does not start with `https://`",
            Self::Userinfo => "It holds userinfo",
            Self::PathQueryOrFragment => "It holds a path, a query or a fragment",
            Self::Host => "Its host is empty, is not a name or is an IP address",
            Self::Port => "Its port is not a number from 1 to 65535",
        })
    }
}

impl std::error::Error for WebOriginError {}

/// The web app's `https` origin, checked: `https://<host>` and, when given, `:<port>`, with no
/// trailing `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebOrigin(String);

impl WebOrigin {
    /// The origin in `text`, with one trailing `/` dropped.
    ///
    /// # Errors
    ///
    /// A [`WebOriginError`] when `text` is not an `https` origin, as the module's documentation
    /// lists. **It does not hold `text`.**
    pub fn parse(text: &str) -> Result<Self, WebOriginError> {
        if text.is_empty() {
            return Err(WebOriginError::Empty);
        }
        let rest = text
            .strip_prefix("https://")
            .ok_or(WebOriginError::NotHttps)?;
        let authority = rest.strip_suffix('/').unwrap_or(rest);
        if authority.contains('@') {
            return Err(WebOriginError::Userinfo);
        }
        if authority.contains(['/', '?', '#']) {
            return Err(WebOriginError::PathQueryOrFragment);
        }
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        if !is_host(host) {
            return Err(WebOriginError::Host);
        }
        if let Some(port) = port {
            let digits = !port.is_empty()
                && port.len() <= 5
                && port.bytes().all(|byte| byte.is_ascii_digit());
            if !digits
                || port
                    .parse::<u32>()
                    .map_or(true, |port| !(1..=65_535).contains(&port))
            {
                return Err(WebOriginError::Port);
            }
        }
        Ok(Self(format!("https://{authority}")))
    }

    /// The origin, such as `https://example.com`, with no trailing `/`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The URL of the history page of the sailing `key` of `line`.
    #[must_use]
    pub fn sailing_url(&self, line: CruiseLine, key: &SailingKey) -> String {
        format!(
            "{}/sailings/{}/{}/{}",
            self.0,
            line_segment(line),
            encode_segment(&key.ship),
            key.departure
        )
    }
}

/// Whether `host` is a dotted name: labels of ASCII letters, digits and hyphens, none empty and
/// none starting or ending with a hyphen, **and the last not all digits**, which refuses an IPv4
/// literal such as `127.0.0.1` (an IPv6 literal's brackets and colons are refused already).
fn is_host(host: &str) -> bool {
    !host.is_empty()
        && !host
            .rsplit('.')
            .next()
            .is_some_and(|last| last.bytes().all(|byte| byte.is_ascii_digit()))
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// The line as a path segment: its snake-case name, as the API's routes write it.
const fn line_segment(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "celebrity",
        CruiseLine::Norwegian => "norwegian",
    }
}

/// The uppercase hexadecimal digits.
const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// `text` as one path segment: every UTF-8 byte but RFC 3986's unreserved characters as `%` and
/// two uppercase hexadecimal digits.
fn encode_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use report::CruiseLine;

    use super::line_segment;

    #[test]
    fn a_lines_segment_is_its_serde_name() {
        // A new line makes `line_segment` refuse to compile until it is here too.
        for line in [CruiseLine::Celebrity, CruiseLine::Norwegian] {
            match line {
                CruiseLine::Celebrity | CruiseLine::Norwegian => {}
            }
            assert_eq!(
                serde_json::to_value(line).expect("A line is JSON"),
                serde_json::Value::String(line_segment(line).to_owned())
            );
        }
    }
}
