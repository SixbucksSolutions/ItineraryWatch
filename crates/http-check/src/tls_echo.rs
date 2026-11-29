//! The TLS fingerprint echo: one GET to `tls.peet.ws`, which answers with the fingerprints of the
//! TLS and HTTP/2 handshakes it received.

use serde_json::Value;

use crate::client::{self, BROWSER_USER_AGENT, Backend, Exchange};

/// The echo's URL.
const URL: &str = "https://tls.peet.ws/api/all";

/// The fields printed from the echo's JSON, as JSON pointers with a label each.
const FIELDS: &[(&str, &str)] = &[
    ("HTTP version", "/http_version"),
    ("User-Agent received", "/user_agent"),
    ("Client IP", "/ip"),
    ("TLS version (record)", "/tls/tls_version_record"),
    ("TLS version (negotiated)", "/tls/tls_version_negotiated"),
    ("JA3", "/tls/ja3"),
    ("JA3 hash", "/tls/ja3_hash"),
    ("JA4", "/tls/ja4"),
    ("JA4_r", "/tls/ja4_r"),
    ("PeetPrint hash", "/tls/peetprint_hash"),
    ("Akamai HTTP/2 fingerprint", "/http2/akamai_fingerprint"),
    (
        "Akamai HTTP/2 fingerprint hash",
        "/http2/akamai_fingerprint_hash",
    ),
];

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

/// Prints the fingerprints the echo reported.
pub(crate) fn summarise(exchange: &Exchange) {
    match serde_json::from_slice::<Value>(&exchange.body) {
        Ok(echo) => {
            for line in summary(&echo) {
                println!("{line}");
            }
        }
        Err(error) => println!("The echo's body is not JSON: {error}"),
    }
}

fn summary(echo: &Value) -> Vec<String> {
    let mut lines: Vec<String> = FIELDS
        .iter()
        .map(|(label, pointer)| format!("{label}: {}", text(echo.pointer(pointer))))
        .collect();
    for (label, pointer) in [
        ("Ciphers offered", "/tls/ciphers"),
        ("Extensions", "/tls/extensions"),
    ] {
        let names: Vec<String> = echo
            .pointer(pointer)
            .and_then(Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .map(|item| match item {
                        Value::String(name) => name.clone(),
                        other => text(other.get("name")),
                    })
                    .collect()
            });
        lines.push(format!("{label} ({}): {}", names.len(), names.join(", ")));
    }
    lines
}

fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "Not given".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::summary;

    #[test]
    fn the_fingerprints_are_read_from_the_echo() {
        let echo = json!({
            "http_version": "h2",
            "tls": {
                "ja3_hash": "abc",
                "ja4": "t13d1516h2_x_y",
                "ciphers": ["TLS_AES_128_GCM_SHA256", "TLS_AES_256_GCM_SHA384"],
                "extensions": [{"name": "server_name (0)"}, {"name": "supported_versions (43)"}]
            },
            "http2": {"akamai_fingerprint": "1:65536|0|0|m,a,s,p"}
        });
        let lines = summary(&echo);
        assert!(lines.contains(&"HTTP version: h2".to_owned()));
        assert!(lines.contains(&"JA3 hash: abc".to_owned()));
        assert!(lines.contains(&"JA4_r: Not given".to_owned()));
        assert!(lines.contains(&"Akamai HTTP/2 fingerprint: 1:65536|0|0|m,a,s,p".to_owned()));
        assert!(lines.contains(
            &"Ciphers offered (2): TLS_AES_128_GCM_SHA256, TLS_AES_256_GCM_SHA384".to_owned()
        ));
        assert!(
            lines.contains(&"Extensions (2): server_name (0), supported_versions (43)".to_owned())
        );
    }
}
