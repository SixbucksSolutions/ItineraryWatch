# Linting the workflows and the shell scripts: the job v0.1 wrote, and what became of it

RFC 2119 keywords; the capitals are load-bearing.

**D30 chose `actionlint` for the workflows and `shellcheck` for `scripts/*.sh`, and no workflow ran
either until E0.12-T02-S04.** The job this file saved did both for v0.1. It was left unmerged when
T04 was aborted (D36), and was saved from the branch `claude/e0.1-t04-s03-more-linters` (commit
ce38c9e) on 2026-12-17, before the branch was deleted (D235). Its Markdown step was left out, since
that linting came in with PR #41.

**E0.12-T02-S04 took it up (card #127): `.github/workflows/lint-files.yml` now runs both tools on
every pull request and every push to `main`.** It differs from the saved job in four ways:

- **The versions are the newest releases of 2026-12-17**: actionlint 1.7.12 and shellcheck 0.12.0.
  A new release MUST be taken by changing its version and its SHA-256 together, the hash read from
  the release itself: actionlint's from its `checksums.txt` asset, and shellcheck's from the
  SHA-256 that GitHub shows for the asset, since its release has no checksum file.
- **Its lists come from `git ls-files`**: every tracked workflow, and every tracked shell script by
  its `.sh` or `.bash` extension or by a shell shebang on its first line, so a new one is linted
  with no change to the job. Only the first line is read, so that a document showing a script is
  not taken for one. A step MUST fail when its list is empty.
- **A step proves each linter finds a known fault** before the real runs, so that a linter that
  passes everything cannot read as a clean repository.
- **Its Markdown step stays out**, since `markdown.yml` lints Markdown (D69).

`infra/tests/test_workflows.py` pins the job. The saved YAML is no longer kept here, since the
workflow is the one copy to change; it stays in `main`'s history, in this file at commit 7ab4129.
