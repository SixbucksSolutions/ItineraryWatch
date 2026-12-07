# ItineraryWatch infrastructure

RFC 2119 keywords; the capitals are load-bearing.

This is ItineraryWatch's AWS infrastructure, defined with the AWS CDK in Python (D38). Every
resource MUST be in the instance's region, `awsRegion` in its values ("The instance's values",
below; D147 6). Terry's instance is deployed into the Sixbucks Solutions AWS account, which
agentspace shares (D46).

## What is here

| Stack | Holds |
| --- | --- |
| `itinerarywatch-app` | The application: the tables `itinerarywatch-data` and `itinerarywatch-rehearsal` (E0.4-T01-S03, D37); and the probe (E0.2-T04-S01), which is the function `itinerarywatch-probe`, its log group, its execution role `itinerarywatch-probe-execution`, and the role `itinerarywatch-github-probe` that `probe-run.yml` assumes to invoke it (D51); and the checker (E0.4-T03-S01), which is the function `itinerarywatch-checker`, its log group, its execution role `itinerarywatch-checker-execution`, the checks queue `itinerarywatch-checks.fifo` that triggers it, one search a message, and its dead-letter queue `itinerarywatch-checks-dlq.fifo`, and the dispatcher `itinerarywatch-dispatcher`, its log group, its execution role `itinerarywatch-dispatcher-execution`, the schedule `itinerarywatch-dispatcher-daily` that runs it once a day to queue the day's searches, and that schedule's role `itinerarywatch-dispatcher-schedule` (E0.7-T04-S01); and the rehearsal and the history function (E0.4-T03-S02), which are the functions `itinerarywatch-rehearsal` and `itinerarywatch-history`, their log groups, their execution roles `itinerarywatch-rehearsal-execution` and `itinerarywatch-history-execution`, and the role `itinerarywatch-github-history` that `rehearsal-run.yml`, `history-show.yml`, `check-run.yml`, `summary-run.yml` and `deploy.yml`'s `sailing-ids` job assume to invoke them, the checker, the notifier and the sailing ids' backfill; and the notifier (E0.6-T03-S01), which is SES's domain identity `itinerarywatch.com` with Easy DKIM, whose three DKIM records are the stack's outputs, the function `itinerarywatch-notifier`, its log group, its execution role `itinerarywatch-notifier-execution`, the schedule `itinerarywatch-notifier-daily` that runs it once a day as the day's backstop, at 12:00 UTC, and that schedule's role `itinerarywatch-notifier-schedule`; and the API (E0.7-T04-S02), which is the HTTP API `itinerarywatch-api`, its `$default` stage and route, its custom domain `api.itinerarywatch.com` and that domain's API mapping when `apiCertificateId` is set, the function `itinerarywatch-api`, its log group and its execution role `itinerarywatch-api-execution`, and the schedule `itinerarywatch-api-warming` that pings that function every 3 minutes to keep it warm, and that schedule's role `itinerarywatch-api-warming-schedule` (E0.8-T02-S03, D129); and the sailing ids' backfill (E0.8-T06-S01, D143), which is the function `itinerarywatch-sailing-ids`, its log group and its execution role `itinerarywatch-sailing-ids-execution` |
| `itinerarywatch-deploy-role` | GitHub's OIDC provider for `token.actions.githubusercontent.com`, and the role `itinerarywatch-github-deploy`, which only this repository's `main` branch MAY assume |

- **The deploy role's trust policy** has one statement: it accepts
  `sts:AssumeRoleWithWebIdentity` from GitHub's OIDC provider only when the token's `aud` is
  `sts.amazonaws.com` and its `sub` is exactly
  `repo:<owner>@<owner id>/<repository>@<repository id>:ref:refs/heads/main`, from the instance's
  `githubRepository`, `githubOwnerId` and `githubRepositoryId`, both compared with `StringEquals`.
  No wildcard is used.
- **That `sub` is GitHub's immutable subject**, which this repository has switched on: the owner and
  the repository each carry GitHub's numeric id after an `@` (public ids, not secrets). **It MUST
  stay on, and the trust policy MUST name the immutable form**: a repository deleted and created
  again under the same name gets a new id, so it cannot assume the role, which a plain
  `repo:<owner>/<name>` subject would let it do. The first deploy, on 2026-11-29, failed for this
  reason: the trust policy named the plain form, and GitHub sent the immutable one.
- **How to read the subject's prefix**, with the GitHub CLI and read access to the repository:

  ```bash
  gh api repos/<owner>/<repository>/actions/oidc/customization/sub
  ```

  It prints `use_immutable_subject` (MUST be `true`) and `sub_claim_prefix`, such as
  `repo:example-owner@999999990001/itinerarywatch@999999990002`; a job on `main` gets that prefix
  followed by `:ref:refs/heads/main`. The ids are the instance's `githubOwnerId` and
  `githubRepositoryId` ("The instance's values").
- **So the deploy job MUST NOT name a GitHub environment** (`environment:`): a job that does gets
  the `sub` `repo:<owner>/<name>:environment:<name>`, which the trust policy refuses.
- **The role's one permission** is `sts:AssumeRole` on three of the roles `cdk bootstrap` creates
  for the instance's qualifier, `bootstrapQualifier`, in this account and the instance's region:
  `cdk-<qualifier>-{deploy,file-publishing,image-publishing}-role-<account>-<region>`. The
  bootstrap's own roles hold the permissions to change resources, so this role holds none.
- **The bootstrap's lookup role, `cdk-<qualifier>-lookup-role-...`, MUST NOT be assumable**, by this
  role or under the boundary: it holds `ReadOnlyAccess` across the account, which would let a deploy
  read agentspace's resources (D46). ItineraryWatch makes no context lookup (no VPC, and DNS is on
  Cloudflare). **An app that adds one, such as a `from_lookup`, needs the role back, and MUST NOT
  add it without Terry's word.**
- **Its sessions last one hour** at most.
- **It carries the `itinerarywatch-boundary` permissions boundary**, like every role the app makes
  (D47), and the boundary allows the same `sts:AssumeRole`.
- **The bootstrap is ItineraryWatch's own (D46)**: the qualifier is the instance's
  `bootstrapQualifier`, and the toolkit stack is `CDKToolkit-<qualifier>`,
  so that its roles and assets bucket never mix with agentspace's or anything else in the account.
  The app reads the qualifier from the instance's values, so `cdk synth` needs no flag for it;
  `cdk deploy` and `cdk bootstrap` MUST be given `--toolkit-stack-name CDKToolkit-<qualifier>`,
  which `deploy.yml` derives from the same value.
- **Every resource carries the tag `project: itinerarywatch`**, and every name the app sets starts
  with `itinerarywatch` (D46).
- **The account comes from the environment**: the CDK CLI reads it from the caller's credentials at
  deploy time. Nothing of Terry's account is in the repository.

### The probe (E0.2-T04-S01, D51)

