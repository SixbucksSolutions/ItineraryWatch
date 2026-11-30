#!/usr/bin/env bash
# Installs the pinned lychee release (D69) into .tools/ at the repository's root, and prints the
# path of its binary. It downloads only from GitHub's releases, and refuses a download whose
# SHA-256 differs from the one pinned below.
#
# RFC 2119 keywords; the capitals are load-bearing.
# Bumping LYCHEE_VERSION MUST bump both checksums with it, taken from the release's own
# `.sha256` assets. No other file holds the version.
set -euo pipefail

LYCHEE_VERSION=0.24.2
# The release asset's SHA-256, by CPU architecture: this laptop and the agentspace host are
# aarch64, and GitHub's runners are x86_64.
LYCHEE_SHA256_X86_64=1f4e0ef7f6554a6ed33dd7ac144fb2e1bbed98598e7af973042fc5cd43951c9a
LYCHEE_SHA256_AARCH64=91a7bd65685da41b90ccb9bc867a3d649a7818042dae04ff405e55a25bddee4c

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
case "$(uname -m)" in
  x86_64)
    target=x86_64-unknown-linux-gnu
    sha256=$LYCHEE_SHA256_X86_64
    ;;
  aarch64 | arm64)
    target=aarch64-unknown-linux-gnu
    sha256=$LYCHEE_SHA256_AARCH64
    ;;
  *)
    echo "No pinned lychee for $(uname -m)." >&2
    exit 1
    ;;
esac

dir="$root/.tools/lychee-$LYCHEE_VERSION"
bin="$dir/lychee"
if [ ! -x "$bin" ]; then
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  archive="lychee-$target.tar.gz"
  curl --fail --silent --show-error --location --output "$work/$archive" \
    "https://github.com/lycheeverse/lychee/releases/download/lychee-v$LYCHEE_VERSION/$archive"
  echo "$sha256  $work/$archive" | sha256sum --check --status \
    || { echo "The lychee download does not match its pinned SHA-256." >&2; exit 1; }
  tar -xzf "$work/$archive" -C "$work"
  mkdir -p "$dir"
  cp "$work/lychee-$target/lychee" "$bin"
fi
"$bin" --version >&2
echo "$bin"
