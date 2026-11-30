# The Rust HTTP client check

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.2-T02-S02 researcher's check on 2026-11-29, from ItineraryWatch's agentspace host
(AWS us-east-2, linux/arm64, Ubuntu 26.04.1 LTS), written up by the record writer from the
researcher's notes and the printed output of each request. The builds and checks ran from 4:26pm to
4:40pm EST (21:26 to 21:40 UTC), and the six requests between 4:33pm and 4:34pm EST (21:33:53Z to
21:34:41Z). The host's zone was EST. The code is commit `75d0429` on branch
`claude/e0.2-t02-s02-rust-http-client`, not pushed when the check ran. The story is E0.2-T02-S02 in
[the v0.2 epic](../epics/v0.2.md), the check D35 requires, bound by the clean room in
[AGENTS.md](../../AGENTS.md).

**Versions.** Rust and cargo 1.100.1; reqwest 0.13.5 (pinned `=0.13.5`, the latest on crates.io at
4:26pm EST); hyper 1.13.0, h2 0.4.21, tokio 1.54.1; rustls 0.23.46 through hyper-rustls 0.27.10,
with the **aws-lc-rs 1.19.0** crypto provider over aws-lc-sys 0.47.0; native-tls 0.2.18 over
openssl 0.10.82, linked to **OpenSSL 3.5.5** (27 Jan 2026, Ubuntu's `libssl3t64` `3.5.5-1ubuntu3.7`
on arm64); cargo-lambda 1.9.2.

**Marking.** **Observed** means the researcher saw it in this run, in a response, in a command's
output or in the repository. **Inferred** means reasoned from what was observed, and may be wrong.
**Not observed** means this check did not see it. No cookie value, token or secret is recorded
here, and the captured bodies are not in the repository. The host's own public address is written
"this host's AWS address".

## The short answer

- **The client chosen is reqwest 0.13.5 with rustls and the aws-lc-rs crypto provider.** Both lines'
  requests were made with it, and it is the binary's default feature.
