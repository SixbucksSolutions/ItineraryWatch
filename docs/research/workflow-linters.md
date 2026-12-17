# Linting the workflows and the shell scripts: a job written and never merged

RFC 2119 keywords; the capitals are load-bearing.

**D30 chose `actionlint` for the workflows and `shellcheck` for `scripts/*.sh`, and no workflow runs
either as of 2026-12-17.** The job below did both for v0.1. It was left unmerged when T04 was
aborted (D36), and was saved from the branch `claude/e0.1-t04-s03-more-linters` (commit ce38c9e) on
2026-12-17, before the branch was deleted (D235). Its Markdown step is left out, since that linting
came in with PR #41.

**It is a start and not a change to paste in.** A story that takes it up MUST:

- **Look up the newest releases** of both tools, and read each one's SHA-256 from the release itself.
- **Expect findings**: it was written for the workflows of 2026-11-29, before most of today's.

```yaml
  # Lints the files the TypeScript linters do not read (D30): the workflows, the shell scripts and the
  # Markdown. Any finding fails the job. actionlint and shellcheck are not on npm, so each is a pinned
  # release, downloaded and checked against the SHA-256 recorded here before it runs. A new release is
  # taken by changing the version and the hash together, with the hash read from the release.
  lint-files:
    name: Lint workflows, scripts and Markdown
    runs-on: ubuntu-latest
    timeout-minutes: 10
    env:
      ACTIONLINT_VERSION: 1.7.12
      ACTIONLINT_SHA256: 8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8
      SHELLCHECK_VERSION: 0.11.0
      SHELLCHECK_SHA256: 8c3be12b05d5c177a04c29e3c78ce89ac86f1595681cab149b65b97c4e227198
    steps:
      - name: Check out the repository
        uses: actions/checkout@v7

      - name: Install actionlint and shellcheck, pinned and checked
        run: |
          set -euo pipefail
          bin="$RUNNER_TEMP/lint-tools/bin"
          mkdir -p "$bin" "$RUNNER_TEMP/lint-dl"
          cd "$RUNNER_TEMP/lint-dl"
          curl --fail --silent --show-error --location --retry 3 --output actionlint.tar.gz \
            "https://github.com/rhysd/actionlint/releases/download/v${ACTIONLINT_VERSION}/actionlint_${ACTIONLINT_VERSION}_linux_amd64.tar.gz"
          echo "${ACTIONLINT_SHA256}  actionlint.tar.gz" | sha256sum --check --strict
          tar -xzf actionlint.tar.gz -C "$bin" actionlint
          curl --fail --silent --show-error --location --retry 3 --output shellcheck.tar.xz \
            "https://github.com/koalaman/shellcheck/releases/download/v${SHELLCHECK_VERSION}/shellcheck-v${SHELLCHECK_VERSION}.linux.x86_64.tar.xz"
          echo "${SHELLCHECK_SHA256}  shellcheck.tar.xz" | sha256sum --check --strict
          tar -xJf shellcheck.tar.xz -C "$bin" --strip-components=1 "shellcheck-v${SHELLCHECK_VERSION}/shellcheck"
          echo "$bin" >> "$GITHUB_PATH"

      # actionlint runs shellcheck on every run: step when it finds one, and quietly skips that check
      # when it does not. So this step fails unless the pinned shellcheck is the one on PATH, and
      # actionlint is told its path.
      - name: Lint the workflows, and the shell in their run steps
        run: |
          set -euo pipefail
          shellcheck_path="$(command -v shellcheck)"
          if [ "$shellcheck_path" != "$RUNNER_TEMP/lint-tools/bin/shellcheck" ]; then
            echo "::error title=Wrong shellcheck::The pinned shellcheck is not the one on PATH: $shellcheck_path"
            exit 1
          fi
          actionlint -version
          shellcheck --version
          actionlint -color -shellcheck "$shellcheck_path"

      # Only scripts/*.sh. scripts/*.ps1 is PowerShell, which shellcheck cannot read, so it has no
      # linter here. The shellcheck rules are its defaults.
      - name: Lint the shell scripts
        run: shellcheck scripts/*.sh
```