- **`itinerarywatch-probe` is a Rust Lambda function**, built from `crates/probe` by
  `cargo-lambda-cdk`'s `RustFunction` (D35, D38) with `cargo lambda build --release --arm64 --bin
  probe --locked`, on the `provided.al2023` runtime on arm64, with 256 MB and an 810-second timeout.
  A request can take two 15-second windows, one for the headers and one for the body. The two
  lines are read at once, so the slower one sets the time: Celebrity's 5 pages take at most 150
  seconds, and Norwegian's read stops at its adapter's 780-second deadline (D89), so the timeout
  is 780 seconds plus 30 for the client's start, the runtime and the answer, under Lambda's 900
  (`app_stack.py` shows the sum, and `tests/test_probe.py` pins the crates' limits it is sized
  from). Each invocation reads one fixed Celebrity search and one fixed Norwegian search once each,
  each through its adapter, and returns both outcomes, each line's sailings with their days or its
  failure; `crates/probe` says what it returns. (Before E0.5-T03-S02 the timeout was 165 seconds,
  sized from Celebrity's 5 pages, the slower line while Norwegian had v0.2's reader.)
- **Its log group, `/aws/lambda/itinerarywatch-probe`, is made by the stack** with a 30-day
  retention, and is deleted with the stack.
- **Its execution role, `itinerarywatch-probe-execution`, MAY write to that log group only**: one
  inline policy allows `logs:CreateLogStream` and `logs:PutLogEvents` on it, and no AWS managed
  policy is attached.
- **`itinerarywatch-github-probe` is the role `.github/workflows/probe-run.yml` assumes** (D51).
  Its trust policy is the deploy role's, for the same subject: `sts:AssumeRoleWithWebIdentity`
  from GitHub's OIDC provider only when `aud` is `sts.amazonaws.com` and `sub` is exactly main's
  immutable subject, both with `StringEquals`, and no wildcard. **The provider is the deploy-role
  stack's, referenced by its ARN, which its URL fixes; the application stack MUST NOT create
  one.** Its one permission is `lambda:InvokeFunction` on the probe function, and its sessions last
  one hour at most.
- **`probe-run.yml` invokes the probe once a run, synchronously, with the AWS CLI's retries off,
  and its read timeout, 840 seconds, MUST be longer than the probe's 810**, so that a slow read is
  neither sent again nor cut off while the probe still runs, and **the job's timeout, 20 minutes,
  MUST be above the read timeout with room for the job's other steps**. `tests/test_probe.py`
  checks both in the workflow file against `PROBE_TIMEOUT`.
- **Both roles carry `itinerarywatch-boundary`**, which allows what each uses (`InvokeFunctions` and
  `WriteLogs`), and the tag `project: itinerarywatch`. CI creates them within the execution policy,
  so Terry deploys nothing by hand; `tests/test_policies.py` lists each call CloudFormation makes
  for the probe's resources and checks that the policy allows it.
- **The stack has no outputs**: the function's and the role's names are fixed, and an output would
  print the account id in the deploy's log.
- **The tests bundle no asset** (they set CDK's `aws:cdk:bundling-stacks` context to none), so
  `pytest` builds no Rust. **`cdk synth` and `cdk deploy` build the probe**, so they need the Rust
  toolchain from `crates/rust-toolchain.toml` and `cargo-lambda` on the `PATH` (see "Run the
  checks"). Without `cargo-lambda`, `cargo-lambda-cdk` falls back to building in Docker with an
  unpinned image, so CI installs it and checks it first.
- **No secret MAY be kept in SSM Parameter Store**, which the agentspace host's instance role can
  read across the account (D45, D46). A secret ItineraryWatch needs later MUST be kept in AWS
  Secrets Manager.

### The tables (E0.4-T01-S03, D37, D66)

**The item layout of both tables is in [docs/history-table.md](../docs/history-table.md)**, for
the stories that read and write them.

| Table | Holds | Kept |
| --- | --- | --- |
| `itinerarywatch-data` | The history: each search's checks, listings and changes, and each sailing's versions (D10, D11); v0.7's accounts and watches later | Retained when the stack is deleted or the table replaced (`DeletionPolicy` and `UpdateReplacePolicy` `Retain`), with deletion protection and point-in-time recovery on |
| `itinerarywatch-rehearsal` | The rehearsal's history, in the same layout, from recorded responses (E0.4-T03-S02) | Deleted with the stack (`Delete`), with no deletion protection and no point-in-time recovery |

- **Both are on-demand (`PAY_PER_REQUEST`), keyed by two strings, `pk` (partition) and `sk`
  (sort), with no index**, no stream, no time to live, and DynamoDB's own encryption key, so that no
  KMS permission is needed. Both carry the tag `project: itinerarywatch`, and their names are set
  in `itinerarywatch_infra/config.py`.
- **History MUST NOT be discarded (D10).** CloudFormation keeps `itinerarywatch-data` when the stack
  is deleted, DynamoDB refuses to delete it while deletion protection is on, and point-in-time
  recovery can restore it to any second of the last 35 days. **Turning either off, or changing its
  removal policy, MUST NOT be done without Terry's word.**
- **Its name is fixed, so CloudFormation cannot replace it**: a change that needs a new table, such
  as another key, fails rather than making one. And a stack deleted and deployed again fails to
  create it, since the retained table holds the name; it MUST then be imported into the stack, not
  deleted.
- **They are `aws_dynamodb.Table`, an `AWS::DynamoDB::Table`, not `TableV2`.** `TableV2` makes an
  `AWS::DynamoDB::GlobalTable`, whose handlers also call Application Auto Scaling and CloudWatch's
  `PutMetricData`, which the execution policy does not allow and cannot hold to ItineraryWatch's
  names. `Table` is not deprecated in the pinned `aws-cdk-lib`, and point-in-time recovery is set
  with its current property, `point_in_time_recovery_specification`, not the deprecated
  `point_in_time_recovery`. **A move to `TableV2` would replace the table, and MUST NOT be made
  without a plan to keep its items.**
- **The stack exposes them as `data_table` and `rehearsal_table`**, so that a later story grants its
  function access with CDK's grants, such as `grant_read_write_data`, which the boundary's
  `TableData` statement already allows.
- **The execution policy needed no widening.** `tests/test_policies.py` lists every action the
  CloudFormation registry schema of `AWS::DynamoDB::Table` names for its handlers, checks that the
  `Tables` statement allows each one the tables use on both tables' ARNs, and lists the rest with
  the setting each is for: item reads and writes, a Kinesis stream, a customer-managed key, an
  import from S3, and replicas, none of which the tables use. **A table that starts to use one MUST
  widen the policy and the boundary first** (D47).

### The day's checks: the queue, the checker and the dispatcher (E0.4-T03-S01, E0.5-T03-S01, E0.7-T04-S01, D66, D86, D91, D104, D112, D113)

**Since E0.7-T04-S01 the day's searches are the watches'** (D104): every distinct search the
watches in `itinerarywatch-data` hold, by its id (`checker::days_searches`). No search is
configuration any more, and no function is told the searches: `checkerSearches`, the checker's
schedule for each search, their role and `ITINERARYWATCH_SEARCHES` are gone. **Once a day the
dispatcher queues one message for each of the day's searches, and the queue triggers the checker
once for each message.**

- **`itinerarywatch-dispatcher` is a Rust Lambda function**, built from `crates/dispatcher-lambda`
  with `--bin dispatcher-lambda`, on `provided.al2023` on arm64, with 256 MB. **Its payload MUST
  be exactly `{}`.** For the UTC day it reads as it starts, it lists the watches, and sends each
  distinct search's id to the checks queue, `{"searchId": "<id>"}`, never a URL, in batches of at
  most 10, with the cruise line as the message group and `<day>-<id>` as the deduplication id.
  **It fails when it queued fewer messages than the day's searches, after sending every one it
  can** (D112), so that a search left unqueued shows as its error. **It fails too when a watch
  item could not be read, or a watch's search URL was refused, after every readable watch's
  searches are queued** (D117), so that one bad item costs the other watches nothing and still
  shows as its error, whose log names how many and never a URL, an id or an address.
  `crates/README.md` says what it returns.
- **Its environment is the table and the queue, and nothing else**: `ITINERARYWATCH_TABLE`,
  `itinerarywatch-data`, and `ITINERARYWATCH_QUEUE_URL`, the checks queue's URL.
- **Its reserved concurrency is 1**, and its asynchronous invocation's retries are off
  (`AWS::Lambda::EventInvokeConfig`, `MaximumRetryAttempts` 0): a failed run is looked at, never
  repeated by Lambda, and the queue's deduplication id refuses a message a second run within five
  minutes would queue twice.
- **Its schedule, `itinerarywatch-dispatcher-daily`, runs it once a day at `checkerScheduleTime`**,
  10:00 UTC by default, `cron(0 10 * * ? *)` in `UTC`, with no flexible window (`OFF`), no retry
  (`MaximumRetryAttempts` 0), the constant input `{}`, in the `default` group. **Its one role,
  `itinerarywatch-dispatcher-schedule`, MAY invoke the dispatcher and nothing else**, and only
  `scheduler.amazonaws.com` MAY assume it, on the condition that `aws:SourceAccount` is the stack's
  own account.
- **Its execution role, `itinerarywatch-dispatcher-execution`, MAY query the data table, send to
  the checks queue and write its own log group, and nothing else**, in three inline policies:
  `ReadWatches`, `dynamodb:Query` on `itinerarywatch-data`, the watches' one `Query` a page;
  `SendChecks`, `sqs:SendMessage` on `itinerarywatch-checks.fifo` alone, which
  `SendMessageBatch` is authorized by; and `WriteOwnLogs`, `logs:CreateLogStream` and
  `logs:PutLogEvents` on `/aws/lambda/itinerarywatch-dispatcher`, made by the stack with a 30-day
  retention.
- **`itinerarywatch-checks.fifo` is the checks queue**, an SQS FIFO queue with SQS's own
  encryption (`SqsManagedSseEnabled`), no content-based deduplication, since the dispatcher gives
  each message its id, and the tag `project: itinerarywatch`:
  - **Its visibility timeout is 5,400 seconds**, six times the checker's 900, as Lambda's guide
    for an SQS trigger asks, so that a message a running check holds is never handed out again.
  - **It keeps a message for one day.** A message MUST be handled within its UTC day, which is
    never longer, and the checker drops one sent on an earlier day unread (`stale`), so a longer
    retention would only keep messages nothing reads.
  - **Its dead-letter queue is `itinerarywatch-checks-dlq.fifo`, with `maxReceiveCount` 1**: a
    message whose check failed, or that was not handled, goes there on its next receive, and is
    never checked twice. **The dead-letter queue keeps a message for 14 days**, SQS's longest, so
    that a failure can be looked at after a weekend.
  - **The stack exposes the queue as `checks_queue`**, for E0.7-T04-S02, which lets the API's role
    send to it. Nothing in this story depends on that.
- **`itinerarywatch-checker` is a Rust Lambda function**, built from `crates/checker-lambda` by
  `RustFunction` with `cargo lambda build --release --arm64 --bin checker-lambda --locked`, on
  `provided.al2023` on arm64, with 256 MB. **Each invocation checks one search** of the watches,
  into `itinerarywatch-data`, through the adapter of its line, Celebrity's or Norwegian's;
  `crates/README.md` says what it returns. **Its payload is one of three**, and it refuses any
  other before any read:
  - **An SQS event of one message**, `{"searchId": "<id>"}`, from the checks queue's trigger: the
    search is claimed for the day, checked, and, when it is the day's last, the notifier invoked
    (D104, D112), **only while the UTC day is still the one it checked** (D113). A message sent on
    an earlier UTC day is dropped unread, as `stale`.
  - **`{"list": "searches"}`, from `check-run.yml`**: the day's searches' ids and cruise lines, and
    no URL, with nothing written.
  - **`{"searchId": "<id>"}` directly, from `check-run.yml`**: that search checked with no claim,
    as a run by hand (D108), counting toward the day being done, **and never the notifier
    invoked**; a search no watch holds is refused.
  It MUST NOT be invoked from the host.
- **Its environment is the table, the notifier and the queue, and nothing else**:
  `ITINERARYWATCH_TABLE`, `itinerarywatch-data`; `ITINERARYWATCH_NOTIFIER`, the notifier's function
  name, `itinerarywatch-notifier`, not its ARN (D112); and `ITINERARYWATCH_QUEUE_URL`, the checks
  queue's URL, through which a failed invocation releases its message (D117, below). The function
  refuses to check anything when the table is missing or malformed.
- **Its log group, `/aws/lambda/itinerarywatch-checker`, is made by the stack** with a 30-day
  retention, and is deleted with the stack.
- **Its execution role, `itinerarywatch-checker-execution`, MAY read and write the data table's
  items, receive from the checks queue, invoke the notifier and write its own log group, and
  nothing else**, in four inline policies: `ReadWriteHistory`, `dynamodb:GetItem`,
  `dynamodb:Query`, `dynamodb:PutItem` and `dynamodb:DeleteItem`, the four calls
  `store::DynamoStore` makes, on `itinerarywatch-data` alone; `ReceiveChecks`,
  `sqs:ReceiveMessage`, `sqs:DeleteMessage`, `sqs:ChangeMessageVisibility` and
  `sqs:GetQueueAttributes`, the calls Lambda's trigger makes as the function's role, and the
  checker's own `ChangeMessageVisibility` when it releases a failed invocation's message, on
  `itinerarywatch-checks.fifo` alone; `InvokeNotifier`, `lambda:InvokeFunction` on the notifier
  alone; and `WriteOwnLogs`. No AWS managed policy is attached. `tests/test_checker.py` reads the
  store's source and checks that its calls are exactly those four and the one `Scan`, which only
  the rehearsal makes, and that the checker's crate never calls it.
- **Every role carries `itinerarywatch-boundary`** and the tag `project: itinerarywatch`. A schedule
  takes no tags, since `AWS::Scheduler::Schedule` has none; its name carries the prefix.

#### The queue's trigger, and why no message is lost to throttling

**The checks queue triggers the checker through one event source mapping**, with a batch size of 1,
so that each invocation is one search, and a maximum concurrency of 2. **The checker's reserved
concurrency is 5: the trigger's 2, 1 for `check-run.yml`, and 2 more as a margin against
throttling** (D117), as AWS's guide to Lambda's SQS trigger recommends where a function's
concurrency is reserved.

- **A FIFO queue hands out one message of a message group at a time**, and the group is the cruise
  line, so the trigger runs at most one check a line at once: Celebrity's and Norwegian's in
  parallel, and each line's searches one after another. **The trigger's maximum concurrency is
  therefore one a line, 2**, which is also the least Lambda's maximum-concurrency setting allows.
  `tests/test_checker.py` pins it to the number of `CruiseLine`'s variants, so a third line fails
  the tests until it is raised.
- **A throttled invocation can lose its check**: when Lambda refuses the trigger's invocation for
  want of concurrency, the trigger retries it until the message's visibility timeout runs out, and
  the message then goes back to the queue, where, with `maxReceiveCount` 1, its next receive moves
  it to the dead-letter queue, unchecked. **So no invocation the trigger makes SHOULD ever be
  throttled.**
- **The trigger is held to its maximum concurrency, 2**, and **only `check-run.yml` invokes the
  checker otherwise, and never two at once** (`max-parallel: 1` and its `concurrency` group), so
  2 + 1 slots cover every invocation meant to run at once. **The 2 more are the margin**: the
  trigger's pollers MAY briefly invoke past its maximum while they scale, and a throttle here costs
  a check. 2 + 1 + 2 = 5. `tests/test_checker.py` checks the sum, that the trigger's maximum stays
  2, and that it is below the reserved concurrency.
- **No one MAY invoke the checker by hand any other way**, such as from the console or the CLI
  while `check-run.yml` runs: a second invocation by hand could take the trigger's slot.
- **The account's Lambda concurrency limit MUST leave room for the reservations**: Lambda refuses a
  reservation that would leave less than its minimum unreserved, so on an account whose limit is
  still the new-account default of 10 the deploy fails. This story reserves 5 more than before:
  the checker's 4 more, from 1 to 5, and the dispatcher's 1. `aws lambda get-account-settings`,
  run with the owner's own credentials, shows the limit in `AccountLimit.ConcurrentExecutions`; a
  low one is raised through Service Quotas before the deploy (D3).
- **A failed invocation releases its message at once** (D117): before it returns its error, a
  check whose outcome is `error`, or a refusal of the event or the configuration, the checker sets
  the message's visibility to 0 with `ChangeMessageVisibility` on its receipt handle. SQS then
  hands it out at its next poll, and with `maxReceiveCount` 1 moves it to the dead-letter queue,
  so the line's later messages wait seconds, not the 5,400 they would behind a message the
  trigger left invisible, as a FIFO group does. **A release that fails is logged by its AWS error
  code alone and the invocation still fails**; the receipt handle is never logged. An outcome the
  checker reports, such as a failed read, is not a failure and releases nothing.
- **An invocation that dies without returning, such as on its 900-second timeout, releases
  nothing**: its message holds its line's group for the visibility timeout, up to 90 minutes, and
  then goes to the dead-letter queue. The other line is not held. The 5,400 seconds stay, so that
  a message is never handed out again while its check may still run.

#### Its timeout

**The function's timeout is 900 seconds, Lambda's longest, a constant**: it checks one search an
invocation, so its timeout is the slower line's read, the store's calls for that search and
headroom, and does not grow with the number of searches. Lambda then never cuts off a read before
the adapter itself gives up (`app_stack.py` shows the sum):

| Part | Seconds |
| --- | --- |
| Celebrity's read of one search: at most 5 pages in turn (D57), each up to two 15-second windows, as the probe's | 150 |
| Norwegian's read of one search: its 780-second deadline (D89), before which the adapter stops unless a request's two 15-second windows are left | 780 |
| The slower line's read | 780 |
| The store's calls for the search | 60 |
| Once for the invocation: the start, the clients and the answer | 30 |
| In all, inside the 900-second timeout | 870 |

- **The store's 60 seconds**: a check makes a few calls for its search and about five for each
  sailing it reads, its id item's read among them, plus one for each change and two for each
  sailing listed for the first time, its id's lookup and id item (E0.8-T06-S01, D143). **Every
  call is bounded by the client the function builds**: it connects within 3 seconds, an attempt
  takes at most 5, and a call at most 15 with at most 3 attempts, the SDK's standard retry, waits
  included. A call within the region takes tens of milliseconds, so 60 seconds holds about a
  thousand calls, and still four at their full 15. **It is not sized for every call at its
  worst**: the check item is written last and is the commit point (D66), so a check cut off in its
  writes is finished by the next one, and running out costs that search its check for the day,
  never a duplicate or a lost version.
- **`tests/test_checker.py` pins the arithmetic against the crates' own constants**: the
  transports' 15-second timeout in `celebrity` and `norwegian`, `MAX_PAGES` in `celebrity`,
  `DEADLINE` (780 seconds) and `REQUEST_ALLOWANCE` (30) in `norwegian`, and `DYNAMODB_CALL_TIMEOUT`
  in `checker-lambda`. A change to any of them fails the tests until the sum here is changed too.
- **`check-run.yml`'s read timeout, 960 seconds, MUST be longer than the function's 900**, and
  each job's 25 minutes longer still. `tests/test_rehearsal_and_history.py` checks both in the
  workflow file.

#### The dispatcher's timeout

**The dispatcher's timeout is 900 seconds, Lambda's longest**: it reads the watches, one `Query` a
page, and sends a batch of 10 a call, each call bounded at 15 seconds as the checker's are, and
the watches are not configuration, so no sum bounds every run. **Terry's instance makes 2 calls**,
one page of watches and one batch of his two searches: 30 seconds at their full 15, and 60 with 30
for the start, the clients and the answer. 900 seconds holds 58 calls at their full 15, one page
of watches and 57 batches, 570 searches, and thousands at the tens of milliseconds a call takes
within the region. `tests/test_checker.py` pins the figures against the crate's `BATCH_SIZE`.

#### The day's times

**One of the instance's values sets the day's times** ("The instance's values"); it has no
default:

| Key | `instance.example.json`'s | Holds |
| --- | --- | --- |
| `checkerScheduleTime` | `09:30` | The UTC time of day the dispatcher runs, as `HH:MM`, from `00:00` to `11:45` |

- **The notifier's backstop runs at 12:00 UTC, fixed** ("The notifier and SES's identity"): it
  decides the day when the last check did not, such as when a check failed or the day's queue was
  left unfinished.
- **Synthesis MUST refuse a `checkerScheduleTime` later than 11:45**, so that the dispatch is at
  least 15 minutes, one checker's timeout, before the backstop, and every check and the backstop
  fall in one UTC day (D101). Each line's checks run one after another, so a line with many
  searches MAY still be checking at 12:00; the last check then finds the day decided, and its
  changes reach the next day's summary.
- **Synthesis MUST refuse a time that is not `HH:MM`**, such as `9:00`, `24:00` or `10:00Z`.
- **A `checkerSearches` key is no setting any more**, and is ignored if set.

`itinerarywatch_infra/searches.py`, which mirrors each line's URL rules in Python, is no longer
used by synthesis; its tests still run each line's table of cases, `fixtures/celebrity/search-urls.json`
and `fixtures/norwegian/search-urls.json`, against it.

#### `check-run.yml`

**`.github/workflows/check-run.yml` invokes the checker by hand (E0.4-T04-S01, E0.5-T03-S01,
E0.7-T04-S01)**, through `itinerarywatch-github-history` ("The rehearsal and the history
function"), and writes each search's outcome to its job's summary.

- **Its first job lists the day's searches by invoking the checker with `{"list": "searches"}`**,
  so that the role stays one that MAY only invoke functions, and the run makes no cruise line's
  request and reads no configuration from the commit. Each id MUST be 64 lowercase hexadecimal
  digits, or nothing is checked; more than 256 searches, GitHub's most jobs in a matrix, fails the
  run with nothing checked; and a day with no search runs no `check` job.
- **It invokes the checker once for each of the day's searches a run, `{"searchId": "<id>"}`, one
  after another and never two at once, synchronously, with the AWS CLI's retries off**, so that a
  search is never read twice by one run (D57). A matrix of one job a search, `max-parallel: 1`,
  `fail-fast: false`, invokes each in the order of its id, each job assuming the role afresh, so
  that no invocation outlives the role's one-hour session and no job meets GitHub's 6-hour limit.
  **A failed search does not stop the later ones**: each is invoked, and the run fails after every
  search was tried.
- **A run by hand does not claim the search's attempt, counts toward the day being done, and never
  invokes the notifier** (D108): the backstop decides a day a run by hand completes. A search
  already checked that UTC day, by the queue or an earlier run, is refused as `already_checked`,
  with no request made. **A re-run is refused only for a search whose check was written that day**,
  a read or a failed read (D9): **a search whose outcome was `error` has no check, so a re-run
  reads it from its cruise line again**, a second live read that day, which MUST be counted as a
  run wherever runs are limited, as a story's are.
- **Each check's answer holds its search's URL**, which the job summary and the log show, as every
  run before E0.7-T04-S01 did; the listing holds none.

#### The policy widening (D47)

**The execution policy and the boundary are widened for the queues and the trigger**, in this same
change, and **Terry MUST apply both new versions before the deploy** ("Changing a policy later").
The functions, log groups, roles and schedule are of kinds the checker and the notifier already
have, so they needed no widening. `tests/test_policies.py` lists every call CloudFormation makes for
them and checks each.

- **`Queues`, in `itinerarywatch-cfn-exec-2`**: `sqs:CreateQueue`, `sqs:DeleteQueue`,
  `sqs:GetQueueAttributes`, `sqs:GetQueueUrl`, `sqs:SetQueueAttributes`, `sqs:ListQueueTags`,
  `sqs:TagQueue` and `sqs:UntagQueue` on `arn:aws:sqs:us-east-2:*:itinerarywatch-*`: every action
  `AWS::SQS::Queue`'s create, read, update and delete handlers list in CloudFormation's registry
  schema for `us-east-2` (`aws-sqs-queue.json` in
  <https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip>, read
  2026-12-04). The list handler's `sqs:ListQueues` is left out, as the tables' `ListTables` is. No
  message action is allowed: CloudFormation never sends or receives.
- **`EventSourceMappingCreate`**: `lambda:CreateEventSourceMapping`, which takes no resource ARN, on
  `*`, only in `us-east-2` and only when `lambda:FunctionArn` is an `itinerarywatch-*` function.
- **`EventSourceMappingsOwned`**: `lambda:UpdateEventSourceMapping` and
  `lambda:DeleteEventSourceMapping` on `event-source-mapping:*` in `us-east-2`, only when
  `lambda:FunctionArn` is an `itinerarywatch-*` function.
- **`EventSourceMappings`**: `lambda:GetEventSourceMapping`, `lambda:ListTags`,
  `lambda:TagResource` and `lambda:UntagResource` on `event-source-mapping:*` in `us-east-2`, with
  no condition. **A known gap, which SHOULD be narrowed after the first deploy**: the Service
  Authorization Reference lists `lambda:FunctionArn` for `GetEventSourceMapping` too, and
  `TagResource`, `UntagResource` and `ListTags` take tag keys, so these calls could be held to the
  project's functions or tags. They are left unconditioned for this deploy because a wrong
  condition fails the deploy, and they show or tag a mapping, change no function and invoke
  nothing. `AWS::Lambda::EventSourceMapping`'s handlers list these and
  `lambda:ListEventSourceMappings`, left out, and `kms:` actions for a filter criteria's key, which
  the mapping does not use and which are not allowed.
- **`QueueMessages`, in the boundary**: `sqs:SendMessage`, `sqs:ReceiveMessage`,
  `sqs:DeleteMessage`, `sqs:ChangeMessageVisibility` and `sqs:GetQueueAttributes` on
  `arn:aws:sqs:us-east-2:*:itinerarywatch-*`, what the dispatcher's and the checker's roles use;
  no queue change.
- **The checker's old schedules and their role are deleted by the deploy**, under `Schedules`,
  `Roles` and `RolesWithBoundary`, which `tests/test_policies.py` still checks.

### The rehearsal and the history function (E0.4-T03-S02, D66)

- **`itinerarywatch-rehearsal` is a Rust Lambda function**, built from `crates/rehearsal-lambda`
  with `cargo lambda build --release --arm64 --bin rehearsal-lambda --locked`, on `provided.al2023`
  on arm64, with 256 MB and a 150-second timeout. **Its payload MUST be `{"step": n}`, `n` from 1
  to 4**, and it refuses any other. Each step is one check of each of two fixed rehearsal
  searches, Celebrity's and Norwegian's (E0.6-T01-S04), read from recorded Celebrity responses and
  derived Norwegian ones compiled into it, **with no request to any cruise line**, on a simulated
  UTC day, into `itinerarywatch-rehearsal`; step 1 empties that table first.
  `crates/README.md` says what it returns, and what a step run out of order or twice does.
- **Its reserved concurrency is 1**, since two steps at once would race on its one table, and, like
  the checker's, it needs the account's concurrency limit to leave room for it. **It has no
  environment**: its table and its search are fixed in its crate.
- **`rehearsal-run.yml` invokes it synchronously (`RequestResponse`)**, so Lambda never retries a
  step; were it ever invoked asynchronously, its own two retries are off too
  (`AWS::Lambda::EventInvokeConfig`, `MaximumRetryAttempts` 0), so that a step runs once a call.
- **Its execution role, `itinerarywatch-rehearsal-execution`, MAY read, write and delete the
  rehearsal table's items and write its own log group, and nothing else**: one inline policy
  allows `dynamodb:DeleteItem`, `dynamodb:GetItem`, `dynamodb:PutItem`, `dynamodb:Query` and
  `dynamodb:Scan`, every call `store::DynamoStore` makes, on `itinerarywatch-rehearsal` alone, and
  another `logs:CreateLogStream` and `logs:PutLogEvents` on its log group. **It cannot reach the
  data table.**
- **`itinerarywatch-history` is a Rust Lambda function**, built from `crates/history-lambda` with
  `--bin history-lambda`, with 256 MB and a 900-second timeout. **It only reads**: each configured
  search's checks, listings and changes, and each listed sailing's versions, from
  `itinerarywatch-data`. **Its environment is the checker's table, `ITINERARYWATCH_TABLE`, and
  nothing else**: it reads the searches from the watches (E0.7-T02-S02), at most 10 a page. Its
  payload is `{}`, the first page, or `{"after": "<id>"}`, the page after that search's id, and its
  answer's `next` names the next page's `after`, or is `null`. It has no reserved concurrency,
  since two reads cannot race, and `history-show.yml` invokes it synchronously, a page at a time.
- **Its execution role, `itinerarywatch-history-execution`, MAY call `dynamodb:Query` on the data
  table and write its own log group, and nothing else**: every read it makes is a `Query`, which
  the `history-view` crate's test pins.
- **Each has its own log group, `/aws/lambda/<name>`, made by the stack** with a 30-day retention,
  and deleted with the stack.
- **`itinerarywatch-github-history` is the role `rehearsal-run.yml`, `history-show.yml`,
  `check-run.yml`, `summary-run.yml` and `deploy.yml`'s `sailing-ids` job assume.** Its trust
  policy is the probe invoker's exactly: GitHub's OIDC provider, referenced and not created, main's
  immutable subject and `sts.amazonaws.com`, both with `StringEquals`, no wildcard, and sessions of
  one hour at most.
  **Its one permission is `lambda:InvokeFunction` on the checker's, the rehearsal's, the history
  function's, since E0.6-T03-S01 the notifier's and since E0.8-T06-S01 the sailing ids'
  backfill's ARNs, and nothing else.** The probe's role is
  unchanged.
- **All three roles carry `itinerarywatch-boundary`**, which already allows what each uses
  (`TableData`, which holds `dynamodb:Scan`, `WriteLogs` and `InvokeFunctions`), and the tag
  `project: itinerarywatch`. `tests/test_rehearsal_and_history.py` pins every statement.

#### Their timeouts

**Neither makes a request, so each timeout is its `DynamoDB` calls**, each bounded by the client
`crates/checker-lambda` builds, 15 seconds a call with its retries (`app_stack.py` shows the sums):

| Part | Rehearsal | History |
| --- | --- | --- |
| Step 1 empties the table: one `Scan` page and a `DeleteItem` for each of its about 50 items, 16 of them 8 sailings' ids and their lookups since E0.8-T06-S01 | 30 | Not done |
| Each search's check, as the checker's store budget for one search | 60 for each of its 2 searches | Not done |
| A search's history: 3 queries and one for each sailing it listed | 30 for each of its 2 searches | 30 for each of a page's at most 10 searches |
| Once: the start, the client and the answer | 30 | 30 |
| A margin above that sizing, the architect's call | 60 | None |
| In all | 300 | 330, inside 900 |

- **Each 30 seconds holds two calls at their full 15**, and hundreds at the tens of milliseconds a
  call takes within the region. Running out costs a step its answer, never the history: a check cut
  off is finished by the next (D66), and step 1 MAY be run again.
- **Since E0.6-T01-S04 a rehearsal step checks two searches**, Celebrity's and Norwegian's, and
  shows both searches' history, and step 1 empties about 9 items more (Norwegian's search, 4
  checks, 1 listing, 1 change and 2 versions). Sized for two searches, a step is
  30 + 2 × 60 + 2 × 30 + 30 = 240 seconds, and **the architect set the timeout to 300 seconds**, a
  60-second margin above that sizing. `tests/test_rehearsal_and_history.py` pins the figures.
- **The history function's timeout is Lambda's longest, 900 seconds**, a page's 330 seconds with
  room to spare, so that it is one constant however many searches the watches hold (E0.7-T04-S01),
  and **each workflow's read timeout MUST be longer than its function's**: `rehearsal-run.yml`'s
  is 330 seconds and `history-show.yml`'s 960, which `tests/test_rehearsal_and_history.py` checks
  in the workflow files, with `check-run.yml`'s ("The day's checks"). **`history-show.yml` invokes
  it once a page, `{}` and then `{"after": "<next>"}`, while `next` is not `null`**, and stops,
  failing, when a `next` is not an id after its page's own `after`. It shows every search the
  watches hold, Norwegian's included, page by page; its one job's 60 minutes are the role's
  one-hour session.
- **Each of the three workflows writes its function's answer to its job summary through
  `scripts/history_summary.py`**, in its `check`, `rehearsal` or `history` mode, with every date
  and time in D67's format, such as `2026-12-01 10:00am UTC`, and fails when the answer is not
  its function's shape. `tests/test_history_summary.py` tests each mode.

#### No policy change for them

**The execution policy and the boundary needed no widening.** Every resource is of a kind the probe
and the checker already have: functions with a reserved concurrency and an asynchronous
invocation's settings (`Functions`), log groups (`LogGroups`), and roles with inline policies and
the boundary (`RolesWithBoundary`, `Roles`), all named `itinerarywatch-*`. At run time the boundary's
`TableData` allows `dynamodb:Scan` on `table/itinerarywatch-*`, and its `InvokeFunctions` allows
`lambda:InvokeFunction` on `function:itinerarywatch-*`.

### The notifier and SES's identity (E0.6-T03-S01, D96, D100)

- **`itinerarywatch.com` is SES's domain identity**, `AWS::SES::EmailIdentity`, which the stack
  creates in `us-east-2` with Easy DKIM: SES makes a 2,048-bit key pair (`RSA_2048_BIT`), signs
  every email from the domain with it, and gives three CNAME records, which verify the domain once
  they are in its DNS ("After the notifier's first deploy"). **No custom MAIL FROM domain and no
  configuration set are used**, as the epic says. It carries the tag `project: itinerarywatch`,
  on the resource itself, which the execution policy requires to create it and to change it (D47);
  no send depends on it (D102).
- **The stack's six outputs are the three DKIM records**: `DkimRecord1Name` and
  `DkimRecord1Value` to `DkimRecord3Name` and `DkimRecord3Value`, each record's name and the target
  its CNAME points to, from the identity's `DkimDNSTokenName<n>` and `DkimDNSTokenValue<n>`.
- **`itinerarywatch-notifier` is a Rust Lambda function**, built from `crates/notifier-lambda` with
  `cargo lambda build --release --arm64 --bin notifier-lambda --locked`, on `provided.al2023` on
  arm64, with 256 MB and a 900-second timeout. **Its payload MUST be exactly `{}`, the day's run,
  or `{"rehearsal": n}`, `n` from 1 to 4**, and it refuses any other before anything is read or
  sent; `crates/README.md` says what each does and what it returns.
- **Its environment is the checker's table, the sender and the web app's origin**:
  `ITINERARYWATCH_TABLE`, `itinerarywatch-data`; `ITINERARYWATCH_SENDER`, the instance's
  `emailSender`; and `ITINERARYWATCH_WEB_ORIGIN`, its
  `webOrigin`.
  It reads the day's searches from the watches (E0.7-T02-S02).
- **`ITINERARYWATCH_WEB_ORIGIN` is `webOrigin`, the origin the API's CORS allows**, set since
  E0.8-T03-S02, the story that made the sailing's history page: with it, each summary links every
  sailing to `<webOrigin>/sailings/<id>`, the id read from the data table's id item, and leaves a
  sailing with none unlinked (`crates/README.md`, D124, D143). **A malformed
  value fails every run of the notifier** (D124, 2), so **synthesis MUST refuse any `webOrigin`
  that is not `https://` and a lowercase domain name of two or more labels**, ASCII only, the last
  label starting with a letter, with no port, path, query, fragment, trailing slash or whitespace.
  That refuses every shape `summary::WebOrigin::parse` refuses, and more; `tests/test_notifier.py`
  checks each refused shape, and that the instance's value is the one the function is given.
  **`webOrigin` MUST also be `https://` and the instance's `domain`**, which the web app is served
  at, or synthesis stops. **The
  change needs no IAM change**: CloudFormation sets a function's variables with
  `lambda:UpdateFunctionConfiguration`, which `itinerarywatch-cfn-exec`'s `lambda:Update*` holds
  (D47).
