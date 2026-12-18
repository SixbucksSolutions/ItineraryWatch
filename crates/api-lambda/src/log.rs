//! The request's log lines (E0.12-T02-S05, D252): what the binary writes for each request, made
//! here so that a test can hold their exact text. `Handled::log_lines` makes them.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **No text a caller chose MAY reach a line**: the method is one HTTP defines or `other`
//!   ([`method_name`]), the route is its pattern, never the raw path, and the only ids are a
//!   search's and, while acting, the admin's and the acted user's.

/// How a line is logged: the binary writes it at this level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// A request answered, a 401 among them.
    Info,
    /// A search the queue did not take.
    Warn,
    /// A request answered with a 5xx.
    Error,
}

/// One line of a request's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    /// Its level.
    pub level: Level,
    /// Its text.
    pub text: String,
}

impl LogLine {
    /// A line at `level` holding `text`.
    pub(crate) const fn new(level: Level, text: String) -> Self {
        Self { level, text }
    }
}

/// The method for the log line: one of the methods HTTP defines, or `other`, so that no text a
/// caller chose reaches the log.
#[must_use]
pub fn method_name(method: &str) -> &'static str {
    [
        "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "TRACE", "CONNECT",
    ]
    .into_iter()
    .find(|known| *known == method)
    .unwrap_or("other")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_method_is_one_http_defines_or_other() {
        assert_eq!(method_name("GET"), "GET");
        assert_eq!(method_name("PATCH"), "PATCH");
        for method in ["get", "Get", "GET ", "", "BREW", "someone@example.com"] {
            assert_eq!(method_name(method), "other", "{method:?}");
        }
    }
}
