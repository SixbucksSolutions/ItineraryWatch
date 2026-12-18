# Probe runs

RFC 2119 keywords; the capitals are load-bearing.

This folder holds the records of the runs:

- [`v0.12-beautification.md`](v0.12-beautification.md): v0.12's baseline, on 2026-12-17: every
  page's Largest Contentful Paint, layout shift, text drawn and replaced, and bytes loaded, at 390,
  1280 and 2560 pixels, cold and warm, signed out on the live site and signed in on a local build
  with Clerk and the API faked, under Lighthouse's desktop throttling, beside the epic's targets
  for item 4 (E0.12-T02-S01, [docs/epics/v0.12.md](../epics/v0.12.md)).
- [`v0.11-loose-ends.md`](v0.11-loose-ends.md): the second walk of the setup command, on 2026-12-16
  and 2026-12-17: Terry setting a throwaway instance up and tearing it down, the demo's first point
  seen in full, the setup's time target missed again and the teardown's met as run, Workers Admin
  seen to create, deploy and delete a Worker, and five wording gaps; and the live site's token on
  2026-12-17, Workers Editor seen to deploy Terry's live site twice and its old token deleted; and
  the cleanup of 2026-12-17, with every deleted branch and worktree and its commit, and Terry's answer
  on four branches (E0.11-T02-S01, E0.11-T02-S02, E0.11-T02-S03,
  [docs/epics/v0.11.md](../epics/v0.11.md)).
- [`v0.10-setup-in-one-command.md`](v0.10-setup-in-one-command.md): the walk of v0.10's setup in one
  command, from 2026-12-14 to 2026-12-16: Terry setting a throwaway instance up with `setup`,
  signing in as its admin, seeing its first watch and its first scheduled check, and removing it
  with one `teardown`, all but one AWS role; the setup's time target missed, the teardown's not
  shown met, and three gaps found and fixed (E0.10-T04-S01,
  [docs/epics/v0.10.md](../epics/v0.10.md)).
- [`v0.9-owner-and-self-hosting.md`](v0.9-owner-and-self-hosting.md): the demo of v0.9's
  owner and self-hosting, on 2026-12-12: Terry on `/admin` with his real searches and each line's
  use, a throwaway watch failing there as `empty_unconfirmed`, the reminder changed and set back, a
  line paused and resumed, and a second user who is not an admin getting the one 404, with the next
  day's alert email and the throwaway's removal to be filled in from 2026-12-13 (E0.9-T04-S01); and
  part 2, Terry setting up a fresh instance from `docs/setup.md` alone in new accounts the same day,
  every hand step and gap, its five pass criteria met, and its teardown (E0.9-T05-S01,
  [docs/epics/v0.9.md](../epics/v0.9.md)).
- [`v0.8-web-app.md`](v0.8-web-app.md): the demo of v0.8's web app, on 2026-12-06 UTC: Terry's
  Google sign-in at `itinerarywatch.com`, his real watch, a throwaway watch made, renamed and
  removed, his time zone set from the browser's, the rehearsal's steps 1 and 2 and the notifier's
  step 2 in 3 runs, the summary email and the Eclipse sailing's history page opened from its link,
  and the API's root answering 404, with the first real summary's links to be filled in from
  2026-12-07 and T06's check after its deploy (E0.8-T05-S01, [docs/epics/v0.8.md](../epics/v0.8.md)).
- [`v0.7-accounts.md`](v0.7-accounts.md): the demo of v0.7's accounts, on 2026-12-05 UTC: the second
  user's address verified in SES and invited from Clerk's dashboard, two users each logging in, each
  making, changing and removing a watch through the API that the other reads as 404, and Terry's
  real watch moved to his user, with the next day's check to be filled in on 2026-12-06
  (E0.7-T05-S01, [docs/epics/v0.7.md](../epics/v0.7.md)).
- [`v0.6-summaries.md`](v0.6-summaries.md): the demo of v0.6's notifier, in 12 runs on 2026-12-02
  UTC: the rehearsal's four steps, each followed by the notifier on its day, steps 1 and 2 twice
  because the first send was refused (D102), the emails Terry received, and the notifier's first
  scheduled run (E0.6-T04-S01, [docs/epics/v0.6.md](../epics/v0.6.md)).
- [`v0.5-norwegian.md`](v0.5-norwegian.md): v0.5's runs, on 2026-12-01 UTC: the probe's first run
  with Norwegian read through the Norwegian adapter, its sailings with their days and its
  responses' cache values (E0.5-T03-S02, [docs/epics/v0.5.md](../epics/v0.5.md)), and the demo's 3
  runs (E0.5-T04-S01): the history function before and after, and the checker's run, which was
  refused as already checked for both searches, with the scheduled checks seen so far and the one
  GET of Norwegian's site.