- **Its reserved concurrency is 1.** Two runs at once are safe, since every watch's day and the
  owner's are claimed with a conditional write, but SES's sandbox sends at most one email a
  second, and a run sends its emails one after another. **So `summary-run.yml` invoked while the
  schedule's run is going is refused by Lambda**, and its job fails, to be run again; the
  schedule's own invocation is asynchronous, and Lambda keeps a throttled one and tries it again
  for up to 6 hours, so a manual run never loses it. Like the checker's, it needs the account's
  concurrency limit to leave room for it.
- **Its asynchronous invocation's retries are off** (`AWS::Lambda::EventInvokeConfig`,
  `MaximumRetryAttempts` 0), so that a run that failed is looked at before another sends.
- **Its log group, `/aws/lambda/itinerarywatch-notifier`, is made by the stack** with a 30-day
  retention, and is deleted with the stack. No line of it holds an address, a body or a failure's
  detail (`crates/notifier-lambda`).
- **Its execution role, `itinerarywatch-notifier-execution`, MAY read and put the tables' items,
  send email from the sender, and write its own log group, and nothing else**, in three inline
  policies:
  - **`ReadWriteWatches`**: `dynamodb:GetItem`, `dynamodb:Query` and `dynamodb:PutItem`, the three
    calls the notifier makes through `store::DynamoStore`, on `itinerarywatch-data` and
    `itinerarywatch-rehearsal`. `GetItem` reads the owner, a day's check, a version, a day's claim
    and a search's alert state; `Query` reads the watches and a search's changes; `PutItem` writes
    a day's claim, its result and an alert state. **It deletes and scans nothing**, which
    `tests/test_notifier.py` checks in the store's source. A day's run uses the data table alone; a
    rehearsal reads the owner from the data table and its claims and states are in the rehearsal's.
  - **`SendFromTheSender`**: `ses:SendEmail` on the domain's identity and on
    `identity/*@*`, the account's address identities, which no domain identity's name matches, on
    the condition that `ses:FromAddress` is the sender. **The address identities are there for
    SES's sandbox**: SES's sandbox sends only to verified addresses, and its developer guide says
    its restrictions "will prevent the implementation of some of these policies"
    (<https://docs.aws.amazon.com/ses/latest/dg/control-user-access.html>) without saying which, so
    the role is allowed to send through each recipient's own identity too, in case SES checks it.
    **The condition holds it to the sender as the From**, so it sends from no other identity. It
    MAY be cut to the domain's identity once the account leaves the sandbox, in v1.0.
  - **`WriteOwnLogs`**: `logs:CreateLogStream` and `logs:PutLogEvents` on its log group.
- **Its schedule, `itinerarywatch-notifier-daily`, runs it once a day as the day's backstop, at
  12:00 UTC, fixed** (D112, E0.7-T04-S01): `cron(0 12 * * ? *)` in `UTC`, at least 15 minutes
  after the dispatcher, whose time synthesis holds to 11:45 or earlier, and in the same UTC day as
  every check (D101). The day's last check invokes the notifier as soon as the day is done; the
  backstop decides the day when no check did. **It has no flexible window (`OFF`) and
  no retry (`MaximumRetryAttempts` 0)**, its input is the constant `{}`, and it is in the `default`
  group. It does not depend on any check having run: a search with no check that day counts as
  not checked (D96).
- **Its one role, `itinerarywatch-notifier-schedule`, MAY invoke the notifier and nothing else**,
  and only `scheduler.amazonaws.com` MAY assume it, on the condition that `aws:SourceAccount` is the
  stack's own account, as the dispatcher's schedule's role.
- **Both roles carry `itinerarywatch-boundary`** and the tag `project: itinerarywatch`.
- **`itinerarywatch-github-history` MAY invoke the notifier too**, for `summary-run.yml` ("The
  rehearsal and the history function").

#### The notifier's timeout

**The notifier makes no request to a cruise line, so its time is its calls**, each bounded by the
checker's constants: 3 seconds to connect, 5 an attempt, at most 3 attempts, 15 a call in all, for
`DynamoDB` and SES's `SendEmail` alike (`crates/notifier-lambda`, `ses.rs`). A run makes at most:

| Part | Calls |
| --- | --- |
| The owner, read once | 1 |
| The watches, listed twice (D112): once for the day's searches and once to decide each watch, one `Query` a call for each page of them | 2 × 1 a page |
| Each configured search's alert: its state and its check read, its new state put | 3 a search |
| The owner's day: its claim and the read of a lost one, the one email, and its result read, put and read again | 6 |
| Each watch: for each of its searches, at most one a line (D2), its check and its day's changes read; its claim and the read of a lost one; its result read, put and read again | 2 × 2 + 2 + 3 = 9 a watch |
| Each change of the day: the two versions it names | 2 a change |
| Each recipient of a watch with a summary: one `SendEmail` | 1 a recipient |

- **The watches, their recipients and the day's changes are not configuration**, so no sum bounds
  every run, and **the timeout is Lambda's longest, 900 seconds**, as the checker's and the history
  function's are. Terry's instance, with two searches and one watch, makes 1 + 2 + 2 × 3 + 6 + 9 =
  24 calls before its sends and version reads: 360 seconds at the full 15 each, and 390 with 30 for
  the start, the clients and the answer, which leaves 510, 34 more calls at their full 15, for the
  sends and version reads. A call within the region takes tens of milliseconds, so 900 seconds
  holds thousands. `tests/test_notifier.py` pins the sum.
- **Running out costs a watch's day, never a duplicate**: a watch is claimed before its sends, so
  one cut off after its claim is reported as a claim with no result and never sent again by itself
  (D96), and one never reached stays unclaimed, for a later run that day, such as
  `summary-run.yml`'s.
- **`summary-run.yml`'s read timeout, 930 seconds, MUST be longer than the function's 900**, and its
  job's 20 minutes longer still; `tests/test_rehearsal_and_history.py` checks both.

#### `summary-run.yml`

**`.github/workflows/summary-run.yml` runs the notifier by hand**, through
`itinerarywatch-github-history`, as the other workflows that invoke a function do: on `main` only,
by `workflow_dispatch`, with no `environment:`, the account id masked, and one synchronous
invocation with the AWS CLI's retries off.

- **Its one input is the run**: `day`, the day's run, which sends each v0.6 watch's recipients, and
  each owned watch's owner, exactly as the schedule's run does, or a rehearsal step, `1` to `4`,
  which sends to the owner only and is run after `rehearsal-run.yml`'s same step. It is checked
  before any AWS step.
- **It MUST NOT print an address, an email's body or a failure's detail anywhere** (D92): the
  answer is not printed to the log and no raw JSON is written to the job summary, unlike
  `rehearsal-run.yml`; an `error` field's text, which holds SES's or the store's words, is never
  shown, only that there was one; and a function error is named by its kind, `Handled` or
  `Unhandled`, alone, its answer not shown.
- **Its job summary is `scripts/history_summary.py summary`**: the UTC day and the run, each
  watch's position, id, outcome, subject and sends by recipient position, each search's decision,
  state, reason and alert, and the owner's email's outcome, subject, count of alerts and send,
  with every id, reason and subject from the answer shown as inline code, so that no Markdown,
  link or HTML in a watch's title is rendered, and any `@` word in it hidden.
  `tests/test_history_summary.py` tests it on an answer `crates/notifier-lambda` pins.
- **The job MUST fail** when the role cannot be assumed, the function errs, its answer is not the
  notifier's or not for the run chosen, or any part of the run failed: a watch or a search with an
  error, a send that failed, or the owner's email with an error or a failed send. It fails after
  writing the summary, with a fixed message, so that the summary shows which part. A watch's day
  claimed before with no result, and no owner stored, are warned of and do not fail it.
- **A run MAY be repeated**: every watch's day and the owner's are claimed once a UTC day, so a
  second run that day sends nothing and shows what the first decided. **It does not resend a send
  that failed**: the watch's day stays `sent` with its failed sends.
- **A day run MUST NOT be made between 12:00am UTC and that day's last check**: it decides a day
  with no checks, alerts the owner for every search as not checked, and claims the day, so the
  day's last check and the 12:00pm UTC backstop decide nothing new (`docs/runs/v0.6-summaries.md`, "Surprises").

#### The notifier's first run

**The schedule's first run after the notifier's first deploy was the next 10:30am UTC**, its time
until E0.7-T04-S01 moved it to 12:00pm UTC. With no watch item and no
owner item in `itinerarywatch-data` yet, it answers, exactly:

- **No watch**: `watches` is empty, since the `Query` of `WATCHES` finds none, and nothing is
  claimed or sent.
- **Each configured search decided for the owner's alert**, with no write: a search read that day
  is `healthy` with no alert, and one whose check failed, or that has no check that day, is
  `failing` with its reason and `started_failing`.
- **The owner's email `no_owner`**: no owner is stored, so no alert is sent, the owner's day is not
  claimed, and **no search's alert state is stored**.

**So the run writes no item at all.** A search that was failing is decided again from no state on
the next run, so its first alert is not lost once the owner is stored. `summary-run.yml` for the
day shows the same, with a warning that no owner is stored.

**The first scheduled run came after both items were in place.** On 2026-12-02 at 10:30am UTC it
decided Terry's watch `jan-2028-caribbean` quiet, with no change and nothing sent,
and both searches healthy, with no alert and the owner's email quiet; the architect's
`summary-run.yml` for the day then showed each item claimed before. It is recorded in
[`docs/runs/v0.6-summaries.md`](../docs/runs/v0.6-summaries.md), "The notifier's scheduled run".

#### No policy change for the notifier

**The execution policy and the boundary needed no widening.** `tests/test_policies.py` lists every
call CloudFormation makes for the notifier's resources and the identity, and checks each:

- **The function, its asynchronous invocation's settings, its log group, its two roles and its
  schedule** are of the checker's five types with the checker's settings, named
  `itinerarywatch-notifier*`, so the checker's list, made the notifier's, is allowed under
  `Functions`, `LogGroups`, `RolesWithBoundary`, `Roles`, `PassRoles` and `Schedules`.
- **`AWS::SES::EmailIdentity`'s handlers**, from CloudFormation's registry schema for `us-east-2`
  (`aws-ses-emailidentity.json` in
  <https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip>): create calls
  `ses:CreateEmailIdentity`, allowed by `EmailCreate` only with the project tag in the request, and
  `ses:PutEmailIdentityMailFromAttributes`, `ses:PutEmailIdentityFeedbackAttributes`,
  `ses:PutEmailIdentityDkimAttributes`, `ses:TagResource` and `ses:UntagResource`, allowed by
  `EmailOwned` only on an identity tagged `project: itinerarywatch`, which it is from its create,
  since its schema tags on create (`tagOnCreate`). **`ses:TagResource` MUST be in `EmailOwned`**
  as well as in `EmailCreate`: the create handler tags the identity again after creating it, with
  tags its create request did not carry, and the first deploy was refused without it (D101); and
  `ses:GetEmailIdentity` and `ses:ListTagsForResource`, allowed by
  `EmailRead` with no condition. Read calls the last two; update calls the same `Put*` calls,
  `ses:PutEmailIdentityConfigurationSetAttributes` and `ses:PutEmailIdentityDkimSigningAttributes`
  too, under `EmailOwned`; delete calls `ses:DeleteEmailIdentity`, under `EmailOwned`. The list
  handler's `ses:ListEmailIdentities` is never called by a deploy, and is left out, as the tables'
  `ListTables` is.
- **At run time** the boundary's `TableData`, `WriteLogs` and `InvokeFunctions` allow what the
  roles use, and its `SendEmail` allows `ses:SendEmail` through any identity in `us-east-2`, with
  no tag condition: **SES does not give IAM an identity's tags when it authorizes a send**, so the
  tag condition it first had refused the notifier's first send, on the tagged domain identity
  (D102). The role's `SendFromTheSender` holds it to the sender.

### The API (E0.7-T04-S02, D104, D106, D111, D113, D115, D116)

**`itinerarywatch-api` is v0.7's API, behind an API Gateway HTTP API** (`itinerarywatch_infra/api.py`,
which `app_stack.py` calls with the data table and the checks queue).

- **The HTTP API, `itinerarywatch-api`**, uses payload format 2.0, with one route, `$default`, to
  one Lambda integration: the function routes every path itself (`crates/api-lambda`), and
  answers the CORS preflight itself (D127). **It has no authorizer**, since the function checks
  Clerk's token itself (D106), and **no CDN** (D104). Its default `execute-api` endpoint is
  switched off (`DisableExecuteApiEndpoint`), so it is reached only through its custom domain.
- **CORS is API Gateway's own configuration** (E0.8-T01-S01), on the HTTP API, for the web app at
  `webOrigin`, `https://itinerarywatch.com` (`web/README.md`): that one origin; the methods `GET`,
  `POST`, `PATCH` and `DELETE`; the headers `Authorization` and `Content-Type`; no credentials,
  since the token is a header and never a cookie (D106); and a preflight `max-age` of 86,400
  seconds. **AWS documents that, once CORS is configured, API Gateway adds the configured headers
  to each answer from the integration, and ignores an integration's own CORS headers**
  (<https://docs.aws.amazon.com/apigateway/latest/developerguide/http-api-cors.html>); the function
  sets none. `tests/test_api.py` pins the configuration, and that the crate sets no
  `Access-Control-` header.
  - **The function answers the preflight: `OPTIONS` on every path it routes is a `204` with no
    body** (D127, E0.8-T01-S01's third PR), before authentication and before its 405, reading no
    token, no store, the history's included, and no queue, with `Cache-Control` and no `Allow` or
    CORS header of its own. **API Gateway adds the CORS configuration's headers to that `204`**, as
    it does to every answer from the integration, `Access-Control-Max-Age: 86400` among them, so a
    browser caches the preflight for up to a day, as each browser's own cap allows. **Browsers cap
    that age**, Chromium at 2 hours, WebKit at about 10 minutes and Firefox at 24 hours, **and keep
    the cache per URL**, so each watch's and each sailing's path has a preflight of its own. **A
    preflight can therefore invoke the function, and meet a cold start (#74), far more often than
    once a day.** A path the function does not route is its one 404, `OPTIONS` included.
  - **Why the function, and not API Gateway, answers it.** The same AWS page says `$default`
    catches every method, `OPTIONS` included, so API Gateway forwards a preflight to the function.
    **After S01's first deploy, one preflight from the host at 9:24:21pm EST on 2026-12-05**,
    `OPTIONS /watches` with `Origin: https://itinerarywatch.com`, `Access-Control-Request-Method:
    POST` and no token, **was answered `405` with `Allow: GET, POST` by the function**, with API
    Gateway's CORS headers added (PR #83's comment). PR #84 then added an `OPTIONS /{proxy+}` route
    with no integration, which AWS does not document. **After its deploy, at 9:53:10pm EST on
    2026-12-05, the same preflight was still the function's `405`**, with
    `access-control-allow-origin: https://itinerarywatch.com`, `-methods`, `-headers` and
    `-max-age: 86400` added, and an `OPTIONS /watches` with no `Origin` the same `405` with no CORS
    header (PR #84's comment). **The route with no integration did not stop `OPTIONS` reaching the
    function**, so it is removed, and the stack's only route is `$default` again. A browser
    refuses a preflight that is not `2xx`.
  - **This deploy makes two calls for it**: CloudFormation removes PR #84's route with
    `DeleteRoute` ("The preflight's route is removed with no policy change", below), and updates
    the function's code, as every deploy that changes `crates/api-lambda` does.
  - **After its deploy, one preflight from the host MUST answer `204`** with
    `access-control-allow-origin: https://itinerarywatch.com` (D127).
- **Its one stage, `$default`, deploys every change itself and is throttled to 10 requests a
  second, with bursts of 20**, for every route. That throttle is the API's guard on cost: a request
  over it is API Gateway's 429, which invokes nothing.
- **The custom domain is the instance's `apiDomainName`**,
  **made only when its `apiCertificateId` is not `null`** (D115): a regional domain name with TLS
  1.2, the instance's certificate imported by the ARN the stack builds from its own account and
  region, and an API mapping to `$default`. **The id MUST be the UUID after `certificate/` and
  never an ARN**, which holds the account id (D92); synthesis refuses anything but a lowercase UUID
  or `null`. **With `null` the stack makes the API with no domain**, deployed and unreachable.
- **With the domain, the stack has two outputs more**: `ApiDomainName`, the domain, and
  `ApiDomainTarget`, its regional target, `d-<id>.execute-api.<region>.amazonaws.com`, which the
  CNAME points at. **Neither holds the account id.** `deploy.yml` reads both to write the CNAME
  (D116, "Deploys").
- **`itinerarywatch-api` is a Rust Lambda function**, built from `crates/api-lambda` with
  `cargo lambda build --release --arm64 --bin api-lambda --locked`, on `provided.al2023` on arm64,
  with 256 MB and a 25-second timeout ("The API's timeout"). API Gateway invokes it synchronously,
  so Lambda's asynchronous retries never apply to a request; **its warming schedule invokes it
  asynchronously, and Lambda's two retries of a failed ping are turned off**
  (`MaximumRetryAttempts` 0, "The warming schedule", below).
- **It has no reserved concurrency.** The stage's throttle bounds what reaches it, and a
  reservation would take from the account's unreserved pool, which agentspace shares (D46), only to
  turn requests the throttle lets through into 500s. The checker's and the notifier's reservations
  are about a run's side effects; a request's are each conditioned writes (D108, D111).
- **Its environment is five variables** (`crates/api-lambda`, `config_from`):
  `ITINERARYWATCH_TABLE`, the data table; `ITINERARYWATCH_CLERK_ISSUER`,
  `ITINERARYWATCH_CLERK_PUBLIC_KEY` and `ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES`, from the
  instance's `clerkIssuer` and `clerkPublicKey` and the context key `clerkAuthorizedParties`; and
  `ITINERARYWATCH_QUEUE_URL`, the checks queue's URL. **Each is configuration, not a secret** (D3),
  and no Clerk secret key is set. **No Clerk publishable key is set either** since E0.8-T04-S01
  (D139): only v0.7's demo page read it. The instance's `clerkPublishableKey` is the web app's, and
  synthesis only checks that it names the instance's `clerkFrontendApiOrigin`. **The public key is
  the PEM text itself, with its newlines** (D111), which `tests/test_api.py` checks byte for byte
  against `instance.example.json`'s, the file `crates/api-lambda`'s own test parses too. **Synthesis
  checks the five together against Lambda's 4 KB of variables**, with the queue's URL measured at
  its deployed length, and refuses a value of the wrong shape, as the crate would at start.
- **The authorized parties default to the web app's origin alone**, `["<webOrigin>"]` (E0.8-T04-S01,
  D120 9, D139). The API's own origin was the second until then, since v0.7's demo page was served
  from it (D106); **the API serves no page now**, so no page of its own asks Clerk for a token, and
  a token minted for that origin is refused. **`GET /` on the API answers its one 404**, as every
  path no route has does (D113), `OPTIONS` included. `clerkAuthorizedParties` MUST still be a
  non-empty JSON list of origins, or synthesis stops, as the function refuses an empty or malformed
  one at start. `crates/api-lambda`'s test reads the default's one origin from
  `instance.example.json`.
- **`ITINERARYWATCH_QUEUE_URL` is the checks queue's URL**, `itinerarywatch-checks.fifo`, which
  the stack makes for the day's checks ("The day's checks") and passes to `add_api`. A search the
  API fails to queue is logged and answered as a success (D113), and the next day's dispatcher
  queues it.
- **Its log group, `/aws/lambda/itinerarywatch-api`, is made by the stack** with a 30-day retention,
  and is deleted with the stack. A request's line holds its method, its route's pattern, its status
  and counts, never an address, a token, a `sub` or a URL (D108).
- **Its execution role, `itinerarywatch-api-execution`, MAY read and write the data table's items,
  send to the checks queue and write its own log group, and nothing else**, in three inline
  policies:
  - **`ReadWriteUsersAndWatches`**: `dynamodb:DeleteItem`, `dynamodb:GetItem`, `dynamodb:PutItem`
    and `dynamodb:Query`, the calls `store::DynamoStore` makes for the API's two stores, on
    `itinerarywatch-data` only, never the rehearsal's table. **It scans and updates nothing**, which
    `tests/test_api.py` checks in the store's source.
  - **`SendToTheChecksQueue`**: `sqs:SendMessage` on the checks queue only.
  - **`WriteOwnLogs`**: `logs:CreateLogStream` and `logs:PutLogEvents` on its log group.
- **API Gateway MAY invoke the function** through a Lambda permission on the HTTP API's own ARN,
  and so MAY the warming schedule's role, below, and nothing else MAY;
  `itinerarywatch-github-history` gets nothing new, so no workflow invokes it.
- **The role carries `itinerarywatch-boundary`**, and every resource the tag `project:
  itinerarywatch`.

#### The warming schedule (E0.8-T02-S03, D129, #74)

**A cold start added about 500 ms to a request, and an environment was kept for 5 minutes of quiet
and lost by 6** (`docs/research/cold-start.md`), so at the family's traffic nearly every first
call of a visit met a cold function. **Terry chose a warming invocation every 3 minutes** (D129),
which keeps one execution environment warm with two minutes of margin, for about two cents a month
before the free tiers.

- **The schedule, `itinerarywatch-api-warming`**, is an EventBridge Scheduler schedule in the
  `default` group, `rate(3 minutes)`, with no flexible window, no retry and no time zone, since a
  rate has no time of day. **It invokes `itinerarywatch-api` directly**, not through API Gateway,
  so the stage's throttle and CORS play no part, **with the constant input `{"warm":true}`**.
- **The function answers that ping at once** (`crates/README.md`, "`api-lambda`"): after it
  checks its configuration, and before it reads a token, a store or the queue, it returns `null`
  and logs nothing above debug. **A ping MUST NOT be logged as a failed request** (D129). Every
  other payload that is not an API Gateway event, a near miss such as `{"warm":false}` included,
  is still the `400` it was. **A misconfigured deploy writes an error line naming the variable to
  the function's log within 3 minutes**, which Terry MAY read. Nothing monitors or alarms on it:
  the asynchronous invocation has no destination, and no agent reads CloudWatch. Lambda's own
  `START`, `END` and `REPORT` lines are still written for each ping, as for any invocation.
- **The schedule's role, `itinerarywatch-api-warming-schedule`**, MAY invoke the API function
  and nothing else (`InvokeApi`), only EventBridge Scheduler in this account MAY assume it
  (`aws:SourceAccount`), and it carries `itinerarywatch-boundary`, whose `InvokeFunctions` allows
  `lambda:InvokeFunction` on `itinerarywatch-*`.
- **The schedule invokes asynchronously**, so the function's asynchronous invocation's settings
  turn Lambda's two retries off (`AWS::Lambda::EventInvokeConfig`, `MaximumRetryAttempts` 0), as
  the dispatcher's and the notifier's do: a failed ping is not sent again, and the next comes 3
  minutes later. A request through API Gateway is synchronous, and is not touched by it.
- **What it does not do**: a burst still meets a cold environment for each request past the
  first that overlaps, a deploy that changes the function leaves the next call cold until the
  next ping, and API Gateway is not warmed. **These are accepted** (D129).
- **`tests/test_api.py` checks** the schedule, its expression, its target and input, that the
  input is byte for byte the crate's `WARMING_PING`, the role's one permission, its trust, its
  boundary and its tag, and the asynchronous invocation's settings.

#### The warming schedule needs no policy change

**The deploy policy was checked against the policy files before the schedule was built** (D47,
D129), since `itinerarywatch-cfn-exec-2` is at IAM's limit of five versions (D117). **No statement
of either execution policy or of the boundary changes**: the deploy makes three resources, each of
a kind the stack already has, and calls only what the dispatcher's schedule, its role and its
function's asynchronous settings already call.

| Resource | Calls CloudFormation makes | Allowed by |
| --- | --- | --- |
| `AWS::Scheduler::Schedule` `itinerarywatch-api-warming` | `scheduler:CreateSchedule`, `GetSchedule`, `UpdateSchedule`, `DeleteSchedule` on `schedule/default/itinerarywatch-api-warming`; `iam:PassRole` of its role to `scheduler.amazonaws.com` | `Schedules` in `itinerarywatch-cfn-exec-2`; `PassRoles` |
| `AWS::IAM::Role` `itinerarywatch-api-warming-schedule` | `iam:CreateRole` and `iam:PutRolePolicy` with the boundary; `iam:GetRole`, `GetRolePolicy`, `ListRolePolicies`, `ListAttachedRolePolicies`, `TagRole`, `UntagRole`, `UpdateRole`, `UpdateRoleDescription`, `UpdateAssumeRolePolicy`, `DeleteRolePolicy`, `DeleteRole` | `RolesWithBoundary`; `Roles` |
| `AWS::Lambda::EventInvokeConfig` on `itinerarywatch-api` | `lambda:PutFunctionEventInvokeConfig`, `GetFunctionEventInvokeConfig`, `UpdateFunctionEventInvokeConfig`, `DeleteFunctionEventInvokeConfig` on the function and its `$LATEST` | `Functions` |

**At run time** the schedule's role calls `lambda:InvokeFunction` on `itinerarywatch-api`, which
the boundary's `InvokeFunctions` allows. `tests/test_policies.py` lists each call and checks it
against the statement meant to allow it, and that the role is made only with the boundary.

#### The API's timeout

**API Gateway waits at most 29 seconds for the function** (the integration's `TimeoutInMillis`,
29,000, set explicitly; an HTTP API allows 30 at most), **so a request's every call MUST end well
inside it.** Each call to DynamoDB or SQS is bounded by the checker's constants, 15 seconds in all,
and a login or a watch's write makes several, so two calls at their full bound already pass it.
**So each request has one deadline instead** (`REQUEST_DEADLINE` in `crates/api-lambda`): no call
starts after it, and one still running is cut off there.

| Part | Seconds |
| --- | --- |
| The request's deadline, from its start, for all its calls | 20 |
| Answering after it: the response and Lambda's own work | 5 |
| The function's timeout, the two together | 25 |
| Left of the integration's 29 for a cold start and API Gateway's hops | 4 |

- **The constants are in `itinerarywatch_infra/api.py`**, and `tests/test_api.py` pins them: the
  deadline against the crate's `REQUEST_DEADLINE`, the three `.with_deadline(deadline)` calls in
  its handler, and the sums.
- **What a cut costs**: a login cut before its identity item, the commit point, is a 500 with
  nothing committed, and the next login starts again; a watch's write cut before its `PutItem` is a
  500 with nothing written; a send cut after the write leaves the answer a success, its search
  logged with the code `deadline`, and the next day's dispatcher queues it (D104, D113).
- **A call within the region takes tens of milliseconds**, so 20 seconds is reached only when a
  service hangs.

#### CORS needs no policy change

**CloudFormation sets, changes and removes an HTTP API's CORS with calls the execution policy
already allows** (E0.8-T01-S01): `CorsConfiguration` is a property of `AWS::ApiGatewayV2::Api`,
which it sets with `UpdateApi`, `apigateway:PATCH` on `/apis/<id>`, under `ApiOwned`, and removes
with `DeleteCorsConfiguration`, `apigateway:DELETE` on `/apis/<id>/cors`, under `ApiOwned` and
`HttpApiChildren`. The registry schema lists no other permission for it. `tests/test_policies.py`
checks both calls; neither policy nor the boundary changes.

**The preflight's route is removed with no policy change** (D127). PR #84 made an
`AWS::ApiGatewayV2::Route`, `OPTIONS /{proxy+}`, with `CreateRoute`, `apigateway:POST` on
`/apis/<id>/routes`, under `HttpApiChildren`. This deploy removes it with the registry schema's
delete handler:

| Handler | IAM action and resource | Allowed by |
| --- | --- | --- |
| Delete (`DeleteRoute`), on this deploy | `apigateway:GET` and `apigateway:DELETE` on `/apis/<id>/routes/<id>` | `ApiRead` for `GET`; `HttpApiChildren` in `itinerarywatch-cfn-exec-2`, on `/apis/*/*`, for `DELETE` |
| Create (`CreateRoute`), only if this deploy rolls back | `apigateway:POST` on `/apis/<id>/routes` | `HttpApiChildren` |

A route takes no tags, so no tagging call is made. **This matters since
`itinerarywatch-cfn-exec-2` is at IAM's limit of five versions** (D117). `tests/test_policies.py`
pins the statement and the calls.

#### The API's one policy change

**The execution policy needed two statements more, `DomainCertificatesAdd` and
`DomainCertificatesRemove`, in `itinerarywatch-cfn-exec-2`; the boundary needed none.**
`tests/test_policies.py` lists every call CloudFormation makes for the API's resources, from
CloudFormation's registry schemas for `us-east-2` (`aws-apigatewayv2-api.json`, `-integration`,
`-route`, `-stage`, `-domainname`, `-apimapping` and `aws-lambda-permission.json` in
<https://schema.cloudformation.us-east-2.amazonaws.com/CloudformationSchema.zip>), and checks each
against the statement meant to allow it:

- **The HTTP API and its domain name** are made by `apigateway:POST` under `ApiCreate`, with the
  project tag in the request, since both schemas tag on create, and changed or deleted under
  `ApiOwned`; **the integration, the route and the stage** under `HttpApiChildren` (the known gap,
  above); **the API mapping** under `ApiOwned`, as a domain name's child; and every read under
  `ApiRead`. The stage's schema lists `apigateway:TagResource` and `apigateway:UntagResource`,
  which are not IAM actions, and its tags go through `ApiTags`.
- **`DomainCertificatesAdd` allows `apigateway:AddCertificateToDomain`** on `/domainnames` and
  `/domainnames/*` in `us-east-2`, which the domain name's create handler checks on the collection
  and its update handler on the domain. **`DomainCertificatesRemove` allows
  `apigateway:RemoveCertificateFromDomain` on `/domainnames/*` only**, which the schema's update and
  delete handlers list. **It MUST NOT be dropped**: a first deploy that fails after making the
  domain is rolled back by deleting it, and without it that delete is refused and the stack is left
  in `UPDATE_ROLLBACK_FAILED`. **Neither has a tag condition**: API Gateway's Service Authorization
  Reference gives the two actions no condition key of their own, and the domain has no tag before it
  is made. They are additional authorizations only: no domain is made or changed without the `POST`
  or `PATCH` that `ApiCreate` and `ApiOwned` hold to the tag. A test records the gap.
- **The schemas' `s3:GetObject` and `s3:GetObjectVersion`**, for a mutual TLS truststore or an
  OpenAPI body in S3, **and the integration's `iam:PassRole`**, for an integration's credentials
  role, are never called, since the stack uses neither, and are left out.
- **The function, its permission, its log group and its role** are of the checker's types with the
  checker's settings, less the reserved concurrency and, until E0.8-T02-S03's warming schedule
  ("The warming schedule needs no policy change"), the asynchronous invocation's settings, named
  `itinerarywatch-api*`, so they are allowed under `Functions`, `LogGroups`,
  `RolesWithBoundary`, `Roles` and `PassRoles`, and no statement lets CloudFormation invoke it.
- **At run time** the boundary's `TableData`, `WriteLogs` and `QueueMessages` (E0.7-T04-S01)
  allow what the role uses.

### The sailing ids' backfill (E0.8-T06-S01, D143)

- **`itinerarywatch-sailing-ids` is a Rust Lambda function**, built from
  `crates/sailing-ids-lambda` with `--bin sailing-ids-lambda`, on `provided.al2023` on arm64, with
  256 MB and a 900-second timeout. **Its payload MUST be exactly `{"backfill":true}`**, and it
  refuses any other. It finds every sailing in `itinerarywatch-data` by its first version, with one
  `Scan` filtered on `begins_with(pk, :sailing) AND sk = :first` and `pk` alone projected, gives
  each one with no id its id by D104's identity pattern, as a check does, and answers counts only,
  `{"sailings", "made", "found"}`. `crates/README.md` says more.
- **Its environment is the checker's table, `ITINERARYWATCH_TABLE`, and nothing else.** Its
  reserved concurrency is 1, and its asynchronous retries are off
  (`AWS::Lambda::EventInvokeConfig`, `MaximumRetryAttempts` 0): `deploy.yml` invokes it
  synchronously, once a deploy.
- **Its execution role, `itinerarywatch-sailing-ids-execution`, MAY call `dynamodb:Scan`,
  `dynamodb:GetItem`, `dynamodb:PutItem` and `dynamodb:DeleteItem` on the data table and write its
  own log group, and nothing else** (D143, 4). **It cannot reach the rehearsal's table.** Giving
  the checker the backfill instead was refused, since it would add `Scan` to the checker's role.
- **Its log group, `/aws/lambda/itinerarywatch-sailing-ids`, is made by the stack** with a 30-day
  retention, and deleted with the stack.
- **`itinerarywatch-github-history` MAY invoke it**, for `deploy.yml`'s `sailing-ids` job
  ("Deploys").
- **Its timeout is Lambda's longest, 900 seconds**: its time is one `Scan`, a call a page, and at
  most five calls a sailing, each bounded at 15 seconds with its retries. 900 seconds holds 58
  calls at their full 15, and thousands at the tens of milliseconds a call takes within the region.
  After the first run a run is the `Scan` and one `GetItem` a sailing. **A run cut off keeps the
  ids it made**, and the job run again finishes the rest. `tests/test_sailing_ids.py` pins the
  function, its role, its log group and the figures.

#### No policy change for the backfill

**The execution policy and the boundary needed no widening** (D143). Its resources are of the kinds
the other functions already have, under the project's prefix: a function with a reserved
concurrency and an asynchronous invocation's settings (`Functions`), a log group (`LogGroups`), and
a role with inline policies and the boundary (`RolesWithBoundary`, `Roles`, `PassRoles`). The
boundary's `TableData` already holds `dynamodb:Scan` on `itinerarywatch-*` tables, and its
`WriteLogs` and `InvokeFunctions` the rest. `tests/test_policies.py` passes unchanged.

## The execution policy and the boundary (D47)

**Three customer-managed IAM policies, kept in `policies/`, hold ItineraryWatch to its own services
and its own resources** in the account it shares with agentspace (D46). Terry creates all three
with the AWS CLI before the bootstrap (step 4 below).

| Policy | Attached to | Holds |
| --- | --- | --- |
| `itinerarywatch-cfn-exec` | The bootstrap's CloudFormation execution role, `cdk-itinwatch-cfn-exec-role-<account>-us-east-2`, through `cdk bootstrap --cloudformation-execution-policies`, in place of `AdministratorAccess` | What CloudFormation needs for the bootstrap's assets, IAM, Lambda, DynamoDB and CloudWatch Logs, and the deny statements |
| `itinerarywatch-cfn-exec-2` | The same role, through the same flag, beside the first | What CloudFormation needs for API Gateway, SES, EventBridge Scheduler, SQS, Lambda's event source mappings and Secrets Manager; none for ACM since D115 |
| `itinerarywatch-boundary` | Every IAM role the CDK app creates, as its permissions boundary | The most any of those roles MAY ever do |

- **The CDK app puts the boundary on every role.** `build()` in `app.py` sets CDK's own context
  key `@aws-cdk/core:permissionsBoundary` to `{"name": "itinerarywatch-boundary"}`, and each stack
  then adds the boundary to every `AWS::IAM::Role` in it: the roles CDK constructs make, raw
  `CfnRole`s, and the roles of custom-resource providers. It is set in code, not in `cdk.json`, so
  that it also holds in the tests and no `-c` flag can turn it off. `tests/test_stacks.py` checks
  every role in both stacks, with `githubOidcProviderExists` true and false, and a role added later.
- **The policies' names are in `itinerarywatch_infra/config.py`**, beside the other names, and the
  tests check the files against them.
- **The policies name the `itinwatch` qualifier and `us-east-2`**, Terry's instance's
  `bootstrapQualifier` and `awsRegion`, as his bootstrap does. Another instance's qualifier and
  region MUST be put in its copies of the files too (see "For a self-hoster"); the policies are
  not yet made from the instance's values.
- **No account id is in either file (D3).** Every ARN's account field is `*`. **A policy variable
  MUST NOT be put in an ARN's account field**: IAM substitutes a variable in a `Resource` only in
  the resource part, after the ARN's fifth colon, and a test checks it. The policy variable
  `${aws:PrincipalAccount}`, which IAM replaces with the caller's account, is used where the
  account appears in a resource's name or in a condition: the assets bucket's name, the bootstrap
  roles' names in the boundary's `sts:AssumeRole`, and the boundary's ARN, which a `StringEquals`
  condition compares exactly.
- **A `*` account field reaches another account's resource only where that account's own resource
  policy grants it to one of these roles**, which no account does unless its owner chooses to. The
  identity policies CDK writes name this account's resources exactly, and the boundary only caps
  them.

### What the execution policy allows

**The execution policy is split across two documents only because IAM refuses a managed policy
over 6,144 characters**; the role holds both, and they act as one. `itinerarywatch-cfn-exec` holds
the statements from `BootstrapAssets` to `LogGroups` and from `UnscopedInRegion` to the denies, and
`itinerarywatch-cfn-exec-2` holds the API, email, schedule, queue, event source mapping and secret
statements.

| Statement | Allows | On |
| --- | --- | --- |
| `BootstrapAssets` | Reading objects and listing the bucket, for the templates and the Lambda code | `cdk-itinwatch-assets-<account>-us-east-2` |
| `BootstrapVersion` | Reading the parameter each template's `CheckBootstrapVersion` rule reads | `/cdk-bootstrap/itinwatch/version` |
| `Functions` | Lambda's create, read, update, delete, version, alias, permission and tag actions; not invoking | Functions `itinerarywatch-*` |
| `Tables` | DynamoDB's table actions, including describing, tagging, backups, time to live and resource policies; not reading or writing items | Tables `itinerarywatch-*`, with their indexes and streams |
| `ApiRead` | API Gateway's `GET` | Every REST API, HTTP API, domain name and tags resource in `us-east-2` |
| `ApiCreate` | `POST` on the `/restapis`, `/apis` and `/domainnames` collections, creating an API or a domain name | Only with `project: itinerarywatch` in the request's tags |
| `ApiOwned` | `POST`, `PUT`, `PATCH` and `DELETE` on an existing REST API or HTTP API, a domain name, and a REST API's or domain name's children, and REST API policies | Only when the resource, or the REST API or domain name it belongs to, is tagged `project: itinerarywatch` |
| `HttpApiChildren` | `POST`, `PUT`, `PATCH` and `DELETE` on an HTTP API's children: its routes, integrations, stages, deployments and authorizers | Every HTTP API in `us-east-2`, with no tag condition (a known gap, below) |
| `ApiTags` | `POST`, `PUT` and `DELETE` on API Gateway's tags resource: tagging on create, tagging and untagging | `/tags/*` in `us-east-2`, which takes no tag condition |
| `DomainCertificatesAdd` | Adding a certificate to a domain name, the additional authorization a domain name's create and update handlers call besides its `POST` and `PATCH` | The domain names collection and every domain name in `us-east-2`, with no tag condition (a known gap, below) |
| `DomainCertificatesRemove` | Removing a certificate from a domain name, which its update and delete handlers call besides its `PATCH` and `DELETE` | Every domain name in `us-east-2`, not the collection, with no tag condition (a known gap, below) |
| `Schedules` | EventBridge Scheduler's schedule and schedule-group actions and tags | Schedules named `itinerarywatch-*` in any group, every schedule in a group named `itinerarywatch-*`, and groups named `itinerarywatch-*` |
| `Queues` | SQS's queue actions: creating, reading, changing, tagging and deleting a queue; not sending, receiving or purging | Queues `itinerarywatch-*` in `us-east-2` |
| `EventSourceMappingCreate` | `lambda:CreateEventSourceMapping`, which takes no resource ARN | `*`, in `us-east-2` only, and only for a function `itinerarywatch-*` (`lambda:FunctionArn`) |
| `EventSourceMappingsOwned` | Updating and deleting an event source mapping | Every mapping in `us-east-2`, only for a function `itinerarywatch-*` (`lambda:FunctionArn`) |
| `EventSourceMappings` | Reading, tagging and untagging an event source mapping, and listing its tags | Every mapping in `us-east-2`, with no condition (a known gap, "The day's checks") |
| `LogGroups` | Creating, deleting and tagging log groups, setting their retention, and reading their data protection policy | Log groups `itinerarywatch-*` and `/aws/lambda/itinerarywatch-*` |
| `EmailRead` | Reading an SES identity, a configuration set and their tags | Every identity in `us-east-2`, and configuration sets `itinerarywatch-*` |
| `EmailCreate` | Creating an identity or a configuration set, and tagging either | The same, only with `project: itinerarywatch` in the request's tags |
| `EmailOwned` | Deleting or changing an identity's attributes, deleting or changing a configuration set and its event destinations, and untagging; not sending | The same, only when the identity or configuration set is tagged `project: itinerarywatch` |
| `Secrets` | Creating, describing, updating, deleting and tagging secrets and their resource policies; not reading a secret's value | Secrets `itinerarywatch-*` |
| `UnscopedInRegion` | `acm:RequestCertificate`, `logs:DescribeLogGroups`, `logs:DescribeIndexPolicies`, `logs:DescribeResourcePolicies` and `secretsmanager:GetRandomPassword`, which take no resource ARN | `*`, in `us-east-2` only |
| `RolesWithBoundary` | Creating a role, putting, attaching, detaching or deleting its policies, and setting its boundary | Roles `itinerarywatch-*`, only when the role's boundary is `itinerarywatch-boundary` |
| `Roles` | Reading, tagging and updating a role, its trust policy and its description, and deleting it | Roles `itinerarywatch-*` |
| `PassRoles` | Passing a role to Lambda, EventBridge Scheduler or API Gateway, and no other service | Roles `itinerarywatch-*` |
| `OidcProvider` | Creating and reading GitHub's OIDC provider, and listing its tags | `oidc-provider/token.actions.githubusercontent.com` |
| `TagOidcProvider` | Tagging it, only with `project: itinerarywatch` | The same provider |
| `OwnOidcProvider` | Deleting it, removing its tags, or changing its thumbprints or client IDs | The same provider, only when it is tagged `project: itinerarywatch` |
| `DenyOtherBoundary` | **Denies** creating a role, or setting a role's boundary, with any boundary but `itinerarywatch-boundary`, or with none | Every role |
| `DenyBoundaryRemoval` | **Denies** removing any role's boundary | Every role |
| `DenyPolicyChanges` | **Denies** creating, deleting, versioning or tagging any of the three policies | `itinerarywatch-boundary` and `itinerarywatch-cfn-exec*`, which covers `itinerarywatch-cfn-exec-2` |

- **Nothing else is allowed**: no other service, no other region, no `iam:*`, no whole-service
  wildcard, and no IAM user, group or managed policy. A resource of a kind not listed, such as a
  bucket, a nested stack or a service-linked role, fails to deploy until the policy is
  widened (D47).
- **The deny statements hold even if another policy is ever attached to the execution role.**
  The boundary condition on `RolesWithBoundary` already stops a role being created without it; the
  denies make that, and the three policies, safe from a wider grant.
- **The resources CDK and CloudFormation name get the prefix from the stack.** A resource with no
  name set is named `<stack name>-<logical id>-<suffix>` by CloudFormation, so a role, a function, a
  table or a log group in `itinerarywatch-app` is named `itinerarywatch-app-...`. **A story that
  adds a secret, a schedule, a schedule group or an SES configuration set MUST give it an explicit
  name starting with `itinerarywatch-`**, because CloudFormation's generated names for those do not
  reliably start with the stack's name.
- **Two services' ARNs cannot carry an ItineraryWatch name, so they are held to `us-east-2` and
  to the `project: itinerarywatch` tag instead.** An API Gateway ARN holds the API's generated id,
  not its name; and an SES identity's ARN holds the
  instance's own domain or an address, which differs for each self-hosted instance (D3).
  - **AWS's Service Authorization Reference lists the keys used.** API Gateway's `POST`, `PUT`,
    `PATCH` and `DELETE` take `aws:RequestTag`, and every REST API, HTTP API, domain name and child
    resource type takes `aws:ResourceTag`. SES's `CreateEmailIdentity`, `CreateConfigurationSet` and
    `TagResource` take `aws:RequestTag`, and its identity and configuration-set resources take
    `aws:ResourceTag`.
  - **CloudFormation tags these resources as it creates them.** The registry schemas of
    `AWS::ApiGateway::RestApi`, `AWS::ApiGateway::DomainName`, `AWS::ApiGatewayV2::Api`,
    `AWS::ApiGatewayV2::DomainName`, `AWS::SES::EmailIdentity` and `AWS::SES::ConfigurationSet` all
    declare `tagOnCreate`, so the create request carries `project: itinerarywatch`, which the app's
    tag puts on each of them; `tests/test_stacks.py` checks that it does.
  - **A REST API's children inherit its tags for access control**, as AWS's API Gateway guide says
    ("API Gateway resources that can be tagged"): its stages, deployments, resources, methods,
    integrations, authorizers and models. **So do a domain name's base path and API mappings.** That
    is why `ApiOwned` can hold them to the tag without tagging each one.
- **Known gap: an HTTP API's children are not held to the tag.** AWS documents tag inheritance for
  the V1 (REST) API only, and an HTTP API's routes, integrations, deployments and authorizers cannot
  be tagged, so a tag condition on them could refuse T03's first deploy. `HttpApiChildren` therefore
  lets CloudFormation change the children of any HTTP API in `us-east-2`, though not the API itself,
  which `ApiOwned` holds to the tag. A test records the gap. It SHOULD be closed once a deploy shows
  whether those children inherit their API's tags.
- **Known gap: API Gateway's tags resource takes no tag condition**, so `ApiTags` is open in
  `us-east-2`. Its `POST` is how API Gateway authorizes the tags of an HTTP API it is making, which
  no registry schema lists: E0.7-T04-S02's first deploy was refused it and rolled back.
  **`ApiTagActions`** allows `apigateway:TagResource` and `UntagResource` on `/apis/*` and on
  domains, also unconditioned: its second deploy was refused `TagResource` on a stage as it was
  made, which has no tag yet.
- **Known gap: `DomainCertificatesAdd` and `DomainCertificatesRemove` take no tag condition**
  (E0.7-T04-S02): the Service Authorization Reference gives `apigateway:AddCertificateToDomain` and
  `apigateway:RemoveCertificateFromDomain` no condition key, and a domain has no tag before it is
  made. Neither makes or changes a domain without the `POST` or `PATCH` that `ApiCreate` and
  `ApiOwned` hold to the tag.
- **A tag condition stops a mistake, not a determined template.** A template that first tags
  another project's OIDC provider, API or SES identity `project: itinerarywatch` could
  then change or delete it. What stops that is that only this repository's `main` branch MAY deploy
  (D43).
- **No ACM action is allowed but `acm:RequestCertificate`** (`UnscopedInRegion`, in
  `itinerarywatch-cfn-exec`). Since D115 no stack makes, describes, tags or deletes a certificate:
  the API's is Terry's, imported by its ARN, which makes no call, and no handler of
  `AWS::ApiGatewayV2::DomainName` or `AWS::ApiGatewayV2::ApiMapping` lists an ACM action. **The
  `Certificates` and `OwnCertificates` statements were dropped in E0.7-T04-S02 (D117)**, so that no
  deploy can delete or retag the owner's certificate.
- **No KMS permission is needed**: the bootstrap encrypts its assets bucket with the AWS-managed
  `aws/s3` key, whose key policy lets any principal in the account decrypt through S3. The
  bootstrap MUST NOT be given `--bootstrap-customer-key`, which would need one.
- **Each policy MUST stay within IAM's 6,144 characters** (white space is not counted), which a
  test checks for every file in `policies/`. `itinerarywatch-cfn-exec` is about 4,100 and
  `itinerarywatch-cfn-exec-2` about 4,300. A widening that fits neither SHOULD go into a third,
  `itinerarywatch-cfn-exec-3`, which `DenyPolicyChanges` already covers, given to the bootstrap
  beside the others; the bootstrap MUST then be run again with all of them.

### What the boundary allows

| Statement | Allows | On |
| --- | --- | --- |
| `AssumeCdkBootstrapRoles` | `sts:AssumeRole`, for the GitHub deploy role | The bootstrap's deploy, file-publishing and image-publishing roles, named one by one; not its lookup role |
| `InvokeFunctions` | `lambda:InvokeFunction` | Functions `itinerarywatch-*` |
| `TableData` | Reading and writing items, querying, scanning, describing the table and reading its stream | Tables `itinerarywatch-*`, with their indexes and streams |
| `WriteLogs` | Creating log groups and streams and writing log events | Log groups `itinerarywatch-*` and `/aws/lambda/itinerarywatch-*` |
| `QueueMessages` | Sending, receiving and deleting messages, changing their visibility, and reading a queue's attributes; not changing a queue | Queues `itinerarywatch-*` in `us-east-2` |
| `SendEmail` | `ses:SendEmail` and `ses:SendRawEmail` | Identities in `us-east-2` and configuration sets `itinerarywatch-*`, with no tag condition (D102) |
| `ReadSecrets` | Reading a secret's value and description | Secrets `itinerarywatch-*` |
| `ManageSchedules` | Creating, updating, deleting and reading schedules | Schedules named `itinerarywatch-*`, or in a group named `itinerarywatch-*` |
| `PassRolesToTheScheduler` | `iam:PassRole`, to EventBridge Scheduler only, so that a function MAY create a schedule | Roles `itinerarywatch-*` |

- **A role's permissions are what its own policies allow and the boundary also allows.** A CDK
  grant that is wider, such as the logs actions on `*` in `AWSLambdaBasicExecutionRole`, is cut down
  to the boundary.
- **A role's sends are not held to a tag.** SES's identity resources take `aws:ResourceTag` for
  other actions, but SES does not supply an identity's tags when it authorizes `SendEmail`: with
  the condition, IAM's policy simulator allowed the notifier's send when given the tag, and SES
  refused the real one on the tagged domain identity (D102). The boundary limits sends to
  `us-east-2`, and each role's own policy names what it MAY send from.
- **The boundary holds no IAM write and no control-plane action.** Its one IAM action is passing an
  `itinerarywatch-*` role, which carries the boundary itself, to the scheduler.
- **The bootstrap's own roles do not carry it: `--custom-permissions-boundary` is not
  passed.** CDK's bootstrap puts that boundary on its CloudFormation execution role (and, with
  `--apply-permissions-boundary-to-all-roles`, on its other four), and this boundary holds none of
  the control-plane or IAM actions that role needs, so CloudFormation could then create nothing. The
  execution role is held in by its own policy and its deny statements instead.

## Pinned versions

**Every dependency MUST be pinned to an exact version.** The Python ones are in `pyproject.toml` and
`uv.lock`. The CDK CLI is an npm package run through `npx`, not installed in the repository,
so its version is written here, in `.github/workflows/infra.yml` and in
`.github/workflows/deploy.yml`; **the three MUST agree.**

| Tool | Version | Where it is pinned |
| --- | --- | --- |
| CDK CLI (`aws-cdk` on npm) | 2.1149.0 | This file, `.github/workflows/infra.yml` and `.github/workflows/deploy.yml` (`CDK_CLI_VERSION` in both) |
| `aws-cdk-lib` | 2.278.0 | `pyproject.toml`, `uv.lock` |
| `constructs` | 10.8.1 | `pyproject.toml`, `uv.lock` |
| `cargo-lambda-cdk` | 0.0.36 | `pyproject.toml`, `uv.lock` |
| `cargo-lambda`, `ziglang` | 1.9.2, 0.17.1 | `CARGO_LAMBDA_VERSION` and `ZIGLANG_VERSION` in `.github/workflows/rust.yml`, `infra.yml` and `deploy.yml`, which MUST agree |
| Python | 3.15 | `.python-version`, `pyproject.toml` (`requires-python`, and ruff's `target-version`); `uv` downloads it when it is missing |
| Node.js | The version in the repository's `.nvmrc` | `.nvmrc` |
| `uv` | 0.13.10 | `.github/workflows/infra.yml` and `.github/workflows/deploy.yml` |
| `ruff`, `mypy`, `pytest` | 0.17.6, 2.4.1, 9.2.0 | `pyproject.toml`, `uv.lock` |

## Python version

**The CDK app runs on Python 3.15** (D38), the latest series `uv` offers as a final release. The
finding behind the move, recorded 2026-11-29:

- **Neither `aws-cdk-lib` nor `jsii` declares 3.15 yet.** `aws-cdk-lib` 2.278.0 (released
  2026-11-20, the latest on PyPI and the pinned version), `jsii` 1.143.0 (2026-11-16) and
  `constructs` 10.8.1 all state `requires-python >=3.10`, which allows 3.15, and list the
  classifiers `Programming Language :: Python :: 3.10` to `3.14` and none for `3.15`.
- **`jsii` tests on 3.15 in its own CI**: its pull request #5316, "ci: test with Python 3.15", was
  merged on 2026-11-16, about two hours after the 1.143.0 release, so that release's own CI did not
  run it. The `Test (Python 3.15)` job passes on jsii's `main` (checked 2026-11-29), and jsii's
  Python runtime (`packages/@jsii/python-runtime`) has not changed since 1.143.0. No release has
  added a 3.15 classifier.
- **`uv python list` offers CPython 3.15.2**, a final release (the next series, 3.16.0a2, is an
  alpha and MUST NOT be used).
- **On 3.15.2 every check passes with the pinned packages and no package changed version**:
  `ruff check`, `ruff format --check`, `mypy --strict`, all 181 tests, and `cdk synth` of both
  stacks (the CDK CLI starts the app with `uv run`). The lock file changed only its
  `requires-python`, its resolution markers and its lists of wheels, which now hold 3.15's: every
  package with compiled wheels (`ast-serialize`, `librt`, `mypy`, `ruff`) has them for 3.15 on
  Linux x86_64 and arm64.
- **So 3.15 is supported in practice and not yet by declaration.** A failure on a later
  `aws-cdk-lib` or `jsii` that names Python 3.15 MUST be fixed by pinning back to the last version
  that works, and `.python-version`, `requires-python` and ruff's `target-version` (all three MUST
  agree) MAY go back to 3.14 only if no version works.
- **A move to a newer series** (3.16) is a change of its own, made when it is final and the same
  checks pass.

## Deploys

**`.github/workflows/deploy.yml` deploys the application stack on each push to `main`**, and on
nothing else: not on a pull request, and it has no manual trigger. A failed run MAY be re-run from
its page on GitHub, but **only the newest run on `main` MAY be re-run**: a re-run deploys the commit
it first ran on, so re-running an older one would deploy older code over newer. Terry runs the
bootstrap and the deploy-role stack himself (D43, D48); CI deploys only what is built on them.

- **What the job does**, in order: it checks out the repository; reads the instance's region and
  bootstrap qualifier from the variable `ITINERARYWATCH_INSTANCE`, which its `env:` holds, and
  stops with an error naming the variable or the value when either is missing; stops with an error,
  before any AWS step, if the repository secret `AWS_DEPLOY_ROLE_ARN` is empty; assumes that role
  through GitHub's OIDC token (`aws-actions/configure-aws-credentials`, with no access key and a
  session named for the run) in the instance's region; sets up `uv` and Node as `infra.yml` does; runs
  `uv sync --locked`; installs the Rust toolchain and `cargo-lambda` as `rust.yml` does; and runs,
  from `infra/`:

  ```text
  npx --yes aws-cdk@<pinned version> deploy itinerarywatch-app --exclusively --require-approval never --no-notices --toolkit-stack-name "$CDK_TOOLKIT_STACK_NAME" --outputs-file "$RUNNER_TEMP/cdk-outputs.json"
  ```

  `CDK_TOOLKIT_STACK_NAME` is `CDKToolkit-<qualifier>`, from the instance's `bootstrapQualifier`.

  **Then it writes the API's CNAME** (below):

  ```text
  uv run --locked python -I ../scripts/api_cname.py "$RUNNER_TEMP/cdk-outputs.json"
  ```

  **It MUST run on `infra/`'s pinned Python, through `uv`**, never the runner's `python3`, which
  MAY be older than the script's syntax allows.

- **A second job, `sailing-ids`, then gives every sailing in the data table its id** (E0.8-T06-S01,
  D143 5): it `needs:` the AWS job, takes the instance's region from its output, and invokes
  `itinerarywatch-sailing-ids` once, synchronously, with exactly `{"backfill":true}`, through
  `itinerarywatch-github-history`, whose role ARN it builds from the repository secret
  `AWS_ACCOUNT_ID`, masked. Its permissions are `id-token: write` and `contents: read`; **it MUST
  NOT name an `environment:`**, which would change its OIDC subject and so be refused. The AWS CLI
  makes one attempt, with a read timeout of 930 seconds, longer than the function's 900. **It fails
  when the invoke's status is not 200, when the function errs, or when the answer is not the
  counts**, and prints only the counts, never the answer. It runs on every deploy and finds nothing
  to do after the first, since a sailing that has its id keeps it; a later story MAY remove it.
- **A third job, `web`, then builds the web app in `web/` and deploys it to Cloudflare Workers**
  (E0.8-T01-S01, D40, D120 3): `npm ci --ignore-scripts`, `npm run build`,
  `npm run check:headers` and `npm run deploy`, which runs `wrangler deploy` with the
  configuration the build wrote, whose one route is the instance's `domain` as the Worker's custom
  domain. Its `env:` holds `ITINERARYWATCH_INSTANCE`, which the build reads. It `needs:` the AWS
  job and `sailing-ids`, so it runs only when both succeeded, after the API's CORS is live and
  every sailing has the id the web app links it by (D143 5). **It MUST hold no AWS
  credential and no OIDC token**: its permissions are `contents: read` alone, and it has its own
  checkout and Node. `configure-aws-credentials` exports the role's keys to every later step of
  its own job, so the web build, which runs the code of hundreds of npm packages, MUST NOT run in
  that job. `web/README.md` says what it deploys and with which token.
- **Only `itinerarywatch-app` is deployed.** The job MUST NOT use `--all` and MUST NOT name
  `itinerarywatch-deploy-role`: that stack holds the role the job assumes, and CI MUST NOT change
  its own access. A change to it is Terry's, as in step 6 above.
- **No job MAY name a GitHub environment**, because each role's trust policy accepts only the
  `sub` of a job with none (see "What is here"); `tests/test_workflows.py` checks every job. The
  AWS job and `sailing-ids` each hold `id-token: write` and `contents: read` and nothing else.
- **A running deploy is never cancelled by a later push**: the workflow's concurrency group queues
  the next push behind it, and GitHub keeps at most one waiting, the newest. The job's 30-minute
  timeout does stop the CDK CLI, but not CloudFormation, which finishes or rolls back the stack on
  its own.
- **The CDK CLI version is the one in `infra.yml` and in "Pinned versions"**; the three MUST agree.
- **No AWS credential is kept in GitHub.** The job reads the repository secret
  `AWS_DEPLOY_ROLE_ARN`, which is not a credential (D92, "The repository's secrets and variable"),
  and the role's credentials last at most one hour and exist only in the job. **The two Cloudflare
  tokens are the only credentials GitHub keeps**: the CNAME step's (D116), limited to one zone's
  DNS, and the web app's (E0.8-T01-S01), limited to Workers in the account and to Workers Routes in
  the zone, with its account id beside it.
- **No account id is in the repository.** The CDK CLI reads the account from the role's
  credentials and gives it to the app as `CDK_DEFAULT_ACCOUNT` (`environment()` in `config.py`).
  The app makes no context lookup, so no `cdk.context.json` is written, and the bootstrap's lookup
  role stays unused.
- **The deploy builds the Rust functions** (E0.2-T04-S01): the CDK CLI runs the app, and
  `cargo-lambda-cdk` runs `cargo lambda build` for each `RustFunction`. So the job installs the
  toolchain from `crates/rust-toolchain.toml` and `cargo-lambda` with `ziglang`, as `rust.yml`
  installs them, before the deploy step, and fails if `cargo lambda --version` does.
- **The deploy writes the API's CNAME itself** (D116), in its last step, `scripts/api_cname.py`:
  it reads `ApiDomainName` and `ApiDomainTarget` from the outputs file the deploy wrote, which is
  outside the checkout, never printed, and holds no account id, so it makes no AWS call of its own.
  Through Cloudflare's API v4 it lists the records of exactly that name in the instance's zone,
  `cloudflareZoneId`, and **creates or updates the one CNAME, the instance's `apiDomainName`**, to
  the target, DNS only (`proxied: false`,
  `ttl: 1`, Cloudflare's automatic TTL). **It MUST touch no other record**: when the name holds a
  record of another type, or more than one CNAME, it writes nothing and fails the job.
  - **It skips with a `::notice::`, and the job succeeds**, when the stack has no custom domain (an
    `apiCertificateId` of `null`), when the secret `CLOUDFLARE_API_TOKEN` is not set, or when the
    instance's `cloudflareZoneId` is `null`, for DNS not on Cloudflare. **It fails, naming it, when
    `ITINERARYWATCH_INSTANCE` or its `cloudflareZoneId` is missing or malformed. A failed Cloudflare
    call fails the job**: an HTTP error, `success` not true, an answer that is not JSON, a
    connection error or a 30-second timeout.
  - **It MUST NOT print the token or any of Cloudflare's answers**: its log names the record, its
    target and whether it was created, updated or already right, and a failure only the call and its
    HTTP status. The token reaches it through the step's environment only.
  - **No agent MAY hold, read, print or ask for the token, and no request to Cloudflare MAY be made
    from an agent's machine** (D116): `tests/test_api_cname.py` serves Cloudflare's answers from a
    local server, and `tests/test_workflows.py` pins the step.

### The repository's secrets and variable

| Secret or variable | Read by | Holds |
| --- | --- | --- |
| `AWS_DEPLOY_ROLE_ARN`, a secret | `deploy.yml` | The ARN of `itinerarywatch-github-deploy`, from the deploy-role stack's `DeployRoleArn` output |
| `AWS_ACCOUNT_ID`, a secret | `probe-run.yml`, `check-run.yml`, `rehearsal-run.yml`, `history-show.yml` and `summary-run.yml` | The account's id |
| `ITINERARYWATCH_INSTANCE`, a variable | `deploy.yml`'s AWS job and `web` job, each in its `env:`; its `awsRegion` alone, as `AWS_REGION`, in `check-run.yml`, `history-show.yml`, `rehearsal-run.yml` and `summary-run.yml` | The instance's values, one JSON object ("The instance's values"), which hold no secret and no account id (D147 6) |
| `CLOUDFLARE_API_TOKEN`, a secret | `deploy.yml`'s CNAME step only | A Cloudflare API token that MAY edit the DNS of the instance's zone and nothing else (D116) |
| `CLOUDFLARE_WORKERS_TOKEN`, a secret | `deploy.yml`'s `web` job's deploy step only, as wrangler's `CLOUDFLARE_API_TOKEN` | A Cloudflare API token that MAY deploy Workers in the account and their routes in the instance's zone, with the permissions `web/README.md` lists, and nothing else (D120 3) |
| `CLOUDFLARE_ACCOUNT_ID`, a secret | `deploy.yml`'s `web` job's deploy step only | The Cloudflare account's id, a secret so that GitHub masks it (D92) |

- **`CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_WORKERS_TOKEN` are the two credentials GitHub keeps**
  (D116, D120 3), and **each MUST be stored there only**: not in a file, a card, a message or an
  agent's environment. `tests/test_workflows.py` checks that no other workflow names either, or
  `CLOUDFLARE_ACCOUNT_ID`, and that `deploy.yml` reads no other secret. **`ITINERARYWATCH_INSTANCE`
  is the one variable any workflow MAY read**, since it holds nothing about the account; the test
  allows exactly it, and only in two forms: whole, in `deploy.yml` alone, once in each of its two
  jobs' `env:`; and its region alone, `AWS_REGION: ${{
  fromJSON(vars.ITINERARYWATCH_INSTANCE).awsRegion }}`, in the workflow-level `env:` of
  `check-run.yml`, `history-show.yml`, `rehearsal-run.yml` and `summary-run.yml`, which use it for
  nothing else. It never appears in a `run:` script. The Cloudflare zone's id is the instance's
  `cloudflareZoneId` (E0.9-T01-S01), and the variable `CLOUDFLARE_ZONE_ID` is no longer read.
  "Before and after the API's first deploy" says how Terry sets the CNAME step's token, and
  `web/README.md` the web app's two.

- **`AWS_ACCOUNT_ID` is not needed to deploy**: the role's ARN already holds the account, and the CDK
  CLI takes the account from the credentials. **Each workflow that invokes a function builds its
  role's ARN from it**, `arn:aws:iam::<account>:role/<role>`. GitHub masks a secret everywhere, so
  the logs show it only as `***`. The role is `itinerarywatch-github-probe` for `probe-run.yml`, and
  `itinerarywatch-github-history` for `check-run.yml`, `rehearsal-run.yml`, `history-show.yml`,
  `summary-run.yml` and `deploy.yml`'s `sailing-ids` job.
  It MUST NOT be used to put an account into the CDK app's environment.
- **The two AWS values are secrets, not variables** (step 8, D92). Neither is a credential, but
  the repository is public (D92), and a variable is printed in clear in every log that reads it,
  which would show the account id to anyone. An empty `AWS_DEPLOY_ROLE_ARN` fails the job's check
  step, before any AWS step, with a message that says so.

### What a failed deploy means

- **The first deploy of E0.7-T04-S01 MAY fail creating the checks queue's trigger**, with
  `The provided execution role does not have permissions to call ReceiveMessage on SQS`: IAM had
  not yet propagated the checker role's new `ReceiveChecks` policy when Lambda checked it.
  CloudFormation then rolls the stack back cleanly, and **one re-run of the newest deploy run is
  expected to succeed**. A second such failure is not propagation, and Terry checks the role.
- **`AccessDenied` from CloudFormation**, naming an action and a resource, means the CloudFormation
  execution role's policy lacks that action (D47). The fix is a reviewed change that widens
  `policies/` and its tests, as "Changing a policy later" says, and **Terry then applies the new
  policy version from his laptop**: CI and agents MUST NOT. The job is run again afterwards.
- **`Not authorized to perform sts:AssumeRoleWithWebIdentity` in the "Assume the deploy role"
  step** means the role's trust policy refused the OIDC token's `sub` or `aud`: the job names an
  environment, ran on a branch other than `main`, or the repository's subject is not the one the
  trust policy names (its immutable form, or its ids; see "What is here"). Terry checks it against
  the deploy-role stack and the `gh api` call there, and after a fix redeploys the role as
  "Redeploying the deploy role" says.
- **The CDK CLI's warning `current credentials could not be used to assume
  'arn:aws:iam::...:role/cdk-itinwatch-...', but are for the right account. Proceeding anyway.`**
  in the deploy step, followed by an `AccessDenied`, means the GitHub deploy role could not assume
  that bootstrap role: its inline policy or the boundary lacks it, or the bootstrap's role is
  missing. Terry checks the deploy-role stack and step 5.
- **`Could not assume role` with the message that the identity provider is not found** means the
  deploy-role stack's OIDC provider is missing or not GitHub's: Terry checks step 2.
- **A `CheckBootstrapVersion` rule failure, or `This CDK deployment requires bootstrap stack
  version '6', found ...`**, means the `CDKToolkit-itinwatch` stack is older than the version the
  template requires (6 today). Terry runs `cdk bootstrap` again, with both execution policies as in
  step 5.
- **`itinerarywatch-app: stack has no resources, skipping deployment.`** was the warning of every
  deploy before E0.2-T04-S01: while the stack was empty the CDK CLI made no CloudFormation stack,
  so those deploys proved the OIDC login and the role chain, and not the execution policy. **The
  probe's deploy is the execution policy's first real use** (D47). If every resource is later
  removed, the CLI deletes the existing stack.

## Run the checks

**Run these from `infra/`.** CI runs the same on each pull request (`.github/workflows/infra.yml`),
and a finding MUST fail it (D30).

**`cdk synth` builds the probe, the checker, the dispatcher, the rehearsal, the history function,
the notifier, the API and the sailing ids' backfill**, so it
needs the Rust toolchain that `crates/rust-toolchain.toml` pins and `cargo-lambda` 1.9.2 on the
`PATH` (`crates/README.md` says how to install them). **On the agentspace host it MUST run with
the worktree's own `CARGO_TARGET_DIR`** (D73, AGENTS.md), such as
`/home/ubuntu/.cache/itinerarywatch-target-<story>`, which `cargo lambda build` reads from the
environment like `cargo`.

**On an agent's machine they MUST run with `AWS_EC2_METADATA_DISABLED=true` and with no AWS
credential in the environment (D45)**, so that the CDK app, its tests and the CDK CLI cannot reach
the host's instance role or anything else, and fail closed. None of them needs AWS: `cdk synth`
makes no AWS call and needs no credential.

**`cdk synth` reads the instance's values from `ITINERARYWATCH_INSTANCE`**, as CI does, from
`instance.example.json` ("The instance's values"). The tests set the example themselves.

Bash:

```bash
NO_AWS="env -u AWS_ACCESS_KEY_ID -u AWS_SECRET_ACCESS_KEY -u AWS_SESSION_TOKEN -u AWS_PROFILE AWS_EC2_METADATA_DISABLED=true"
$NO_AWS uv sync --locked
$NO_AWS uv run ruff check . ../scripts/history_summary.py ../scripts/api_cname.py
$NO_AWS uv run ruff format --check . ../scripts/history_summary.py ../scripts/api_cname.py
$NO_AWS uv run mypy --strict
$NO_AWS uv run pytest
ITINERARYWATCH_INSTANCE="$(< ../instance.example.json)" $NO_AWS npx --yes aws-cdk@2.1149.0 synth
```

PowerShell:

```powershell
$env:AWS_EC2_METADATA_DISABLED = "true"
Remove-Item Env:AWS_ACCESS_KEY_ID, Env:AWS_SECRET_ACCESS_KEY, Env:AWS_SESSION_TOKEN, Env:AWS_PROFILE -ErrorAction SilentlyContinue
uv sync --locked
uv run ruff check . ../scripts/history_summary.py ../scripts/api_cname.py
uv run ruff format --check . ../scripts/history_summary.py ../scripts/api_cname.py
uv run mypy --strict
uv run pytest
$env:ITINERARYWATCH_INSTANCE = Get-Content -Raw ../instance.example.json
npx --yes aws-cdk@2.1149.0 synth
Remove-Item Env:AWS_EC2_METADATA_DISABLED, Env:ITINERARYWATCH_INSTANCE
```

- **An agent MUST NOT run `cdk bootstrap`, `cdk deploy`, `cdk diff` or `cdk destroy`**, and no AWS
  credential MAY be used on the agent host: not Terry's, and not the host's own role (D43, D45).
- **`ruff` runs with its full rule set**, and each rule turned off is listed in `pyproject.toml` with
  its reason (D30).

## The one-time bootstrap, run by Terry from his laptop

**Terry MUST run this himself, from his laptop with his own AWS CLI** (D43). It MUST NOT be run on
the agent host. After it, every deploy goes through GitHub's OIDC to the role below (D44), and no
AWS key is stored anywhere.

**These steps use Terry's own credentials, so they MUST NOT carry `AWS_EC2_METADATA_DISABLED`**:
run them in a new PowerShell window, not one where the checks above set it. **Every step MUST run
in that one window**, because later steps use the variables earlier ones set.

**Needs, on the laptop:**

- **The AWS CLI**, configured for the Sixbucks Solutions account (D46) with permission to create
  IAM policies, IAM roles, an OIDC provider, an S3 bucket, an ECR repository, an SSM parameter and
  CloudFormation stacks.
- **Node.js** at the version in the repository's `.nvmrc`, for `npx` and the CDK CLI.
- **`uv`**, which installs Python 3.15 and the pinned packages for the CDK app.
- **The `gh` CLI**, signed in to GitHub as a user who can change the repository's settings.
- **`jq`**, for bash only, to read the instance's values.
- **A clone of this repository**, on an up-to-date `main`.
- **The instance's values in a file outside the clone**, `itinerarywatch-instance.json` in the home
  folder: a copy of `instance.example.json` with every value the instance's own ("The instance's
  values"). **It MUST NOT be committed**, and it is the same JSON that step 8 puts in the
  repository variable `ITINERARYWATCH_INSTANCE`, so the laptop and CI read one set of values.

### 1. Check the identity and read the instance's values

**Check that the account is the Sixbucks Solutions one before anything is created.** Then read
the instance's values into `ITINERARYWATCH_INSTANCE`, which `cdk synth`, `cdk deploy` and step 6
read, and take its region, bootstrap qualifier and repository from it for the later steps. **Run
this from the repository's root.**

PowerShell:

```powershell
aws sts get-caller-identity
$AccountId = aws sts get-caller-identity --query Account --output text
$env:ITINERARYWATCH_INSTANCE = Get-Content -Raw "$HOME\itinerarywatch-instance.json"
$Instance = $env:ITINERARYWATCH_INSTANCE | ConvertFrom-Json
$Region = $Instance.awsRegion
$Qualifier = $Instance.bootstrapQualifier
$Repository = $Instance.githubRepository
$env:AWS_REGION = $Region
"$Region $Qualifier $Repository"
```

Bash:

```bash
aws sts get-caller-identity
ACCOUNT_ID=$(aws sts get-caller-identity --query Account --output text)
export ITINERARYWATCH_INSTANCE="$(cat "$HOME/itinerarywatch-instance.json")"
REGION=$(jq -er .awsRegion <<<"$ITINERARYWATCH_INSTANCE")
QUALIFIER=$(jq -er .bootstrapQualifier <<<"$ITINERARYWATCH_INSTANCE")
REPOSITORY=$(jq -er .githubRepository <<<"$ITINERARYWATCH_INSTANCE")
export AWS_REGION="$REGION"
echo "$REGION $QUALIFIER $REPOSITORY"
```

- **The last line prints the region, the qualifier and the repository**, such as `eu-west-1 example
  example-owner/itinerarywatch` for `instance.example.json`'s values. A blank value, or a `jq`
  error, means the file lacks it, and the bootstrap MUST NOT go on until all three print.
- **The CDK app checks every value when it runs**, in step 6, and stops naming any value that is
  missing or malformed, before anything is deployed.

### 2. Check for GitHub's OIDC provider

**An account holds one OIDC provider per URL, and agentspace shares this account (D46)**, so
GitHub's provider MAY already be there.

PowerShell and bash:

```bash
aws iam list-open-id-connect-providers --query "OpenIDConnectProviderList[].Arn" --output text
```

- **If no ARN ending in `oidc-provider/token.actions.githubusercontent.com` is listed**, go on to
  step 3; the deploy-role stack creates the provider.
- **If one is listed**, the stack MUST use it instead of creating a second, or its deploy fails.
  Check that its client IDs include `sts.amazonaws.com` (the command below prints them), then give
  `-c githubOidcProviderExists=true` to every deploy of the deploy-role stack, in step 6 and in
  each redeploy. Only that stack reads it, and CI never deploys it, so no file is changed. A
  deploy that leaves it out tries to create a second provider, fails, and rolls back.

PowerShell:

```powershell
aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${AccountId}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
```

Bash:

```bash
aws iam get-open-id-connect-provider --open-id-connect-provider-arn "arn:aws:iam::${ACCOUNT_ID}:oidc-provider/token.actions.githubusercontent.com" --query ClientIDList
```

### 3. Install the dependencies

**Run this from the repository's root.** Every later step runs from `infra/`.

PowerShell:

```powershell
Set-Location infra
uv sync --locked
```

Bash:

```bash
cd infra
uv sync --locked
```

### 4. Create the three policies

**This creates `itinerarywatch-boundary`, `itinerarywatch-cfn-exec` and
`itinerarywatch-cfn-exec-2` from the files in `policies/`** (D47), each tagged
`project: itinerarywatch`, and keeps their ARNs for step 5. All three MUST exist before the
bootstrap: the execution role is created with the two execution policies, and every role the
stacks create needs the boundary.

PowerShell:

```powershell
$BoundaryArn = aws iam create-policy --policy-name itinerarywatch-boundary --policy-document file://policies/itinerarywatch-boundary.json --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$CfnExecArn = aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document file://policies/itinerarywatch-cfn-exec.json --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$CfnExec2Arn = aws iam create-policy --policy-name itinerarywatch-cfn-exec-2 --policy-document file://policies/itinerarywatch-cfn-exec-2.json --tags "Key=project,Value=itinerarywatch" --query Policy.Arn --output text
$BoundaryArn
$CfnExecArn
$CfnExec2Arn
```

Bash:

```bash
BOUNDARY_ARN=$(aws iam create-policy --policy-name itinerarywatch-boundary --policy-document file://policies/itinerarywatch-boundary.json --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
CFN_EXEC_ARN=$(aws iam create-policy --policy-name itinerarywatch-cfn-exec --policy-document file://policies/itinerarywatch-cfn-exec.json --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
CFN_EXEC_2_ARN=$(aws iam create-policy --policy-name itinerarywatch-cfn-exec-2 --policy-document file://policies/itinerarywatch-cfn-exec-2.json --tags Key=project,Value=itinerarywatch --query Policy.Arn --output text)
echo "$BOUNDARY_ARN"
echo "$CFN_EXEC_ARN"
echo "$CFN_EXEC_2_ARN"
```

- **The last three lines print the three ARNs**, `arn:aws:iam::<account>:policy/<name>`. An empty
  line means that `create-policy` failed, and the bootstrap MUST NOT go on until all three are
  printed.
- **If a policy already exists** (`EntityAlreadyExists`), as on a second run, its ARN is fixed by
  its name, and the variable MUST be set to it by hand: in PowerShell,
  `$CfnExecArn = "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec"`, and in bash,
  `CFN_EXEC_ARN="arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec"`. If its document
  differs from the file, it MUST be updated as "Changing a policy later" says.

### 5. Bootstrap the account and region

**This creates the `CDKToolkit-<qualifier>` stack in the instance's region**, with the instance's
own qualifier, `bootstrapQualifier` (D46): an S3 bucket for assets
(`cdk-<qualifier>-assets-<account>-<region>`), an ECR repository for images, the SSM parameter
`/cdk-bootstrap/<qualifier>/version` holding the bootstrap's version, and five IAM roles
(`cdk-<qualifier>-deploy-role-...`, `cdk-<qualifier>-file-publishing-role-...`,
`cdk-<qualifier>-image-publishing-role-...`, `cdk-<qualifier>-lookup-role-...` and
`cdk-<qualifier>-cfn-exec-role-...`), each tagged `project: itinerarywatch`.

- **`--cloudformation-execution-policies` MUST be given both execution policies' ARNs from step
  4**, once each (the CDK CLI takes the flag repeated, and passes the list on comma-separated), so
  that the CloudFormation execution role (`cdk-<qualifier>-cfn-exec-role-...`) holds
  `itinerarywatch-cfn-exec` and `itinerarywatch-cfn-exec-2` and not `AdministratorAccess` (D47).
  The CDK CLI prints `Execution policies:` and the two ARNs; if it instead warns that it is using
  the default execution policy `AdministratorAccess`, or prints only one, an ARN was empty, and the
  bootstrap MUST be run again with both. CloudFormation uses that role to create the
  stacks' resources, and only the bootstrap's deploy role can pass it.
- **`--custom-permissions-boundary` MUST NOT be given**: the bootstrap would put the boundary on its
  execution role, which could then create nothing (see "What the boundary allows").
- **The bootstrap's roles trust the whole account**, as `cdk bootstrap` makes them, so any IAM
  principal in the shared account that is allowed `sts:AssumeRole` on them can use them. From
  GitHub, only the role from step 6 can.
- **The qualifier and the toolkit stack name MUST be given exactly as below**, from the
  instance's `bootstrapQualifier`: the stacks look for the bootstrap under them, and `deploy.yml`
  derives the same two from the same value.
- **The policies in `policies/` name `itinwatch` and `us-east-2`**, Terry's qualifier and region
  ("The execution policy and the boundary"). An instance with another qualifier or region MUST
  change every one of them in its copies before step 4, or its deploys are refused.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 bootstrap "aws://$AccountId/$Region" --qualifier $Qualifier --toolkit-stack-name "CDKToolkit-$Qualifier" --cloudformation-execution-policies $CfnExecArn --cloudformation-execution-policies $CfnExec2Arn --tags project=itinerarywatch
```

Bash:

```bash
npx --yes aws-cdk@2.1149.0 bootstrap "aws://${ACCOUNT_ID}/${REGION}" --qualifier "$QUALIFIER" --toolkit-stack-name "CDKToolkit-${QUALIFIER}" --cloudformation-execution-policies "$CFN_EXEC_ARN" --cloudformation-execution-policies "$CFN_EXEC_2_ARN" --tags project=itinerarywatch
```

### 6. Deploy the deploy-role stack

**This creates GitHub's OIDC provider (unless step 2 found one) and the role**, with the
`itinerarywatch-boundary` boundary, through the execution role and its scoped policy. The CDK CLI
shows the IAM changes and asks for approval; Terry reads them, then answers `y`. The stack's output
`DeployRoleArn` is the role's ARN. **An `AccessDenied` here names the action and resource the
execution policy lacks**, and the policy is then widened as "Changing a policy later" says.
**The role trusts the instance's `githubRepository`, `githubOwnerId` and `githubRepositoryId`**,
read from `ITINERARYWATCH_INSTANCE`, which step 1 set. Add `-c githubOidcProviderExists=true` if
step 2 found the provider.

PowerShell:

```powershell
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role --toolkit-stack-name "CDKToolkit-$Qualifier"
```

Bash:

```bash
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role --toolkit-stack-name "CDKToolkit-${QUALIFIER}"
```

### Redeploying the deploy role

**When a merged change alters the deploy-role stack, such as its trust policy, Terry redeploys it
from his laptop**, as in step 6, with the same identity, the same `ITINERARYWATCH_INSTANCE` and
the same `-c githubOidcProviderExists=true` if step 2 needed it, from `infra/` on an up-to-date
`main`.
CI MUST NOT deploy it, and no agent MAY. The CDK CLI shows the IAM change and asks for approval;
Terry reads it, then answers `y`. The role keeps its name and ARN, so the repository secrets do
not change. **The failed deploy run is then run again**; only the newest run on `main` MAY be run
again, since a re-run deploys its original commit.

```bash
git switch main
git pull
export ITINERARYWATCH_INSTANCE="$(cat "$HOME/itinerarywatch-instance.json")"
npx --yes aws-cdk@2.1149.0 deploy itinerarywatch-deploy-role --toolkit-stack-name "CDKToolkit-$(jq -er .bootstrapQualifier <<<"$ITINERARYWATCH_INSTANCE")"
```

### 7. Read the role ARN

PowerShell:

```powershell
$RoleArn = aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region $Region --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text
$RoleArn
```

Bash:

```bash
ROLE_ARN=$(aws cloudformation describe-stacks --stack-name itinerarywatch-deploy-role --region "$REGION" --query "Stacks[0].Outputs[?OutputKey=='DeployRoleArn'].OutputValue" --output text)
echo "$ROLE_ARN"
```

### 8. Set the two repository secrets and the instance's variable

**The two AWS values MUST be GitHub Actions secrets, not variables** (D92): neither is a
credential, but a variable is printed in clear in every workflow log that reads it, and a public
repository's logs are public. The deploy workflow reads `AWS_DEPLOY_ROLE_ARN` only (see
"Deploys"); the workflows that invoke a function read `AWS_ACCOUNT_ID` ("The repository's secrets
and variable"). **`ITINERARYWATCH_INSTANCE` is a variable**, the file from step 1 as it is: it
holds no secret and no account id, and `deploy.yml` and the by-hand workflows read it (D147 6).

PowerShell:

```powershell
gh secret set AWS_ACCOUNT_ID --repo $Repository --body $AccountId
gh secret set AWS_DEPLOY_ROLE_ARN --repo $Repository --body $RoleArn
Get-Content -Raw "$HOME\itinerarywatch-instance.json" | gh variable set ITINERARYWATCH_INSTANCE --repo $Repository
```

Bash:

```bash
gh secret set AWS_ACCOUNT_ID --repo "$REPOSITORY" --body "$ACCOUNT_ID"
gh secret set AWS_DEPLOY_ROLE_ARN --repo "$REPOSITORY" --body "$ROLE_ARN"
gh variable set ITINERARYWATCH_INSTANCE --repo "$REPOSITORY" < "$HOME/itinerarywatch-instance.json"
```

**In the web interface instead:** the repository, then Settings, then Secrets and variables, then
Actions, then the Secrets tab, then New repository secret. Add each secret's name and value there;
the variable goes in the Variables tab, with the file's whole text as its value. **A change to the
instance's values is made in the variable and in the file together**, never in the repository.

## After the notifier's first deploy, run by Terry from his laptop

**Terry MUST run these himself, one at a time and in order, after `deploy.yml` has deployed the
notifier (E0.6-T03-S01)**, from his laptop with his own AWS CLI and credentials, in a PowerShell
window with no `AWS_EC2_METADATA_DISABLED`, as in the bootstrap. No agent MAY run them (D43, D45),
and no workflow MAY put the items, since a workflow's inputs show on its public run page (D96).
Every command is in `us-east-2`. The epic's demo, E0.6-T04-S01, waits for all five steps; step 3,
SES's check of the records, MAY take the longest.

**No address MAY be committed** (D92): the files of step 5 MUST be kept outside the repository's
checkout, and nothing here is pasted into a card, a commit or a pull request.

### 1. Read the three DKIM records

PowerShell and bash:

```bash
aws cloudformation describe-stacks --stack-name itinerarywatch-app --region us-east-2 --query "Stacks[0].Outputs[?starts_with(OutputKey, 'DkimRecord')].[OutputKey,OutputValue]" --output table
```

It prints six rows: `DkimRecord1Name` and `DkimRecord1Value` to `DkimRecord3Name` and
`DkimRecord3Value`. **Each `Name` is a record's name**, such as
`<token>._domainkey.itinerarywatch.com`, and **its `Value` the target its CNAME points to**, such
as `<token>.dkim.amazonses.com`.

### 2. Add the records in Cloudflare's DNS

In Cloudflare's dashboard: the `itinerarywatch.com` zone, then DNS, then Records, then Add record,
once for each record:

| Type | Name | Target or content | Proxy status | TTL |
| --- | --- | --- | --- | --- |
| `CNAME` | `DkimRecord1Name`'s value | `DkimRecord1Value`'s value | DNS only | Auto |
| `CNAME` | `DkimRecord2Name`'s value | `DkimRecord2Value`'s value | DNS only | Auto |
| `CNAME` | `DkimRecord3Name`'s value | `DkimRecord3Value`'s value | DNS only | Auto |
| `TXT` | `_dmarc` | `v=DMARC1; p=none` | Not offered | Auto |

- **Each CNAME MUST be DNS only, the grey cloud, never proxied**: SES reads the record itself, and
  a proxied one answers with Cloudflare's addresses instead. Cloudflare takes the full name and
  shows it without the zone's suffix.
- **The DMARC record is `_dmarc.itinerarywatch.com`** with `v=DMARC1; p=none`: it asks receivers to
  deliver as usual and only says the domain has a policy. **It has no `rua` tag**: an aggregate
  report address would be an address in public DNS, and v0.6 reads no reports.

### 3. Wait for SES to show the domain verified

SES checks the records on its own, usually within minutes and at most within 72 hours.

PowerShell and bash:

```bash
aws sesv2 get-email-identity --email-identity itinerarywatch.com --region us-east-2 --query "[VerifiedForSendingStatus, DkimAttributes.Status]" --output text
```

- **Verified prints `True` and `SUCCESS`.** `False` and `PENDING` means SES has not seen the
  records yet: run it again later. `FAILED` or `TEMPORARY_FAILURE` means a record is wrong or
  proxied: check step 2.
- **In SES's console instead**: Amazon SES in `US East (Ohio)`, then Configuration, then
  Identities, then `itinerarywatch.com`: its Identity status reads Verified, and the
  Authentication tab's DomainKeys Identified Mail (DKIM) reads Successful.

### 4. Verify each address in SES's sandbox

**SES stays in its sandbox in v0.6** (D96), so it sends only to a verified address. **Terry's own
address, which the owner's item holds, and each recipient's MUST be verified**, one identity each.

In SES's console, in `US East (Ohio)`: Configuration, then Identities, then Create identity, then:

1. **Identity type**: Email address, and the address in Email address.
2. **Tags**: Add new tag, with Key `project` and Value `itinerarywatch`. The tag SHOULD be added,
   as every resource of the project carries it (D46); no send depends on it (D102).
3. **Create identity.**

**Or with the AWS CLI**, one address at a time, PowerShell and bash, with the address in place of
`<address>`:

```bash
aws sesv2 create-email-identity --email-identity <address> --tags Key=project,Value=itinerarywatch --region us-east-2
```

**No send depends on the tag** (D102): the boundary allows a send through any identity in
`us-east-2`, since SES does not give IAM an identity's tags when it authorizes one.

- **An address already verified in the account**, such as one verified before this story, SHOULD
  be given the tag too: in SES's console, its page in Identities, then the Tags tab, then Manage
  tags, then Add new tag with Key `project` and Value `itinerarywatch`, then Save changes.
- **To check an address's tags**, PowerShell and bash:

  ```bash
  aws sesv2 get-email-identity --email-identity <address> --region us-east-2 --query "[VerifiedForSendingStatus, Tags]" --output json
  ```

  It MUST print `true`, and SHOULD show a tag with `"Key": "project"` and `"Value":
  "itinerarywatch"`.

- **SES then emails the address**, from Amazon Web Services, with a subject such as "Amazon Web
  Services – Email Address Verification Request in region US East (Ohio)", holding a link.
  **The address's owner MUST click that link**, within 24 hours, or the request lapses and is made
  again with Send verification email on the identity's page. Each family member clicks the one
  sent to them.
- **The identity's status then reads Verified**, on its page in Identities. An address not verified
  makes that recipient's send fail, which `summary-run.yml` shows as failed for that recipient's
  position, and the other recipients still get theirs.
- **Each invited user's address MUST be verified the same way** while SES is in its sandbox (D104),
  before the user's first summary: an owned watch emails its owner at the address in the user's
  item, and a send to an address SES has not verified fails. The steps are in "The second user"
  below.
- **The sandbox sends at most 200 emails a day and 1 a second**, ample for one watch.
- **The first email landed in Gmail's Promotions tab**, not Primary, and the next three, minutes
  later, in Primary, by Gmail's own classification, which changes as it sees a new sending domain
  (`docs/runs/v0.6-summaries.md`, "Surprises"). **Deliverability is not yet addressed**: a custom
  MAIL FROM domain, SPF and v1.0's production access are where it would go (the T04
  demo's finding; D96 sets the sandbox until v1.0).

### 5. Put the watch's and the owner's items

**Each item is a file Terry fills in from the example, kept outside the checkout**, such as in a
folder of his home directory, so that no address can be committed.

PowerShell, from the repository's checkout:

```powershell
New-Item -ItemType Directory -Force "$HOME\itinerarywatch-items"
Copy-Item infra\watch.example.json "$HOME\itinerarywatch-items\watch.json"
Copy-Item infra\owner.example.json "$HOME\itinerarywatch-items\owner.json"
git status --short
```

**`git status --short` MUST print nothing about them**: they are outside the checkout.

**Then fill in `watch.json`** (`docs/history-table.md`, "A watch"):

- **`sk` MUST be `WATCH#` and then `id`**, and `id` a slug Terry picks of `a-z`, `0-9` and `-`,
  such as the example's `jan-2028-caribbean`.
- **`title`** is the summaries' title.
- **`searches`** holds at most one URL a line. The example's two are Terry's searches, and since
  E0.7-T04-S01 the watches' searches are the ones the dispatcher queues and the checker checks.
- **`recipients`** lists each recipient in the order the emails go: `email`, an address verified in
  step 4, and `timeZone`, an IANA name, or `{ "NULL": true }` for UTC.

**And `owner.json`** (`docs/history-table.md`, "The owner"): `email`, Terry's verified address, and
`timeZone`, an IANA name, or `{ "NULL": true }`. **`userId` MUST be left out until Terry's user
exists** (D104), and the example holds none: step 7 of "Before and after the API's first deploy"
added it on 2026-12-05, his user's UUID as `POST /login` returned it.

**From v0.7 a watch is made through the API**, as an owned watch (`infra/owned-watch.example.json`
shows its form, with a placeholder `id` and `owner`), and `watch.example.json` is the v0.6 form
Terry put by hand only for the one watch he already had, which "Moving the v0.6 watch" below moves
to his user. **A new watch MUST NOT be put from it.**

**Then put each, on the condition that no item is there yet**, so that neither overwrites one:

```powershell
aws dynamodb put-item --table-name itinerarywatch-data --region us-east-2 --item "file://$HOME\itinerarywatch-items\watch.json" --condition-expression "attribute_not_exists(pk)"
aws dynamodb put-item --table-name itinerarywatch-data --region us-east-2 --item "file://$HOME\itinerarywatch-items\owner.json" --condition-expression "attribute_not_exists(pk)"
```

- **Each prints nothing when it put the item.** `ConditionalCheckFailedException` means an item
  with that `pk` and `sk` is already there, and nothing was written.
- **To change an item later**, the same command without `--condition-expression` replaces it whole.
- **A malformed item is not fatal**: the notifier reports that watch as an error by its id, and
  decides the others (D99, D100). `summary-run.yml` for the day then shows it.

**The day's last check, or the 12:00pm UTC backstop, then decides the watch and emails its
recipients, if any of its searches changed that day.** `summary-run.yml`'s `day` run does the same
at once, and its job summary shows the decision; **it MUST NOT be run between 12:00am UTC and
that day's last check**, as "`summary-run.yml`" above says why.

## Before and after the API's first deploy, run by Terry

**Terry MUST run these himself, in order** (D114, D115, D116): steps 1 to 4 before E0.7-T04-S02
merges, and steps 5 to 7 after the deploy it starts. **Steps 5 to 7 were done on 2026-12-05.** The
AWS commands run from his laptop with his own AWS CLI and credentials, in a window with no
`AWS_EC2_METADATA_DISABLED`, as in the bootstrap, in `us-east-2`. **No agent MAY run them** (D43,
D45), and **no agent MAY hold, read or ask for the Cloudflare token** (D116).

**Steps 1 to 3 were done on 2026-12-04**: the certificate was issued at 9:02pm EST, and its id is
`apiCertificateId` in the instance's values. They are kept here for a certificate made again and
for a self-hoster, who uses their instance's region and `apiDomainName`.

### 1. Request the certificate

**The certificate MUST be in `us-east-2`**, for a regional domain name, with DNS validation and
the tag `project: itinerarywatch`, which the execution policy needs to delete it or change it.

PowerShell and bash:

```bash
aws acm request-certificate --domain-name api.itinerarywatch.com --validation-method DNS --region us-east-2 --tags Key=project,Value=itinerarywatch --query CertificateArn --output text
```

It prints the certificate's ARN, which holds the account id: **it MUST NOT be pasted into a card,
a commit, a pull request or a message** (D92).

### 2. Add its validation CNAME in Cloudflare, and wait for it to be issued

PowerShell, with the ARN step 1 printed in `$CertArn`:

```powershell
aws acm describe-certificate --certificate-arn $CertArn --region us-east-2 --query "Certificate.DomainValidationOptions[0].ResourceRecord" --output table
```

Bash, with it in `CERT_ARN`:

```bash
aws acm describe-certificate --certificate-arn "$CERT_ARN" --region us-east-2 --query "Certificate.DomainValidationOptions[0].ResourceRecord" --output table
```

- **It prints the record's `Name` and `Value`**, a CNAME. In Cloudflare's dashboard: the
  `itinerarywatch.com` zone, then DNS, then Records, then Add record, type `CNAME`, that name and
  that target, **DNS only, the grey cloud**, TTL Auto. It MUST stay in place: ACM renews the
  certificate through it.
- **Then wait until the certificate is issued**, usually within minutes:

  ```bash
  aws acm describe-certificate --certificate-arn <the ARN> --region us-east-2 --query "Certificate.Status" --output text
  ```

  It MUST print `ISSUED` before step 3.

### 3. Give the certificate's id

**Terry gives the architect only the id, the UUID after `certificate/` in the ARN, never the
ARN** (D115). It goes in the instance's values as `apiCertificateId`, in the variable
`ITINERARYWATCH_INSTANCE` and in the laptop's file together (bootstrap, step 8), and the next
deploy adds the domain, the instance's `apiDomainName`, its mapping and the outputs the CNAME step
reads.

### 4. Make the Cloudflare token, once

**One Cloudflare API token lets `deploy.yml` write the CNAME `api` itself** (D116, "Deploys"):

1. In Cloudflare's dashboard: My Profile, then API Tokens, then Create Token, then the **"Edit zone
   DNS"** template. Under Zone Resources, Include, Specific zone, **the instance's zone only**.
   Nothing else is added. Continue to summary, then Create Token.
2. **Store it only as the repository secret `CLOUDFLARE_API_TOKEN`**, and nowhere else: not in a
   file, a card, a message or a password manager an agent can read. `gh` prompts for the value, so
   that it is in no command line or shell history:

   ```bash
   gh secret set CLOUDFLARE_API_TOKEN --repo <owner>/<repository>
   ```

3. **Put the zone's id in the instance's values as `cloudflareZoneId`**, in the variable and the
   laptop's file together: it is on the zone's Overview page in Cloudflare's dashboard, under API,
   Zone ID, 32 lowercase hexadecimal characters, and is not secret. It replaced the variable
   `CLOUDFLARE_ZONE_ID` in E0.9-T01-S01, which MAY then be deleted.

**If the token is not in place by E0.7-T04-S02's merge** (D116), the CNAME step skips with a
notice, and Terry adds the CNAME by hand once, after the deploy: its name `api`, its target the
stack's output `ApiDomainTarget`, DNS only, TTL Auto. PowerShell and bash:

```bash
aws cloudformation describe-stacks --stack-name itinerarywatch-app --region us-east-2 --query "Stacks[0].Outputs[?OutputKey=='ApiDomainTarget'].OutputValue" --output text
```

**Once the token is in place, the next deploy keeps that record**: it finds the one CNAME, already
right, and writes nothing.

### 5. Invite himself in Clerk, and sign in once alone

**After the deploy, and before anyone else is invited** (D106, D114): in Clerk's dashboard,
ItineraryWatch's production instance, then Users, then Invite, Terry's own address. He accepts the
invitation, then signs in once, with no one else signed up. **The second user's invitation is "The
second user" below, in T05.**

- **As run in v0.7, on 2026-12-05, he opened <https://api.itinerarywatch.com/>, the API's demo
  page.** E0.8-T04-S01 removed that page (D139), so `GET /` on the API answers its one 404 now. A
  self-hoster, and Terry on a later instance, signs in on the web app at `webOrigin`
  (`web/README.md`, "Signing in"), which sends `POST /login` after each sign-in.
- **The sign-in works only once the CNAME is in place**, and its name has reached Terry's resolver,
  since the web app calls the API at its custom domain. A name that does not resolve yet is DNS,
  not the API.

### 6. Log in

**Signing in calls `POST /login`**: v0.7's demo page had a **Log in** button for it, and the web
app sends it itself after each sign-in. **Its answer is his user, `{"id", "email", "timeZone"}`**:
`id` is his user's UUID, the `userId` step 7 puts. The answer MUST NOT be pasted into a card, a
commit or a message, since it holds his address. **Done on 2026-12-05, through the demo page.**

### 7. Put the user's id on the owner item, and read it back

**The owner item gets `userId`, his user's UUID from step 6, on the condition that the item is
there** (D104), and is read back the same day (D108). **Done, and read back, on 2026-12-05.**

PowerShell, with the id in `$UserId`; the JSON goes through files in the folder of "After the
notifier's first deploy", step 5, so that no quoting rule of PowerShell's can change it:

```powershell
Set-Content -Encoding ascii "$HOME\itinerarywatch-items\owner-key.json" '{"pk":{"S":"OWNER"},"sk":{"S":"META"}}'
Set-Content -Encoding ascii "$HOME\itinerarywatch-items\user-id.json" ('{":u":{"S":"' + $UserId + '"}}')
aws dynamodb update-item --table-name itinerarywatch-data --region us-east-2 --key "file://$HOME\itinerarywatch-items\owner-key.json" --update-expression "SET userId = :u" --expression-attribute-values "file://$HOME\itinerarywatch-items\user-id.json" --condition-expression "attribute_exists(pk)"
aws dynamodb get-item --table-name itinerarywatch-data --region us-east-2 --key "file://$HOME\itinerarywatch-items\owner-key.json" --consistent-read --projection-expression userId
```

Bash, with it in `USER_ID`:

```bash
aws dynamodb update-item --table-name itinerarywatch-data --region us-east-2 --key '{"pk":{"S":"OWNER"},"sk":{"S":"META"}}' --update-expression "SET userId = :u" --expression-attribute-values "{\":u\":{\"S\":\"$USER_ID\"}}" --condition-expression "attribute_exists(pk)"
aws dynamodb get-item --table-name itinerarywatch-data --region us-east-2 --key '{"pk":{"S":"OWNER"},"sk":{"S":"META"}}' --consistent-read --projection-expression userId
```

- **The read MUST print the same UUID**, in lowercase with hyphens: one of another shape makes the
  owner item unreadable (`docs/history-table.md`, "The owner"), and the update MUST then be run
  again with the right one. `ConditionalCheckFailedException` means there is no owner item yet,
  and nothing was written: "After the notifier's first deploy", step 5, puts it.

## After the API's first deploy, run by Terry: the second user and the v0.6 watch's move

**Terry MUST run these himself, in order, with the architect's walk-through one step at a time**
(E0.7-T05-S01, D104, D114). The AWS commands run from his laptop as in the steps above, in
PowerShell with no `AWS_EC2_METADATA_DISABLED`, in `us-east-2`, with the JSON in files in
`$HOME\itinerarywatch-items`. **No address MAY be committed or pasted into a card or a message**
(D92). The demo's record is `docs/runs/v0.7-accounts.md`.

### The second user

**SES is in its sandbox** (D104), at least until v1.0 (D119), so **each user invited after Terry
MUST have their address verified in SES by Terry**, before the user's first summary.

1. **Verify the address in SES**, tagged `project: itinerarywatch`, as step 4 of "After the
   notifier's first deploy" does, with the address in `$Second`:

   ```powershell
   aws sesv2 create-email-identity --email-identity $Second --tags Key=project,Value=itinerarywatch --region us-east-2
   ```

   SES emails the address a link, which its owner MUST click within 24 hours.
2. **Read it back**: it MUST print `true`, and SHOULD show the tag.

   ```powershell
   aws sesv2 get-email-identity --email-identity $Second --region us-east-2 --query "[VerifiedForSendingStatus, Tags]" --output json
   ```

3. **Invite the address in Clerk's dashboard**: ItineraryWatch's production instance, then Users,
   then Invite. The invited user signs up **with a password**, verified by the code Clerk emails
   (D114), and lands on the demo page in v0.7's run, on the web app now (D139). **Each user MUST
   have a browser window of their own**, a second profile or a private window, so that the two
   sessions do not mix. **Chrome's Incognito windows share one session**, so two Incognito windows
   are one user, not two.

**A user's watches are theirs alone** (D104, D108, D113): another user's watch or user answers
the one 404, and `GET /watches` lists the caller's own.

### Moving the v0.6 watch

**Terry's real watch moves to his user under a UUID** (D104, D108), in this order, and **the order
MUST NOT change**. **Done on 2026-12-05** (`docs/runs/v0.7-accounts.md`): the watch was made at
about 10:20pm UTC and the v0.6 item deleted by 10:34pm UTC. A self-hoster runs them in this
order.

1. **Make the watch again on the web app's `/watches/new`** (`web/README.md`), signed in as Terry:
   a title of his choosing and **the exact URLs the v0.6 item holds**, as `history-show.yml` shows
   them, so that the two watches hold one URL for each search (when they differ, the least in byte
   order is the one kept, D108).
   The searches keep their ids, since an id is the SHA-256 of the adapter's canonical form and not
   of the URL, so **the history carries on**. **The v0.6 watch already holds both searches, so the
   API queues nothing and no cruise line is read** (D113). **From 11:40pm UTC the API queues no new
   search** (D113); it is checked the next day. **v0.7's run made it through the demo page**,
   which E0.8-T04-S01 removed (D139); this step is written for the web app.
2. **Read it back** from the signed-in `/`'s list of the caller's watches and from the watch's own
   page, `/watches/{id}` (`web/README.md`). v0.7's run read it back from the demo page's "List my
   watches" and "Read a watch by id".
3. **Delete the v0.6 item, after the day's notifier run and before 10:00am UTC the next day**, so
   that no UTC day decides both the old and the new watch, which would email the same searches'
   changes twice (D104). **Between the new watch and this
   delete, no run of the notifier MAY be made**, including `summary-run.yml`'s `day`. Key through a
   file; the condition makes a wrong key delete nothing. PowerShell:

   ```powershell
   Set-Content -Encoding ascii "$HOME\itinerarywatch-items\old-watch-key.json" '{"pk":{"S":"WATCHES"},"sk":{"S":"WATCH#jan-2028-caribbean"}}'
   aws dynamodb delete-item --table-name itinerarywatch-data --region us-east-2 --key "file://$HOME\itinerarywatch-items\old-watch-key.json" --condition-expression "attribute_exists(pk)"
   ```

4. **Read it back as gone**: a consistent `get-item` that prints nothing.

   ```powershell
   aws dynamodb get-item --table-name itinerarywatch-data --region us-east-2 --key "file://$HOME\itinerarywatch-items\old-watch-key.json" --consistent-read
   ```

- **`delete-item` prints nothing when it deleted the item.** `ConditionalCheckFailedException` means
  no item has that key, and nothing was deleted.
- **What stays**: every item under `SEARCH#<id>` and `SAILING#<key>`, the searches' checks,
  listings, changes, versions and alert state. The old watch's own `WATCH#jan-2028-caribbean`,
  `DAY#<date>` items stay, unread by anything; the new id's days start the next day.
- **The v0.6 watch's recipients stop getting its summary**: an owned watch emails its owner only.
- **The next day**, after 12:00pm UTC, one `history-show.yml` run and one `summary-run.yml` `day`
  run show both searches read from 10:00am UTC and the notifier's decision for the new watch.

## Changing a policy later

**A later epic that adds a service MUST widen the execution policy and the boundary in the same
change (D47)**, in `policies/`, with its tests. **Terry applies the new version himself, from his
laptop**, as in the bootstrap: no agent MAY (D43, D45). The ARNs do not change, so the bootstrap
does not need running again.

PowerShell, from `infra/`, with `$AccountId` set as in step 1:

```powershell
aws iam list-policy-versions --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${AccountId}:policy/itinerarywatch-cfn-exec" --policy-document file://policies/itinerarywatch-cfn-exec.json --set-as-default
```

Bash, from `infra/`, with `ACCOUNT_ID` set as in step 1:

```bash
aws iam list-policy-versions --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --query "Versions[].[VersionId,IsDefaultVersion]" --output text
aws iam create-policy-version --policy-arn "arn:aws:iam::${ACCOUNT_ID}:policy/itinerarywatch-cfn-exec" --policy-document file://policies/itinerarywatch-cfn-exec.json --set-as-default
```

- **The second execution policy and the boundary are updated the same way**, with
  `itinerarywatch-cfn-exec-2` or `itinerarywatch-boundary` in place of `itinerarywatch-cfn-exec` in
  both the ARN and the file name. **Each policy that changed MUST be updated**; one that did not
  MUST be left alone, so that its versions are not spent.
- **A boundary that is widened MUST be applied before the deploy that needs it**, and one that is
  narrowed only after the deploy that stops needing it, so that no running role loses a permission
  it still uses.
- **IAM keeps at most five versions of a policy.** When `list-policy-versions` shows five, the
  oldest version that is not the default MUST be deleted first, with
  `aws iam delete-policy-version --policy-arn <the same ARN> --version-id <its id, such as v1>`.
- **The new version takes effect at once**, for every role that holds the policy. An earlier one
  MAY be restored with `aws iam set-default-policy-version --policy-arn <the same ARN> --version-id
  <its id>`.

## The instance's values

**Every value that differs between instances and is not a secret comes from one JSON object, the
repository variable `ITINERARYWATCH_INSTANCE`** (D147 6, E0.9-T01-S01). `deploy.yml`'s AWS job and
its `web` job read it, and the by-hand workflows that invoke a function read its region; the CDK app
reads it from its environment, `web/`'s build and deploy read the same variable (`web/README.md`),
and on the laptop it is read from a file (bootstrap, step 1). **No file in the repository holds an
instance's values, and the code has no default for any of them.** `instance.example.json`, at the
repository's root, holds `example.com` values, a made-up key and made-up ids: CI's checks build and
synthesize with it, the tests read it, and a new instance starts from a copy of it.

| Key | Holds | `instance.example.json`'s |
| --- | --- | --- |
| `domain` | The domain the web app is served at, its Worker's custom domain: a lowercase name of two or more labels | `example.com` |
| `apiDomainName` | The API's custom domain, a lowercase name of two or more labels, which the certificate MUST name, and the CNAME the deploy writes | `api.example.com` |
| `webOrigin` | The web app's origin, which MUST be `https://` and `domain`: the one origin the API's CORS allows, the default authorized party, and the origin of the summaries' sailing links (`ITINERARYWATCH_WEB_ORIGIN`) | `https://example.com` |
| `clerkIssuer` | The instance's Clerk Frontend API URL, `https://` and a lowercase host with no path, which a session token's `iss` MUST be | `https://clerk.example.com` |
| `clerkPublicKey` | The instance's Clerk public key, as PEM text with its newlines (D111), which the JSON string writes as `\n` | A made-up key's PEM |
| `clerkPublishableKey` | Clerk's publishable key, `pk_live_` or `pk_test_` and the base64 of the Frontend API's host and `$`, which the web app loads Clerk with; it MUST name `clerkFrontendApiOrigin` | `pk_test_Y2xlcmsuZXhhbXBsZS5jb20k` |
| `clerkFrontendApiOrigin` | Clerk's Frontend API origin, `https://` and a lowercase host, which the web app's Content Security Policy allows | `https://clerk.example.com` |
| `emailDomain` | The domain the instance sends email from, which the stack makes SES's identity; its owner adds the DKIM records in its DNS ("After the notifier's first deploy") | `example.com` |
| `emailSender` | The address every email is sent from, a plain lowercase address at `emailDomain` | `summaries@example.com` |
| `awsRegion` | The AWS region every resource is in, such as `eu-west-1` | `eu-west-1` |
| `checkerScheduleTime` | The UTC time of day the dispatcher queues the day's checks, as `HH:MM`, at 11:45 or earlier, so that it is at least 15 minutes before the notifier's 12:00 UTC backstop (D101, "The day's times") | `09:30` |
| `apiCertificateId` | The id, a lowercase UUID, of the instance's ACM certificate for `apiDomainName` in `awsRegion`, never its ARN; `null` for no custom domain ("Before and after the API's first deploy") | `00000000-0000-4000-8000-000000000001` |
| `cloudflareZoneId` | The id of the Cloudflare zone that holds `apiDomainName`, 32 lowercase hexadecimal characters, which the CNAME step writes in ("Deploys"); `null` when the instance's DNS is not on Cloudflare, and the step then skips with a notice | `0123456789abcdef0123456789abcdef` |
| `githubRepository` | The `owner/name` of the instance's repository, which the deploy role trusts and the bootstrap's `gh` commands name | `example-owner/itinerarywatch` |
| `githubOwnerId` | GitHub's numeric id of the repository's owner, from the `gh api` call in "What is here", as a string or a number | `"999999990001"` |
| `githubRepositoryId` | GitHub's numeric id of the repository, from the same call | `"999999990002"` |
| `bootstrapQualifier` | The qualifier given to `cdk bootstrap --qualifier`; the toolkit stack is `CDKToolkit-<qualifier>` | `example` |

- **Every key MUST be present, and no other key MAY be**: a missing or unknown key stops synthesis
  and the web build, naming it, so that a misspelt key or a secret put in by mistake is never
  deployed. **A missing or empty variable stops them, naming `ITINERARYWATCH_INSTANCE`**, and so
  does one that is not a JSON object.
- **Every value is checked at synthesis**, against the rules the functions apply at start, and a
  malformed one stops it, naming the key: a repository or qualifier that is not a plain name, such
  as one holding `*`; an id that is not a number; a region that is not a region's name; a domain
  that is not a lowercase name of two or more labels; a sender that is not a plain lowercase
  address, or is at any other domain than `emailDomain`, a subdomain included; a certificate id
  that is not a lowercase UUID or `null`; a zone id that is not 32 lowercase hexadecimal
  characters or `null`; an issuer or origin not of its shape (the crate's rule, `https://` and a lowercase
  host of at most 253 characters, and a little more, since a label of the host is at most 63); a
  key that is not a PEM public key; a publishable key that does not name `clerkFrontendApiOrigin`;
  and the API's variables together over Lambda's 4 KB. The web build checks the values it reads
  the same way (`web/README.md`).
- **The values hold no secret and no account id**, which is why a variable, printed in clear in a
  public repository's logs, MAY hold them. **No secret MAY be put in them**: the web app's part is
  built into the page every visitor loads.
- **A change to the values is made in the variable and in the laptop's file together**, and the
  next deploy on `main` applies it. A changed `bootstrapQualifier` or `awsRegion` needs a new
  bootstrap and new policies first; a changed `githubRepository` or id needs the deploy-role stack
  redeployed from the laptop.

## For a self-hoster

**A self-hosted instance (D3) needs an AWS account and runs the same steps**, with its own
instance's values ("The instance's values") in its variable and its laptop's file. Three more
settings are CDK context. The first two are read only by the deploy-role stack, which is deployed
from the laptop, so they are given there with `-c key=value`; the third is the application
stack's, which CI deploys, so a self-hoster who needs it sets it in `cdk.json`'s `context` block:

| Context key | Default | Change it to |
| --- | --- | --- |
| `githubBranch` | `main` | The one branch allowed to deploy |
| `githubOidcProviderExists` | `false` | `true` if the account already has GitHub's OIDC provider: an account holds one provider per URL, so the stack then uses it instead of creating a second (bootstrap, step 2) |
| `clerkAuthorizedParties` | `["<webOrigin>"]` | A non-empty JSON list of the origins a session token's `azp` MAY name; the default follows `webOrigin`, and a list given here replaces it whole |

- **The self-hoster's repository MUST have GitHub's immutable OIDC subject switched on**
  (`use_immutable_subject: true` in that call), since the trust policy names that form only.
- **The context is checked at synthesis too**: a branch that is not a plain name, a
  `githubOidcProviderExists` that is not `true` or `false`, or a list of parties that is empty or
  not a JSON list of origins, stops it.
- **`githubOidcProviderExists` MUST NOT be changed after the deploy-role stack is first deployed**:
  turning it on would delete the provider the stack created, and turning it off would try to create
  a second one.
- **The policies in `policies/` name Terry's qualifier, `itinwatch`, and region, `us-east-2`**: an
  instance with another qualifier or region MUST change every one of them in its copies before
  bootstrap step 4, since the policies name the bootstrap's bucket, parameter and roles and every
  resource's region.
- **A self-hoster's own repository holds its own `CLOUDFLARE_API_TOKEN`**, or none, when its DNS
  is not on Cloudflare: its `cloudflareZoneId` is then `null`, the CNAME step skips with a notice,
  and its owner points the CNAME at `ApiDomainTarget` by hand.
- **A self-hoster's own repository holds its own `CLOUDFLARE_WORKERS_TOKEN` and
  `CLOUDFLARE_ACCOUNT_ID`**, or neither: the web app's deploy step then skips with a notice, and
  its owner serves `web/`'s build some other way, at `domain` (`web/README.md`).