- **It builds for Lambda arm64 with no OpenSSL (observed).** `cargo lambda build --release --arm64
  --locked` produced `target/lambda/http-check/bootstrap` (4.6 MB, ELF aarch64), linked against
  glibc only: `ldd` finds no `libssl` or `libcrypto`. It built with the Zig 0.18 development build
  on the host's `PATH`. The researcher's second build, meant to use cargo-lambda's own ziglang
  0.17.1 (CI's pin), probably still found that Zig through a second copy on `PATH` (inferred: with
  no `zig` on `PATH` and no ziglang reachable, cargo-lambda refuses to build, as the reviewer saw).
  The reviewer's rebuild at 4:51pm EST used 0.17.1, with no `zig` on `PATH` and ziglang reached
  through the cargo-lambda environment's `python3`, as CI's is, and passed (observed). native-tls
  needs OpenSSL's headers and libraries for the target, which CI's x86_64 to arm64 build lacks
  (the task's premise, **not tried** here).
- **Neither line refused it (observed).** Celebrity answered 200 and Norwegian answered 200, each
  to one request from rustls (requests 5 and 6 below).
- **Neither backend looks like a browser (inferred).** Neither sends GREASE values, and both differ
  from Chrome's TLS and HTTP/2 fingerprints. Neither is disguised either: each is a stock library's
  own handshake. A Chrome `User-Agent` over a non-Chrome handshake is detectable by anyone who
  compares them (inferred), and both lines answered it anyway today.
- **The lines' own answer decided it.** Since rustls was not refused, the easier build wins.
  native-tls stays available as a non-default feature, the fallback if a line starts refusing
  rustls's fingerprint. Nothing in this run shows that it would fare better.
- **One finding is open: Celebrity's market was not confirmed** (below). Norwegian's was.

## The binary: `crates/http-check`

- **It is a binary crate** in the Rust workspace at `crates/`, taking the workspace's lints and its
  `publish = false`. It depends on `report` (for its redirect sentence), `reqwest` and `serde_json`
  (observed).
- **Its features:** `default = ["rustls"]`, `rustls = ["reqwest/rustls"]` and `native-tls =
  ["reqwest/native-tls"]`. With neither, a `compile_error!` says to pick one. With both built in,
  `--tls rustls` or `--tls native-tls` picks one at run time. Builds and tests pass in all three
  combinations (observed).
- **The reqwest crate is built with `default-features = false`** and the features `blocking`,
  `brotli`, `charset`, `gzip` and `http2`, plus the one TLS feature the crate adds (observed).
- **How to run it,** from `crates/`:

  ```sh
  cargo run --release -p http-check -- tls-echo      # GET https://tls.peet.ws/api/all
  cargo run --release -p http-check -- akamai-echo   # GET whatismyip.akamai.com/advanced?debug
  cargo run --release -p http-check -- celebrity     # POST Celebrity's cruiseSearch, Brand: C
  cargo run --release -p http-check -- norwegian     # GET Norwegian's search API
  cargo run --release -p http-check -- backends      # Lists the backends built in; no request
  cargo run --release -p http-check --no-default-features --features native-tls -- tls-echo
  ```

  `--body-out <path>` also writes the decompressed body to a file. The bodies of this check went to
  the session's scratchpad, not the repository.
- **Each command makes exactly one request** (observed in the source and in the six runs): a
  blocking client that follows **no redirect**, keeps **no cookies**, uses **no proxy**, gives up
  after 15 seconds, and makes **no retry** of its own. A redirect is reported by its status and by
  the scheme, host and path of its `Location`, never its query string.
- **`reqwest` 0.13 retries a request refused at the protocol level** unless told not to, such as one
  an HTTP/2 server refuses with `REFUSED_STREAM` before processing it (observed in reqwest's
  source, in review). The six runs were made before the client was told; the reviewer added
  `retry(reqwest::retry::never())` afterwards. Such a retry was possible in the runs, and nothing
  in their output suggests one (inferred).
- **It prints** the backend, the request line, the names of the headers it set, the send time (UTC),
  the elapsed time, the status, the HTTP version and the decompressed body size. It prints the
  values only of allowlisted headers and of every header whose name contains `akamai`, the names
  only of `Set-Cookie` cookies and of all other headers, and then a summary for the command.
- **The headers sent** (observed in each run's output, and for the echoes in the echoed frames):
  - **Both echoes:** v0.1's desktop Chrome 142 `User-Agent`, `Accept: application/json,
    text/plain, */*` and `Cache-Control: no-cache`, plus reqwest's `Accept-Encoding: gzip,br`.
  - **Celebrity:** the same `User-Agent`, `Accept: application/json`, `Content-Type:
    application/json`, `Brand: C` and `Cache-Control: no-cache`, plus `Accept-Encoding: gzip,br`.
  - **Norwegian:** the same `User-Agent`, `Accept: application/json, text/plain, */*`, `Cookie:
    ak_country=USA` (D33, the market cookie Norwegian's plain probe sends) and `Cache-Control:
    no-cache`, plus `Accept-Encoding: gzip,br`.
  - **No `X-Forwarded-For` or other address header was sent** (observed): Akamai's echo lists the
    four headers it received, and none is an address.
- **Celebrity's request body** is v0.1's query with the variables `{"filters":
  "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI", "pagination": {"count": 24,
  "skip": 0}}` (observed in the source). It sends no sort, country or currency.
- **Norwegian's request** is `GET https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN
  &dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration
  &limit=12&offset=0`, the URL the task gave.
- **The checks all passed from `crates/`** (observed, 4:32pm to 4:40pm EST): `cargo fmt --all
  --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` (11 tests in
  `http-check`) and `cargo lambda build --release --arm64 --locked`. Clippy also passes with
  `--features native-tls` and with `--no-default-features --features native-tls`. No lint was
  allowed: two pedantic findings (`map_unwrap_or`, `duration_suboptimal_units`) were fixed in the
  code.
- **`cargo lambda build` prints a warning**, `linker stderr: ignoring deprecated linker optimization
  setting "1"`, from the Zig linker, and exits 0 (observed). It is not under `-D warnings`.
- **The build packages `http-check` as a check, not a function.** It has no Lambda handler and
  MUST NOT be deployed, as `crates/README.md` says.
- **No AWS credential was used or present** in any command's environment: each ran with
  `AWS_EC2_METADATA_DISABLED=true` and the `AWS_*` key variables unset (observed).
- **The host is arm64 itself** (observed), so its `cargo lambda build --arm64` is a native build.
  CI's is a cross build from x86_64 (observed in `.github/workflows/rust.yml`), which this host did
  not exercise.

## The fingerprints

**The echo is `tls.peet.ws/api/all`**, a public TLS fingerprint echo (`server: TrackMe.peet.ws`),
asked once per backend (requests 1 and 3). Everything below is observed in its JSON unless marked.

| Field | `rustls` (aws-lc-rs) | `native-tls` (OpenSSL 3.5.5) |
| --- | --- | --- |
| TLS version, record / negotiated | 771 / 772 (TLS 1.3 negotiated) | 771 / 772 (the same) |
| ALPN offered | `h2`, `http/1.1` | `h2`, `http/1.1` |
| HTTP version used | `h2` | `h2` |
| JA3 hash | `2a27bd1dd724ed1798c8b2e093116690` | `8ecf4858a704c8936042f20a8bedee04` |
| JA4 | `t13d1011h2_61a7ad8aa9b6_0d308c48d2a3` | `t13d3013h2_1d37bd780c83_ecd0401ec68b` |
| PeetPrint hash | `41fe721652dcd7bc50e47997669c2c28` | `c4ad9f4638f6216ce60aa712b2e9ecb1` |
| HTTP/2 (Akamai form) | `2:0;4:2097152;5:16384;6:16384\|5177345\|0\|m,s,a,p` | The same |
| HTTP/2 hash | `9b5dcd077a77c5e324b91d8cc306fd5a` | The same |
| Ciphers offered | 10: 3 TLS 1.3, 6 ECDHE AEAD, `TLS_EMPTY_RENEGOTIATION_INFO` | 30: 3 TLS 1.3, ECDHE and DHE AEAD and CBC, plain RSA |
| Extensions | 11 | 13, including `encrypt_then_mac` and `compress_certificate` (zlib, zstd) |
| Supported groups | X25519, P-256, P-384, X25519MLKEM768 | X25519MLKEM768, X25519, P-256, X448, P-384, P-521, ffdhe2048, ffdhe3072 |
| Key shares sent | X25519 only | X25519MLKEM768 and X25519 |
| GREASE values | None | None |
| `User-Agent` received | The v0.1 Chrome 142 string | The same |

**JA3, in full.** Each is one line; it is broken here after the commas between its five fields.

```text
rustls:
771,
4866-4865-4867-49196-49195-52393-49200-49199-52392-255,
5-11-45-13-23-16-0-10-35-51-43,
29-23-24-4588,
0

native-tls:
771,
4866-4867-4865-49196-49200-159-52393-52392-52394-49195-49199-158-49188-49192-107-49187-49191-103-49162-49172-57-49161-49171-51-157-156-61-60-53-47,
65281-0-11-10-35-16-22-23-13-43-45-51-27,
4588-29-23-30-24-25-256-257,
0-1-2
```

- **The negotiated cipher was not observed.** The echo reports what the client offered, not what it
  chose, and reqwest does not expose it. With TLS 1.3 negotiated, it is one of the three TLS 1.3
  suites (inferred).
- **The HTTP/2 layer is identical on both backends** (observed): it is hyper's and h2's, not the TLS
  library's. SETTINGS `ENABLE_PUSH = 0`, `INITIAL_WINDOW_SIZE = 2097152`, `MAX_FRAME_SIZE = 16384`
  and `MAX_HEADER_LIST_SIZE = 16384`; WINDOW_UPDATE `5177345`; pseudo-header order `:method,
  :scheme, :authority, :path`; lower-case headers in the order the code set them, then
  `accept-encoding: gzip,br`. Choosing the TLS library changes only the TLS part of the fingerprint.
- **Neither fingerprint is a browser's (inferred).** For comparison only, from the researcher's
  general knowledge and **not observed in this run**: Chrome's JA4 is of the form `t13d1516h2_...`,
  and its Akamai HTTP/2 fingerprint is `1:65536;2:0;4:6291456;6:262144|15663105|0|m,a,s,p`.
- **What each is (inferred).** rustls's is the fingerprint of a Rust client using rustls. OpenSSL's
  is the generic OpenSSL 3.x client fingerprint that curl, Python and most Linux tools built on
  OpenSSL share, going by its 30-suite list with DHE and plain RSA, `encrypt_then_mac`,
  `compress_certificate` and its long signature list. Which of the two is more common on the
  internet was not measured (not observed).
- **Both offer post-quantum key exchange** (X25519MLKEM768, observed). OpenSSL 3.5 sends its key
  share first, and rustls only lists the group.
- **The TCP SYN** the echo saw was the same on both: window 62727, TTL 55, MSS 1400, window scale
  10 (observed). It is the host's Linux stack, not the TLS library's (inferred).

## Akamai's echo, per backend

**The echo is `whatismyip.akamai.com/advanced?debug`** (requests 2 and 4), Akamai's own view of the
request. It answered over HTTP/1.1 on both backends, although h2 was offered, so its listing says
nothing about the HTTP/2 fingerprint; `tls.peet.ws` is the only source for that here (observed).
Everything below was the same for both backends, except Akamai's own server address, which differed
between the two requests (observed).

| Field | `rustls` | `native-tls` |
| --- | --- | --- |
| Status, HTTP version | 200, HTTP/1.1 | 200, HTTP/1.1 |
| Client address | This host's AWS address | The same |
| Location | `COLUMBUS, OH, US` | The same |
| Network | `aws AS 16509` | The same |
| Akamai server | `CHICAGO, IL, US`, `AS 20940` | The same |
| Headers Akamai received | `User-Agent` (Chrome 142), `Accept: application/json, text/plain, */*`, `Accept-Encoding: gzip,br`, `Cache-Control: no-cache` | The same |
| Its own notes | "Your Browser does NOT accept/send back Cookies"; "Your Browser does NOT send Referer information" | The same |
| `Set-Cookie` names | `Edge_Cookie` | The same |
| Response header names | `content-type: text/html`, `content-length: 708`, `cache-control: max-age=0, no-cache, no-store`, `pragma`, `connection`, `expires`, `date` | The same |

- **Akamai placed the host in Columbus, Ohio, on AWS's network** (observed), the same place
  [`norwegian-301.md`](norwegian-301.md) recorded the host in earlier on 2026-11-29.
- **No `X-Forwarded-For`, `Via` or other forwarded header reached Akamai** (observed): the list is
  the four headers above. Its debug listing shows neither `Host` nor `Connection`; whether it omits
  them by design was not settled (not observed).
- **The parse in `http-check/src/akamai.rs` matched the body's layout** that `norwegian-301.md`
  describes: client fields first, the server's after `Akamai Server IP`, and the headers after the
  second `<hr>` (observed, against both bodies).

## The requests made

**Six requests, each made once by hand, with no retry, no repeat and no redirect.** Four went to
echoes and one to each line, as the epic's story row budgets. No fallback request was needed, so
none was made: the check's rules allowed a native-tls request to a cruise line only after a refusal
of rustls, and there was none.

| # | Time (EST) | Time (UTC) | Backend | Request | Result | Elapsed |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 4:33pm | 2026-11-29T21:33:53Z | `rustls` | GET `https://tls.peet.ws/api/all` | 200, h2 | 252 ms |
| 2 | 4:34pm | 2026-11-29T21:34:06Z | `rustls` | GET `https://whatismyip.akamai.com/advanced?debug` | 200, HTTP/1.1 | 107 ms |
| 3 | 4:34pm | 2026-11-29T21:34:16Z | `native-tls` | GET `https://tls.peet.ws/api/all` | 200, h2 | 199 ms |
| 4 | 4:34pm | 2026-11-29T21:34:23Z | `native-tls` | GET `https://whatismyip.akamai.com/advanced?debug` | 200, HTTP/1.1 | 60 ms |
| 5 | 4:34pm | 2026-11-29T21:34:34Z | `rustls` | POST Celebrity `cruiseSearch` | 200, h2 | 383 ms |
| 6 | 4:34pm | 2026-11-29T21:34:41Z | `rustls` | GET Norwegian's search API | 200, h2 | 149 ms |

## Celebrity's answer (request 5)

`POST https://www.celebritycruises.com/cruises/graph`, 4:34pm EST (21:34:34Z), rustls. All observed
unless marked.

- **Status:** 200 OK over HTTP/2, in 383 ms. No redirect.
- **Headers:** `server: istio-envoy`; `content-type: application/json; charset=utf-8`;
  `x-envoy-upstream-service-time: 48`; `cache-control: public, max-age=900`; `server-timing`
  entries `cdn-cache; desc=MISS`, `edge; dur=87`, `origin; dur=86`, a `traceparent` and `ak_p`;
  and `akamai-grn`. Other header names: `access-control-expose-headers`, `x-powered-by`,
  `access-control-allow-origin`, `rdm-cache-tag`, `etag`, `x-frame-options` and
  `strict-transport-security`.
- **Cache:** a MISS, with `max-age=900`. So an answer served from cache MAY be up to 15 minutes old
  (inferred).
- **Cookie names only:** `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz`. `_abck` and
  `bm_sz` are Akamai Bot Manager's cookies (inferred from their names): the bot defence is on this
  path, and it let the request through.
- **Size:** 1079 bytes decompressed. The compressed size is not known, since reqwest removes
  `content-length` and `content-encoding` when it decompresses (inferred; neither header appeared).
- **Counts:** `total` 6, 6 cruises returned, no GraphQL errors. Celebrity Ascent (`AT`) has 3 and
  Celebrity Eclipse (`EC`) has 3. Every ship code is Celebrity's, so `Brand: C` took effect.
- **The results:**

  | Ship | Itinerary code | Nights | Starts | Title |
  | --- | --- | --- | --- | --- |
  | `EC` | `EC09D138` | 9 | 2028-01-29 | Best of Southern Caribbean |
  | `EC` | `EC12D058` | 12 | 2028-01-05 | Ultimate Southern Caribbean |
  | `EC` | `EC12D059` | 12 | 2028-01-17 | Ultimate Southern Caribbean |
  | `AT` | `AT10D099` | 10 | 2028-01-14 | Ultimate Southern Caribbean |
  | `AT` | `AT11D098` | 11 | 2028-01-24 | Best of Southern Caribbean |
  | `AT` | `AT11C026` | 11 | 2028-01-03 | Panama Canal & Southern Caribbean |

- **They are the same six cruises, in the same order, as v0.1's recorded response** of
  2026-11-29T16:01:01Z (observed, by the researcher's comparison).
- **Market and currency: the response states none** (observed). See the market check below.

## Norwegian's answer (request 6)

`GET` of the search API above, 4:34pm EST (21:34:41Z), rustls. All observed unless marked.

- **Status:** 200 OK over HTTP/2, in 149 ms. No redirect.
- **Headers:** `server: istio-envoy`; `content-type: application/json`;
  `x-envoy-upstream-service-time: 157`; **`x-nclh-country: us`**; `server-timing` entries
  `cdn-cache; desc=HIT`, `edge; dur=8` and `ak_p`; and `akamai-grn`. Other header names:
  `referrer-policy`, `x-frame-options`, `x-xss-protection`, `x-content-type-options`,
  `x-permitted-cross-domain-policies`, `tracing-context`, `content-security-policy`,
  `strict-transport-security`, `reporting-endpoints`, `access-control-max-age`,
  `access-control-allow-credentials`, `access-control-allow-headers`,
  `access-control-allow-methods`, `access-control-allow-origin`, `link` and `x-nclh-language`.
- **Cache: a HIT, although the request sent `Cache-Control: no-cache`.** So Akamai's edge does not
  honour a client's `no-cache` on this path, and the request may never have reached Norwegian's
  origin (both inferred). `x-envoy-upstream-service-time: 157` is still present, probably stored
  with the cached object (inferred). Bot Manager's cookies were still set, so the edge's bot
  checks ran on it (inferred).
- **Cookie names only:** `ak_location`, `Ncl_region`, `AkaUTrackingID`, `AkaSTrackingID`, `ak_long`,
  `ak_lat`, `akaas_www_ncl_com_as`, `_abck`, `bm_sz`. `ak_location`, `ak_lat`, `ak_long` and
  `Ncl_region` are the edge's geolocation, and `_abck` and `bm_sz` are Bot Manager's (inferred
  from their names). Values were never printed.
- **Size:** 119,416 bytes decompressed; the compressed size is not known, as for Celebrity.
- **Counts:** `total` 13, `itineraries.length` 12, `limit` 12, `offset` 0. The read is incomplete
  by design: 12 of 13, since `limit=12`, as v0.1 found. The filters echo the search: destinations
  `CARIBBEAN`, dates `Jan-2028`, durations `15` and `9-14`, sort `duration_desc`.
- **The first six itineraries:**

  | Ship | Code | Days |
  | --- | --- | --- |
  | Norwegian Pearl | `PEARL12PHLPHISLUBGIANUSJUPOPPHL` | 12 |
  | Norwegian Pearl | `PEARL12PHLPHIBGISLUANUSJUPOPPHL` | 12 |
  | Norwegian Dawn | `DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX` | 12 |
  | Norwegian Bliss | `BLISS12NYCPOPSJUPHIBASTOVSTTNYC` | 12 |
  | Norwegian Bliss | `BLISS12NYCPOPSJUTOVSTTBASPHINYC` | 12 |
  | Norwegian Pearl | `PEARL11PHLANUSLUPHISJUPOPPHL` | 11 |

  The other six: Norwegian Bliss `BLISS11NYCPOPSJUBASTOVSTTNYC` (11), Norwegian Dawn
  `DAWN10JAXFPONPISAMPOPTOVSJUJAX` and `DAWN10JAXFPOPOPSAMSTTTOVSJUJAX` (10), Norwegian Joy
  `JOY10MIAORJWILCBRFMHGECMIA` (10), Norwegian Jewel `JEWEL10MIANPICBRORJWILFMHGECMIA` (10) and
  Norwegian Gem `GEM9MIANPICBRORJWILFMHMIA` (9).
- **Market and currency: US in USD** (observed). `x-nclh-country` is `us`, and every itinerary's
  `currencyCode` is `USD`.

## The market check (D9, D33)

**D33 makes a result from another market than the search's a failed read in the checker (D9), and
the epic's rule says a read MUST check the market.** This check asked, for each line, whether the
answer shows the US market in US dollars.

| Line | Market shown by the answer | Confirmed |
| --- | --- | --- |
| Norwegian | `x-nclh-country: us`, and `USD` on every itinerary (observed) | Yes: US in USD |
| Celebrity | None: the response states no market or currency (observed) | **No** |

- **Celebrity's market is not confirmed, and this check could not confirm it.** v0.1's query asks
  for no price, currency or market field, and the request sends no `country` or `currency`
  (observed in the source), so the response has nothing that names a market.
- **The same six cruises as v0.1's recorded response do not help** (inferred): that response came
  from the same query, so it states no market either.
- **That the host egressed from Columbus, Ohio, on AWS's network** (observed, Akamai's echo) makes a
  US default plausible (inferred), but D33 records that Norwegian placed a Worker's requests in its
  UK market, so an edge's choice cannot be assumed, and nothing here shows what Celebrity's edge
  went by.
- **Finding: E0.2-T03-S01's reader MUST state or check the market for Celebrity.** D33 lets a
  request state the market by whatever the line's own site uses, a path, a query parameter, a
  header or a cookie. The search URL carries `country=USA&currency=USD`. Which of those Celebrity's
  GraphQL request takes, and which field of a response shows the market, were **not observed** in
  this check, and the reader's story has to find them.

## What it means for T03's readers

- **A reader MAY use reqwest with rustls and aws-lc-rs** and expect to build it for Lambda arm64
  as `http-check` does (observed for the build on this host). CI's cross build is the test of that
  (not observed).
- **The headers that got through are the readers' starting point:** Celebrity with `Brand: C` and
  v0.1's `User-Agent`, Norwegian with `Cookie: ak_country=USA` and the same `User-Agent`, and no
  address header on either (observed). The check ran with no redirect followed, no retry and no
  cookie kept.
- **`http-check` is a binary crate** (observed), so its client code is not a library the readers
  can depend on. Whether to extract it is T03's call.
- **Norwegian's market is checkable from the answer** (`x-nclh-country` and `currencyCode`).
  Celebrity's is not yet (above).
- **Caching changes what a read means (inferred).** Celebrity's results MAY be up to 15 minutes old
  when served from cache. Norwegian's edge served a HIT to a request that asked for `no-cache`.
- **Response sizes are small enough to read whole:** 1079 bytes for Celebrity's and 119,416 bytes
  for Norwegian's 12 itineraries, decompressed (observed).
- **One answer from each line is all this shows.** Each line answered 200 to a single request today.
  Whether a series of requests, such as Norwegian's sailings calls (D23), is also let through was
  not observed.

## What is not settled

- **Celebrity's market and currency** (above).
- **Whether either line would refuse native-tls.** Not observed: the check's rules allowed a
  native-tls request to a line only after a refusal, and there was none.
- **Whether Akamai scores the mismatch between a Chrome `User-Agent` and a non-Chrome handshake.**
  Not observed. Both lines answered 200 today, Bot Manager's scoring is not visible, and a score
  can change without notice.
- **Whether "ordinary" in D35 means more than a stock library's own handshake.** The researcher read
  D35's "ordinary TLS fingerprint" as met by either backend, since each is a stock library with no
  impersonation (inferred). Neither is a browser's, and D33 forbids pretending to be one beyond the
  `User-Agent`. Whether a Chrome `User-Agent` over this handshake is acceptable stays Terry's open
  decision (D33).
- **The negotiated cipher.** The echo does not report it and reqwest does not expose it.
- **CI's x86_64 to arm64 cross build of aws-lc-sys.** Not run here, since the host is arm64. The
  native build with CI's ziglang 0.17.1 passed, and so did the reverse cross build, arm64 to
  x86_64 with `cargo lambda build --x86-64` (observed, by the reviewer at 4:51pm EST). aws-lc-sys
  0.47 picks its `cc` builder for `aarch64-unknown-linux-gnu`, with pregenerated bindings, and
  needs NASM only for Windows on x86, so neither CMake nor NASM is needed (observed in its build
  script). It is likely to pass in CI with no change (inferred). CI on the pull request is the test.
- **Whether native-tls cross-builds for Lambda.** Not tried, on the task's premise that it does
  not in CI.
- **How rustls-platform-verifier finds the root certificates on `provided.al2023`.** It is version
  0.7.1, which on Linux reads the system roots through rustls-native-certs 0.8.5 (observed in
  `Cargo.lock`). This run verified against Ubuntu's `/etc/ssl/certs` (inferred); Lambda's runtime
  was not tested.
- **How the lines answer a request from Lambda.** The check ran from an EC2 host in us-east-2, and
  a Lambda function's egress address differs from it (inferred). Not observed from Lambda.
- **Whether Akamai's debug listing omits `Host` and `Connection` by design.**
- **Which backend is more common on the internet.** Not measured.
- **Compressed response sizes.** reqwest strips the encoding headers on decompression.