- [`v0.4-history.md`](v0.4-history.md): the demo of v0.4's sailing history, in 8 runs on
  2026-11-30 UTC: the history function before and after, the rehearsal's four steps from recorded
  responses, and the checker run twice, with its one live read of Celebrity and its refusal as
  already checked (E0.4-T04-S01, [docs/epics/v0.4.md](../epics/v0.4.md)).
- [`v0.3-celebrity.md`](v0.3-celebrity.md): two runs of the probe with Celebrity read through the
  Celebrity adapter, and the Eclipse sailing of 2028-01-17 checked day by day against its page on
  Celebrity's site (E0.3-T03-S01, [docs/epics/v0.3.md](../epics/v0.3.md)).
- [`v0.2-probe.md`](v0.2-probe.md): the probe Lambda function on AWS, `itinerarywatch-probe`, which
  reads both lines with plain requests (E0.2-T04-S01, [docs/epics/v0.2.md](../epics/v0.2.md)).
- [`v0.1-reach-draft.md`](v0.1-reach-draft.md): the unfinished verdict of v0.1's T04 on reading the
  lines from a Cloudflare Worker, kept as history only (D36, D235).
- [`v0.1-plain-fetch.md`](v0.1-plain-fetch.md) and
  [`v0.1-browser-rendering.md`](v0.1-browser-rendering.md): v0.1's runs of the probe routes on the
  Cloudflare Worker ([docs/epics/v0.1.md](../epics/v0.1.md)), kept as history. That Worker and its
  workflow are gone (D36); "v0.1's workflow" below says how those runs were made.

## The probe-run workflow

The workflow [`.github/workflows/probe-run.yml`](../../.github/workflows/probe-run.yml) invokes the
probe function once and writes its answer to the run's job summary, and as one line of JSON to its
log (D51).

- **It runs by hand only, on `main` only.** It has no other trigger, and its job is skipped on any
  other branch. The role it assumes, `itinerarywatch-github-probe`, trusts only `main`'s OIDC token,
  and MAY invoke the probe function and nothing else ([infra/README.md](../../infra/README.md)).
- **Each run invokes the function once**, and the function reads each line's fixed search once,
  through its adapter, with no retries: at most 5 pages from Celebrity (D57), and from Norwegian
  one search request, then a sailings call for each itinerary and an events call for each of its
  sailings in the search's months, at most 49 requests within 780 seconds (D89). Since
  E0.5-T03-S02 the function's timeout is 810 seconds. The workflow turns the AWS CLI's retries off,
  so that a slow run is not sent again.
- **Two runs never overlap**, and one in progress is never cancelled.
- **It uses one secret, the account id.** It reads the repository secret `AWS_ACCOUNT_ID` to build
  the role's ARN, and GitHub masks it everywhere in the log (D92). The summary and
  the log's `Probe response:` line hold only the probe's answer.
- **A failed read does not fail the run**: it is an outcome, with its reason, which the record
  needs. The run fails when the role cannot be assumed, the function errs, or a line comes back
  with no outcome.

## Triggering a run

On GitHub, open Actions, choose Probe run and Run workflow, with `main` as the branch. Or from a
shell:

```sh
gh workflow run probe-run.yml --ref main
```

## Reading a run

- **The job summary** has a heading for each line with its outcome, then its request count, when
  it was read and the search. On a read, it lists every sailing with its ship, departure date and
  itinerary, and a table of its days and their stops; on a failure, its reason and detail. For
  Norwegian it also shows its responses' `cdn-cache` values counted, each response's
  `x-envoy-upstream-service-time`, and how many sailings were dropped for departing outside the
  search's months. A line with no outcome is listed with why. The raw JSON follows, collapsed.
- **No artifact is uploaded**: the summary holds the whole response. It is at the top of the run's
  page on GitHub, which these commands find and open:

```sh
gh run list --workflow probe-run.yml
gh run view <run id> --web
```

- **An agent reads the log instead**, since GitHub's API does not serve a job summary: the step
  "Print the answer to the log" prints the whole response as one line, starting
  `Probe response:` and one space, which this command prints:

```sh
gh run view <run id> --log | sed -n 's/.*Probe response: \({.*\)$/\1/p'
```

- **The other workflows print their answers the same way**, each with its own prefix on the log
  line: `check-run.yml` prints `Checker response:`, one line for each search's job,
  `history-show.yml` prints `History response:` and `rehearsal-run.yml` prints
  `Rehearsal response:`. The same command, with that prefix in place of `Probe response:`, prints
  the answer, which an agent reads since GitHub's API does not serve those workflows' job
  summaries either.

## v0.1's workflow

v0.1's `probe-run.yml` called the probe routes on the deployed Worker, by hand only and from
`main` only, with the repository secret `PROBE_KEY` (D26). It called each route once, with no
retries, wrote each route's status and JSON report to the job summary, and uploaded each body as
the artifact `probe-run-<run id>`. Its runs are recorded in the two v0.1 files above. The Worker,
the workflow and the secret were removed in v0.2 (E0.2-T02-S03, D36).
