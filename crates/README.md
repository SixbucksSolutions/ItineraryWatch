# The Rust workspace

RFC 2119 keywords; the capitals are load-bearing.

**ItineraryWatch's backend is written in Rust (D35) and runs on AWS Lambda (D34)**, on the
`provided.al2023` runtime on arm64. This Cargo workspace holds its crates.

| Crate | What it holds |
|---|---|
| `report` | The report every probe returns, ported from v0.1's `backend/src/probe/report.ts` with its JSON wire format unchanged |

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
- **`cargo lambda build` has no binary to package yet.** The workspace holds only the `report`
  library, so the command compiles it for arm64 Lambda, warns that it found no binaries, and exits
  0. The first Lambda function's crate gives it one.
