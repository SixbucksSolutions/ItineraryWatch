//! The real transport: one request through reqwest's blocking client.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The client MUST NOT follow a redirect, keep cookies or use a proxy, and MUST give up after
//!   [`TIMEOUT`]. reqwest keeps no cookie unless its `cookies` feature is on, and it is off.
//! - A request MUST be made exactly once. reqwest retries a request that a server refuses at the
//!   protocol level, such as an HTTP/2 `REFUSED_STREAM`, unless told not to, so the client MUST be
//!   built with [`reqwest::retry::never`].

use std::error::Error;
use std::time::Duration;

use reqwest::blocking::Client;

use crate::{Fetch, FetchError, HttpRequest, HttpResponse};

/// The window reqwest's blocking client gives to a request's headers, and then gives again, fresh,
/// to its body (`bytes()`): one request MAY take up to twice this before it is given up. The
/// probe's timeout in `infra/` is sized from that.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The real transport, for v0.2's reader through this crate's [`Fetch`] and for the adapter through
/// [`sailing::Fetch`]: reqwest 0.13.5 blocking, rustls with aws-lc-rs (`reqwest/rustls`),
/// `redirect::Policy::none()`, `retry(reqwest::retry::never())`, `no_proxy()`, a 15 s timeout, no
/// cookie store, and gzip and brotli decompression. The body it returns is decompressed.
pub struct ReqwestFetch {
    /// The one client every request goes through.
    client: Client,
}

impl ReqwestFetch {
    /// Builds the client.
    ///
    /// # Errors
    ///
    /// A `FetchError` when the client cannot be built.
    pub fn new() -> Result<Self, FetchError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(TIMEOUT)
            .no_proxy()
            .tls_backend_rustls()
            .gzip(true)
            .brotli(true)
            .build()
            .map_err(|error| {
                FetchError(format!("The client could not be built: {}", chain(&error)))
            })?;
        Ok(Self { client })
    }
}

impl Fetch for ReqwestFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let request = reqwest::blocking::Request::try_from(request).map_err(|error| {
            FetchError(format!("The request could not be made: {}", chain(&error)))
        })?;
        let response = self
            .client
            .execute(request)
            .map_err(|error| FetchError(format!("The request failed: {}", chain(&error))))?;
        let mut builder = http::Response::builder()
            .status(response.status())
            .version(response.version());
        if let Some(headers) = builder.headers_mut() {
            headers.clone_from(response.headers());
        }
        let body = response
            .bytes()
            .map_err(|error| FetchError(format!("Reading the body failed: {}", chain(&error))))?;
        builder
            .body(body.to_vec())
            .map_err(|error| FetchError(format!("The response could not be kept: {error}")))
    }
}

/// The same one request, for the adapter: [`sailing::Fetch`]'s request and response are this
/// crate's own types, the `http` crate's, and only the error type differs.
impl sailing::Fetch for ReqwestFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, sailing::FetchError> {
        Fetch::fetch(self, request).map_err(|FetchError(text)| sailing::FetchError(text))
    }
}

/// An error and its sources, joined by colons, as `{:#}` would print them.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::ReqwestFetch;

    #[test]
    fn the_client_builds() {
        assert!(ReqwestFetch::new().is_ok());
    }
}
