//! The web app's origin, and the URL of a sailing's history page under it (E0.8-T01-S03,
//! E0.8-T06-S01).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An origin MUST be an `https` origin**: the scheme `https` in lowercase, a host, an optional
//!   port, and nothing more. **The host MUST be a name: an IPv4 or IPv6 literal is refused.** It
//!   MUST NOT hold userinfo, a path other than one trailing `/`, a query or a fragment. A trailing
//!   `/` is dropped.
//! - **A sailing's page is `<origin>/sailings/<id>`** (E0.8-T06-S01, D140), `<id>` the sailing's
//!   `UUIDv4` in lowercase with hyphens, as the data table's id item names it. **The id MUST be one
//!   read from the store, never made up** (D141, 4). D124's encoding of a ship's name in a path no
//!   longer applies: no path holds a ship's name (D140, 6).

use std::fmt;

use history::Uuid;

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

    /// The URL of the page of the sailing whose id is `id`: `<origin>/sailings/<id>`, the id a
    /// `UUIDv4` in lowercase with hyphens (E0.8-T06-S01, D140).
    #[must_use]
    pub fn sailing_url(&self, id: Uuid) -> String {
        format!("{}/sailings/{}", self.0, id.hyphenated())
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
