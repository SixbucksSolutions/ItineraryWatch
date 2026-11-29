# The Rust workspace

RFC 2119 keywords; the capitals are load-bearing.

**ItineraryWatch's backend is written in Rust (D35) and runs on AWS Lambda (D34)**, on the
`provided.al2023` runtime on arm64. This Cargo workspace holds its crates.

| Crate | What it holds |
|---|---|
| `celebrity` | The Celebrity reader (E0.2-T03-S01): a Celebrity search URL in, one POST of its `cruiseSearch` GraphQL query out (D24), and the answer read into a `report::ProbeReport` or a failure with its reason (D9), with the market checked on every sailing (D33). `examples/read_once.rs` reads one search with one real request, and MUST NOT be run in a loop |
| `http-check` | A binary of one-request checks of the Rust HTTP client (D35, E0.2-T02-S02): a TLS fingerprint echo, Akamai's echo, and one search per cruise line, each on a chosen TLS backend. Its record, with the client chosen and why: [`docs/research/rust-http-client.md`](../docs/research/rust-http-client.md) |
| `norwegian` | Norwegian's reader (E0.2-T03-S02): a `/vacations` search URL in, its search API request out, and the response read into a report, with the market (D33) and the filters' echo checked and at most 3 sailings calls for departure dates (D23). `examples/read_once.rs` reads one search live |
| `report` | The report every probe returns, ported from v0.1's `report.ts` (removed with v0.1's Worker in E0.2-T02-S03) with its JSON wire format unchanged |

## The toolchain

- **The toolchain is pinned exactly in `rust-toolchain.toml`**, to Rust 1.100.1 with `rustfmt`,
  `clippy` and the `aarch64-unknown-linux-gnu` target. `rustup toolchain install`, run in this
  folder, installs it.
- **`cargo-lambda` 1.9.2 builds for Lambda.** It is on PyPI as `cargo-lambda`, which brings the Zig
  linker it cross-compiles with: `uv tool install cargo-lambda==1.9.2`.

## The checks

**Each of these MUST pass, run from this folder, before a pull request that changes Rust is
merged**; CI runs them on each pull request (`.github/workflows/rust.yml`).

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo lambda build --release --arm64 --locked
```

- **Clippy's `pedantic` group is an error**, as are its default lints (D35). **A lint MAY be
  allowed only in `[workspace.lints]` in `Cargo.toml` with a one-line comment giving its reason, or
  in one place with an `#[expect]` whose comment names the lint and the reason** (D30).
- **Every crate MUST take the workspace's lints**, with `[lints] workspace = true`.
- **`cargo lambda build` packages `http-check`**, the workspace's only binary, as
  `target/lambda/http-check/bootstrap`. It is a check run by hand, not a Lambda function: it has no
  Lambda handler, and MUST NOT be deployed.

## `http-check`

**Each command makes exactly one request**, with no retry and no redirect followed, and prints its
status, the headers worth reading and a summary. **It MUST NOT be run in a loop**, and a request to
a cruise line MUST stay as gentle as the epic's rules say. Cookies are printed by name only, and a
header's value only when it is on the allowlist in `http-check/src/output.rs`.

```sh
cargo run --release -p http-check -- tls-echo      # GET https://tls.peet.ws/api/all
cargo run --release -p http-check -- akamai-echo   # GET https://whatismyip.akamai.com/advanced?debug
cargo run --release -p http-check -- celebrity     # Celebrity's cruiseSearch POST, Brand: C
cargo run --release -p http-check -- norwegian     # Norwegian's search GET, Cookie: ak_country=USA
```

- **`--body-out <path>` also writes the decompressed body to a file.** A body MUST NOT be committed
  unless it is checked for personal data and secrets first.
- **The TLS backend is a cargo feature.** `rustls` is the default: reqwest's rustls with its
  aws-lc-rs crypto provider, which cross-compiles for Lambda. `native-tls` links the system's
  OpenSSL, needs its headers (`libssl-dev` and `pkg-config` on Ubuntu), and MUST stay
  non-default, since OpenSSL does not cross-compile in CI's Lambda build. CI checks only the
  default build.

```sh
cargo run --release -p http-check --no-default-features --features native-tls -- tls-echo
```

- **With both features built in, `--tls rustls` or `--tls native-tls` picks one**; `backends`
  lists those built in and makes no request.
