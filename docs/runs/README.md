# Probe runs

RFC 2119 keywords; the capitals are load-bearing.

This folder holds the records of runs of the probe routes on the deployed Worker (the v0.1 epic,
[docs/epics/v0.1.md](../epics/v0.1.md)):

- [`v0.1-plain-fetch.md`](v0.1-plain-fetch.md): the plain-fetch probes, `/probe/celebrity` and
  `/probe/norwegian` (E0.1-T03-S02).
- [`v0.1-browser-rendering.md`](v0.1-browser-rendering.md): the Browser Rendering probes,
  `/probe/celebrity/browser` and `/probe/norwegian/browser` (E0.1-T03-S01's routes).

## The probe-run workflow

The workflow [`.github/workflows/probe-run.yml`](../../.github/workflows/probe-run.yml) calls the
probe routes on the deployed Worker, `https://itinerarywatch.sixbuckssolutions.workers.dev`, and
records what each answered.

- **It runs by hand only.** It has no other trigger. A run on any branch other than `main` calls
  nothing.
- **It has one input, `probes`:** `plain` (the default) calls `/probe/celebrity` and
  `/probe/norwegian`; `browser` calls `/probe/celebrity/browser` and `/probe/norwegian/browser`;
  `all` calls the four; `where` calls `/probe/where` only, which calls no cruise line; and
  `plain-where` calls `/probe/celebrity`, `/probe/norwegian` and then `/probe/where`.
- **Each run calls each route once**, in turn, with no retries: the epic's gentle rule (D23). A
  route that answers anything but 200 is recorded, not retried, and the others still run. A run
  with `all` loads each line's search twice, once by plain fetch and once through Browser
  Rendering, because those are two probes.
- **Two runs never overlap**, and one in progress is never cancelled.
- **It reads one repository secret, `PROBE_KEY`**, which is the key the Worker holds as its secret
  of the same name. Only the step that calls the routes sees it. The step MUST NOT print it, put it
  on a command line or write it to any output: it goes into a private file that `curl` reads the
  header from, it leaves the step's environment once that file is written, and the file is deleted
  when the calls end. A response body that held the key, or that could not be checked for it, is
  deleted and the run fails. If the step stops before every body is checked, it deletes them all
  and uploads none. If the secret is empty, the run fails and calls nothing.
- **Terry set the repository secret, and D26 allows this one workflow to read it**
  ([docs/decisions.md](../decisions.md)). It MUST run only by hand on `main`. No agent MAY set,
  read or print the key: an agent runs the workflow with `gh workflow run` and reads its reports.

## Triggering a run

On GitHub, open Actions, choose Probe run and Run workflow, with `main` as the branch. Or from a
shell:

```sh
gh workflow run probe-run.yml --ref main -f probes=plain
```

## Reading a run

- **The job summary** has a heading for each route, with its HTTP status and its start time in UTC,
  then its JSON report, or why there is none: the call failed (with curl's exit code), the body
  was empty, not JSON or withheld.
- **The artifact `probe-run-<run id>`** holds each route's body, such as `probe-celebrity.json`,
  and `runs.json`, which lists each route's status and start time. It is kept for 90 days. To fetch
  it:

```sh
gh run list --workflow probe-run.yml
gh run download <run id>
```
