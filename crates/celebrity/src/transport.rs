//! The real transport: one blocking reqwest request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The client MUST NOT follow a redirect, keep a cookie or use a proxy, and MUST give up after
//!   [`TIMEOUT`].
//! - It MUST make exactly one request for each call and MUST NOT retry it. reqwest retries a
//!   request that a server refuses at the protocol level, such as an HTTP/2 `REFUSED_STREAM`,
//!   unless told not to, so the client MUST be built with [`reqwest::retry::never`]
//!   (`docs/research/rust-http-client.md`).
//! - A [`FetchError`]'s text MUST NOT hold a secret: it is reqwest's error, which names the URL
//!   requested, and this crate's URLs carry none.

use std::time::Duration;

use reqwest::blocking::Client;

use crate::{Fetch, FetchError, HttpRequest, HttpResponse};

/// The window reqwest's blocking client gives to a request's headers, and then gives again, fresh,
/// to its body (`bytes()`): one request MAY take up to twice this before it is given up. The
/// checker's timeout in `infra/` is sized from that.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The real transport: reqwest 0.13.5 blocking, rustls with aws-lc-rs (`reqwest/rustls`),
/// `redirect::Policy::none()`, `retry(reqwest::retry::never())`, `no_proxy()`, a 15 s timeout,
/// no cookie store, gzip and brotli decompression. The body it returns is decompressed.
pub struct ReqwestFetch {
    /// The one client, built once.
    client: Client,
}

impl ReqwestFetch {
    /// Builds the client.
    ///
    /// # Errors
    ///
    /// A [`FetchError`] when the client cannot be built.
    pub fn new() -> Result<Self, FetchError> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(TIMEOUT)
            .no_proxy()
            .tls_backend_rustls()
            .build()
            .map_err(|error| FetchError(format!("The HTTP client could not be built: {error}")))?;
        Ok(Self { client })
    }
}

impl Fetch for ReqwestFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let request = reqwest::blocking::Request::try_from(request)
            .map_err(|error| FetchError(format!("The request could not be built: {error}")))?;
        let response = self
            .client
            .execute(request)
            .map_err(|error| FetchError(format!("The request failed: {error:#}")))?;
        let mut builder = http::Response::builder()
            .status(response.status())
            .version(response.version());
        if let Some(headers) = builder.headers_mut() {
            headers.extend(
                response
                    .headers()
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone())),
            );
        }
        let body = response
            .bytes()
            .map_err(|error| FetchError(format!("Reading the response body failed: {error:#}")))?;
        builder
            .body(body.to_vec())
            .map_err(|error| FetchError(format!("The response could not be kept: {error}")))
    }
}
