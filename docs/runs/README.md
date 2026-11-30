# Probe runs

RFC 2119 keywords; the capitals are load-bearing.

This folder holds the records of the runs:

- [`v0.4-history.md`](v0.4-history.md): the demo of v0.4's sailing history, in 8 runs on
  2026-11-30 UTC: the history function before and after, the rehearsal's four steps from recorded
  responses, and the checker run twice, with its one live read of Celebrity and its refusal as
  already checked (E0.4-T04-S01, [docs/epics/v0.4.md](../epics/v0.4.md)).
- [`v0.3-celebrity.md`](v0.3-celebrity.md): two runs of the probe with Celebrity read through the
  Celebrity adapter, and the Eclipse sailing of 2028-01-17 checked day by day against its page on
  Celebrity's site (E0.3-T03-S01, [docs/epics/v0.3.md](../epics/v0.3.md)).
- [`v0.2-probe.md`](v0.2-probe.md): the probe Lambda function on AWS, `itinerarywatch-probe`, which
  reads both lines with plain requests (E0.2-T04-S01, [docs/epics/v0.2.md](../epics/v0.2.md)).
- [`v0.1-plain-fetch.md`](v0.1-plain-fetch.md) and
  [`v0.1-browser-rendering.md`](v0.1-browser-rendering.md): v0.1's runs of the probe routes on the
  Cloudflare Worker ([docs/epics/v0.1.md](../epics/v0.1.md)), kept as history. That Worker and its
  workflow are gone (D36); "v0.1's workflow" below says how those runs were made.

## The probe-run workflow

The workflow [`.github/workflows/probe-run.yml`](../../.github/workflows/probe-run.yml) invokes the
probe function once and writes its reports to the run's job summary, and as one line of JSON to its
log (D51).

- **It runs by hand only, on `main` only.** It has no other trigger, and its job is skipped on any
  other branch. The role it assumes, `itinerarywatch-github-probe`, trusts only `main`'s OIDC token,
  and MAY invoke the probe function and nothing else ([infra/README.md](../../infra/README.md)).
- **Each run invokes the function once**, and the function reads each line's fixed search once,
  with no retries (D23): one request to Celebrity, and one search request and at most 3 sailings
  calls to Norwegian. The workflow turns the AWS CLI's retries off, so that a slow run is not sent
  again.
- **Two runs never overlap**, and one in progress is never cancelled.
- **It uses no secret.** It reads the repository variable `AWS_ACCOUNT_ID` to build the role's ARN.
  The first step's `env:` header, which GitHub prints before the step runs, shows it, and the step
  masks it in the rest of the log, as D53 accepts while the repository is private. The summary and
  the log's `Probe response:` line hold only the probe's reports.
- **A failed read does not fail the run**: it is a report, with its reason, which the record
  needs. The run fails when the role cannot be assumed, the function errs, or a line comes back
  with no report.

## Triggering a run

On GitHub, open Actions, choose Probe run and Run workflow, with `main` as the branch. Or from a
shell:

```sh
gh workflow run probe-run.yml --ref main
```

## Reading a run

- **The job summary** has a heading for each line with its outcome and reason, then its detail,
  count, the market it saw, its HTTP status and server, when it was fetched, the search, its count
  per ship, the first few sailings by ship and departure date, each subrequest (Norwegian's
  sailings calls) with its outcome and HTTP status, and its notes. A line with no report is listed
  with why. The raw JSON follows, collapsed.
- **No artifact is uploaded**: the summary holds the whole response. It is at the top of the run's
  page on GitHub, which these commands find and open:

```sh
gh run list --workflow probe-run.yml
gh run view <run id> --web
```

- **An agent reads the log instead**, since GitHub's API does not serve a job summary: the step
  "Print the reports to the log" prints the whole response as one line, starting
  `Probe response:` and one space, which this command prints:

```sh
gh run view <run id> --log | sed -n 's/.*Probe response: \({.*\)$/\1/p'
```

## v0.1's workflow

v0.1's `probe-run.yml` called the probe routes on the deployed Worker, by hand only and from
`main` only, with the repository secret `PROBE_KEY` (D26). It called each route once, with no
retries, wrote each route's status and JSON report to the job summary, and uploaded each body as
the artifact `probe-run-<run id>`. Its runs are recorded in the two v0.1 files above. The Worker,
the workflow and the secret were removed in v0.2 (E0.2-T02-S03, D36).
