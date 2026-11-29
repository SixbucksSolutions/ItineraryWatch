//! Akamai's own echo: one GET to `whatismyip.akamai.com/advanced?debug`, which answers with the
//! address Akamai saw, where it places it, and the headers it received.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The body is one line of HTML with `<br>` between fields (`docs/research/norwegian-301.md`).
//!   The first `Client-IP`, `Location` and `Network` are the client's; those after
//!   `Akamai Server IP` are the edge server's and MUST NOT be taken for the client's.
//! - With `?debug` the headers received follow the second `<hr>`, each as `Name: value`. A
//!   received `Cookie` MUST be printed by name only.

use crate::client::{self, BROWSER_USER_AGENT, Backend, Exchange};

/// The echo's URL.
const URL: &str = "https://whatismyip.akamai.com/advanced?debug";

/// What the echo said about the client.
#[derive(Debug, Default, PartialEq, Eq)]
struct Echo {
    client_ip: Option<String>,
    location: Option<String>,
    network: Option<String>,
    server_ip: Option<String>,
    server_location: Option<String>,
    headers: Vec<(String, String)>,
}

/// Makes the one request.
pub(crate) fn fetch(backend: Backend) -> Result<Exchange, String> {
    let request = client::client(backend)?
        .get(URL)
        .header("User-Agent", BROWSER_USER_AGENT)
        .header("Accept", "application/json, text/plain, */*")
        .header("Cache-Control", "no-cache");
    client::send(
        backend,
        request,
        format!("GET {URL}"),
        &["User-Agent", "Accept", "Cache-Control"],
    )
}

/// Prints what the echo said.
pub(crate) fn summarise(exchange: &Exchange) {
    let echo = parse(&String::from_utf8_lossy(&exchange.body));
    let shown = |value: &Option<String>| value.clone().unwrap_or_else(|| "Not given".to_owned());
    println!("Client-IP: {}", shown(&echo.client_ip));
    println!("Location: {}", shown(&echo.location));
    println!("Network: {}", shown(&echo.network));
    println!("Akamai Server IP: {}", shown(&echo.server_ip));
    println!("Akamai server location: {}", shown(&echo.server_location));
    println!("Headers Akamai received ({}):", echo.headers.len());
    for (name, value) in &echo.headers {
        if name.eq_ignore_ascii_case("cookie") {
            println!("  {name}: (value not printed)");
        } else {
            println!("  {name}: {value}");
        }
    }
}

/// Reads the echo's HTML.
fn parse(html: &str) -> Echo {
    let mut echo = Echo::default();
    let mut rules = 0;
    let mut after_server = false;
    for piece in segments(html) {
        if piece == "<hr>" {
            rules += 1;
            continue;
        }
        let Some((name, value)) = piece.split_once(':') else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim().to_owned());
        if rules >= 2 {
            echo.headers.push((name.to_owned(), value));
            continue;
        }
        match (name, after_server) {
            ("Client-IP", _) if echo.client_ip.is_none() => echo.client_ip = Some(value),
            ("Location", false) if echo.location.is_none() => echo.location = Some(value),
            ("Network", false) if echo.network.is_none() => echo.network = Some(value),
            ("Akamai Server IP", _) => {
                echo.server_ip = Some(value);
                after_server = true;
            }
            ("Location", true) if echo.server_location.is_none() => {
                echo.server_location = Some(value);
            }
            _ => {}
        }
    }
    echo
}

/// The text between the HTML's `<br>` breaks, with each `<hr>` as a piece of its own and every
/// other tag dropped.
fn segments(html: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        current.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close]
            .trim()
            .trim_end_matches('/')
            .trim();
        let tag = tag
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if tag == "br" || tag == "hr" || tag == "p" || tag == "/p" {
            push_piece(&mut pieces, &mut current);
            if tag == "hr" {
                pieces.push("<hr>".to_owned());
            }
        }
        rest = &rest[open + close + 1..];
    }
    current.push_str(rest);
    push_piece(&mut pieces, &mut current);
    pieces
}

fn push_piece(pieces: &mut Vec<String>, current: &mut String) {
    for line in current.lines() {
        let line = line.trim();
        if !line.is_empty() {
            pieces.push(line.to_owned());
        }
    }
    current.clear();
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn the_client_fields_are_not_confused_with_the_servers() {
        let html = "<html><body>Client-IP: 192.0.2.10<br>Location: COLUMBUS, OH, US<br>\
            Network: aws AS 16509<br><hr>Akamai Server IP: 198.51.100.7<br>\
            Location: CHICAGO, IL, US<br>Network: AS 20940<br><hr>Host: whatismyip.akamai.com<br>\
            User-Agent: Mozilla/5.0 (X)<br>Accept: */*<br></body></html>";
        let echo = parse(html);
        assert_eq!(echo.client_ip.as_deref(), Some("192.0.2.10"));
        assert_eq!(echo.location.as_deref(), Some("COLUMBUS, OH, US"));
        assert_eq!(echo.network.as_deref(), Some("aws AS 16509"));
        assert_eq!(echo.server_ip.as_deref(), Some("198.51.100.7"));
        assert_eq!(echo.server_location.as_deref(), Some("CHICAGO, IL, US"));
        assert_eq!(
            echo.headers,
            vec![
                ("Host".to_owned(), "whatismyip.akamai.com".to_owned()),
                ("User-Agent".to_owned(), "Mozilla/5.0 (X)".to_owned()),
                ("Accept".to_owned(), "*/*".to_owned()),
            ]
        );
    }
}
