//! The one HTTP client every command uses, and the one request it makes.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The client MUST NOT follow a redirect, keep cookies or use a proxy, and MUST give up after
//!   [`TIMEOUT`].
//! - [`send`] MUST make exactly one request and MUST NOT retry it. reqwest retries a request that
//!   a server refuses at the protocol level, such as an HTTP/2 `REFUSED_STREAM`, unless told not
//!   to, so the client MUST be built with [`reqwest::retry::never`].

use std::time::{Duration, Instant, SystemTime};

use reqwest::blocking::{Client, RequestBuilder};
use reqwest::header::HeaderMap;
use reqwest::{StatusCode, Version};

/// How long the one request MAY take, headers and body, before the run gives up.
const TIMEOUT: Duration = Duration::from_secs(15);

/// The desktop Chrome 142 `User-Agent` v0.1's probes sent to both lines (D24).
pub(crate) const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

/// A TLS backend built into this binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// Rustls, with reqwest's default crypto provider, aws-lc-rs.
    #[cfg(feature = "rustls")]
    Rustls,
    /// The system's TLS library through `native-tls`: OpenSSL on Linux.
    #[cfg(feature = "native-tls")]
    NativeTls,
}

impl Backend {
    /// Every backend built in, rustls first.
    const ALL: &[Backend] = &[
        #[cfg(feature = "rustls")]
        Backend::Rustls,
        #[cfg(feature = "native-tls")]
        Backend::NativeTls,
    ];

    /// The backend `--tls` names, or the first built in when it names none.
    pub(crate) fn parse(name: Option<&str>) -> Result<Self, String> {
        let Some(name) = name else {
            return Ok(Self::ALL[0]);
        };
        Self::ALL
            .iter()
            .copied()
            .find(|backend| backend.name() == name)
            .ok_or_else(|| {
                format!(
                    "TLS backend {name} is not built in; built in: {}",
                    Self::built_in().join(", ")
                )
            })
    }

    /// The names of the backends built in.
    pub(crate) fn built_in() -> Vec<&'static str> {
        Self::ALL.iter().map(|backend| backend.name()).collect()
    }

    /// The backend's name, as `--tls` takes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "rustls")]
            Backend::Rustls => "rustls",
            #[cfg(feature = "native-tls")]
            Backend::NativeTls => "native-tls",
        }
    }
}

/// One request and its response, with the body decompressed.
pub(crate) struct Exchange {
    /// The backend the request was made with.
    pub(crate) backend: Backend,
    /// The method and URL requested.
    pub(crate) request: String,
    /// The names of the headers the request set, beyond those reqwest adds itself.
    pub(crate) request_headers: Vec<String>,
    /// When the request was sent.
    pub(crate) sent: SystemTime,
    /// How long the request took, headers and body.
    pub(crate) elapsed: Duration,
    /// The response's status.
    pub(crate) status: StatusCode,
    /// The HTTP version the response came over.
    pub(crate) version: Version,
    /// The response's headers.
    pub(crate) headers: HeaderMap,
    /// The response's body, decompressed.
    pub(crate) body: Vec<u8>,
}

/// The client every command uses, on the given backend.
pub(crate) fn client(backend: Backend) -> Result<Client, String> {
    let builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(TIMEOUT)
        .no_proxy();
    let builder = match backend {
        #[cfg(feature = "rustls")]
        Backend::Rustls => builder.tls_backend_rustls(),
        #[cfg(feature = "native-tls")]
        Backend::NativeTls => builder.tls_backend_native(),
    };
    builder
        .build()
        .map_err(|error| format!("Could not build the client: {error}"))
}

/// Sends the one request, once, and reads its whole response.
pub(crate) fn send(
    backend: Backend,
    request: RequestBuilder,
    described: String,
    request_headers: &[&str],
) -> Result<Exchange, String> {
    let sent = SystemTime::now();
    let started = Instant::now();
    let response = request
        .send()
        .map_err(|error| format!("The request failed: {error:#}"))?;
    let status = response.status();
    let version = response.version();
    let headers = response.headers().clone();
    let body = response
        .bytes()
        .map_err(|error| format!("Reading the body failed: {error:#}"))?
        .to_vec();
    Ok(Exchange {
        backend,
        request: described,
        request_headers: request_headers
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
        sent,
        elapsed: started.elapsed(),
        status,
        version,
        headers,
        body,
    })
}
