#!/usr/bin/env bash
# Checks every relative link and heading anchor in every Markdown file, offline (D69).
# It installs the pinned lychee first (scripts/install-lychee.sh), then runs it with
# lychee.toml, which makes it request nothing from any site. Run it from anywhere.
#
# RFC 2119 keywords; the capitals are load-bearing.
# This script MUST run lychee with lychee.toml, and MUST NOT pass `--offline=false` or a
# `--scheme` that lets a link to a site through.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
lychee="$("$root/scripts/install-lychee.sh")"
cd "$root"
# The inputs are the Markdown files git knows, tracked or not yet committed, minus those it ignores
# and the test fixtures: good.md links a missing good.png on purpose.
git ls-files --cached --others --exclude-standard -z -- '*.md' ':(exclude)tools/markdown/fixtures' ':(exclude).claude' \
  | xargs -0 "$lychee" --config lychee.toml --
