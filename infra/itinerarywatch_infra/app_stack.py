"""The application stack: the tables, the queue, the functions, their schedules and roles, SES."""

from pathlib import Path
from typing import TYPE_CHECKING

from aws_cdk import CfnOutput, Duration, IStackSynthesizer, RemovalPolicy, Stack
from aws_cdk import aws_dynamodb as dynamodb
from aws_cdk import aws_iam as iam
from aws_cdk import aws_lambda as lambda_
from aws_cdk import aws_logs as logs
from aws_cdk import aws_scheduler as scheduler
from aws_cdk import aws_ses as ses
from aws_cdk import aws_sqs as sqs
from cargo_lambda_cdk import BundlingOptions, RustFunction

from itinerarywatch_infra.api import add_api
from itinerarywatch_infra.config import (
    CHECKER_EXECUTION_ROLE_NAME,
    CHECKER_FUNCTION_NAME,
    CHECKER_NOTIFIER_VARIABLE,
    CHECKER_QUEUE_VARIABLE,
    CHECKER_TABLE_VARIABLE,
    CHECKS_DEAD_LETTER_QUEUE_NAME,
    CHECKS_QUEUE_NAME,
    DATA_TABLE_NAME,
    DISPATCHER_EXECUTION_ROLE_NAME,
    DISPATCHER_FUNCTION_NAME,
    DISPATCHER_QUEUE_VARIABLE,
    DISPATCHER_SCHEDULE_NAME,
    DISPATCHER_SCHEDULE_ROLE_NAME,
    GITHUB_OIDC_AUDIENCE,
    GITHUB_OIDC_HOST,
    HISTORY_EXECUTION_ROLE_NAME,
    HISTORY_FUNCTION_NAME,
    HISTORY_INVOKER_ROLE_NAME,
    NOTIFIER_EXECUTION_ROLE_NAME,
    NOTIFIER_FUNCTION_NAME,
    NOTIFIER_SCHEDULE_NAME,
    NOTIFIER_SCHEDULE_ROLE_NAME,
    NOTIFIER_SENDER_VARIABLE,
    NOTIFIER_WEB_ORIGIN_VARIABLE,
    PROBE_EXECUTION_ROLE_NAME,
    PROBE_FUNCTION_NAME,
    PROBE_INVOKER_ROLE_NAME,
    PROJECT_TAG_KEY,
    PROJECT_TAG_VALUE,
    REHEARSAL_EXECUTION_ROLE_NAME,
    REHEARSAL_FUNCTION_NAME,
    REHEARSAL_TABLE_NAME,
    SAILING_IDS_EXECUTION_ROLE_NAME,
    SAILING_IDS_FUNCTION_NAME,
    TABLE_PARTITION_KEY,
    TABLE_SORT_KEY,
    api_config,
    checker_config,
    email_config,
    environment,
)

if TYPE_CHECKING:
    from constructs import Construct

    from itinerarywatch_infra.config import CheckerConfig, EmailConfig, Instance

# The probe crate's manifest, in the Cargo workspace beside this folder. cargo-lambda-cdk builds
# it with `cargo lambda build --release --arm64 --bin probe --locked` (D35, D38).
PROBE_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "probe" / "Cargo.toml"

# The probe's timeout is sized so that Lambda never cuts off a read before its own adapter gives up
# (E0.4-T01-S02, E0.5-T03-S02). Each transport sets reqwest's blocking `timeout` of 15 seconds
# (`celebrity` and `norwegian`, `src/transport.rs`), but reqwest 0.13.5 gives that window once to
# connect, send and read the headers, and again, fresh, to read the body (`bytes()`), so one
# request MAY take 2 x 15 s = 30 s. The two lines are read at once, each on its own blocking thread
# (D50), so the slower line sets the time, not their sum:
#   Celebrity: at most 5 pages in turn (D57, `celebrity::MAX_PAGES`)   5 x 30 s = 150 s
#   Norwegian: the adapter's deadline (D89, `norwegian::DEADLINE`)                780 s
#   The probe's reads: the slower of the two                                      780 s
# Norwegian's read stops before it starts a request with less than 30 s of its deadline left
# (`norwegian::REQUEST_ALLOWANCE`), and so it never outlasts 780 s, whatever Norwegian's speed: its
# at most 49 requests (`norwegian::MAX_REQUESTS`) at 30 s each would take longer, so a slow site
# ends the read at the deadline, as `incomplete`.
# 30 s more are left for the client's start, the runtime and the answer: 810 s, under Lambda's
# longest timeout, 900 s. The crates' limits are pinned against these numbers in
# `tests/test_probe.py`, and `probe-run.yml`'s read timeout and job timeout are above it.
READER_REQUEST_TIMEOUT_SECONDS = 15
# The windows one request MAY use: the headers' and then the body's.
REQUEST_WINDOWS = 2
CELEBRITY_MAX_REQUESTS = 5
NORWEGIAN_MAX_REQUESTS = 49
NORWEGIAN_DEADLINE_SECONDS = 780
NORWEGIAN_REQUEST_ALLOWANCE_SECONDS = REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS
PROBE_READS_SECONDS = max(
    CELEBRITY_MAX_REQUESTS * REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS,
    NORWEGIAN_DEADLINE_SECONDS,
)
PROBE_HEADROOM_SECONDS = 30
PROBE_TIMEOUT = Duration.seconds(PROBE_READS_SECONDS + PROBE_HEADROOM_SECONDS)
PROBE_MEMORY_MIB = 256
PROBE_LOG_RETENTION = logs.RetentionDays.ONE_MONTH

# The checker crate's manifest (E0.4-T03-S01), built as the probe is, with `--bin checker-lambda`.
CHECKER_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "checker-lambda" / "Cargo.toml"
CHECKER_BINARY = "checker-lambda"

# The checker checks one search an invocation (E0.5-T03-S01, D86, D104), so its timeout is the
# slower line's read, the store's calls for that search and headroom, and does not grow with the
# number of searches. It is Lambda's longest, 900 s, a constant, so that Lambda never cuts off a
# read before its own adapter gives up:
#   Celebrity's read: at most 5 pages in turn (D57), each two 15 s windows, as the probe's
#                                                                    5 x 2 x 15 s = 150 s
#   Norwegian's read: its own deadline (D89, `norwegian::DEADLINE`); before each request the
#   adapter stops unless two 15 s windows are left, so the read ends within it        780 s
#   The slower line's read                                                            780 s
#   The store's calls for the search                                                   60 s
#   The start, the clients and the answer                                              30 s
#                                                                                     870 s
# which is inside the 900 s timeout, with 30 s to spare; `tests/test_checker.py` pins the sum.
#
# The store's 60 s: a check makes a few calls for the search (its META item, its check read
# twice, its state) and about five for each sailing read (its id item, its latest version, at most
# one seen version, its version and its listing written), plus a change for each one new, changed
# or removed, and its lookup and id item put for each one listed for the first time (E0.8-T06-S01,
# D143). Each call is bounded by the DynamoDB client's own configuration in
# `crates/checker-lambda` (`DYNAMODB_CALL_TIMEOUT`): 5 s an attempt, at most 3 attempts, 15 s a call
# in all, every wait included. A call within the region takes tens of milliseconds, so 60 s holds
# about a thousand of them, and still holds four calls at their full 15 s. It is not sized for
# every call at its worst: a check cut off in its writes is finished by the next one, since its
# check item is written last and is the commit point (D66), so running out costs that search its
# check for the day, never a duplicate or a lost version. The crates' limits are pinned against
# these numbers in `tests/test_checker.py`.
CELEBRITY_READ_SECONDS = CELEBRITY_MAX_REQUESTS * REQUEST_WINDOWS * READER_REQUEST_TIMEOUT_SECONDS
NORWEGIAN_READ_DEADLINE_SECONDS = NORWEGIAN_DEADLINE_SECONDS
CHECKER_READ_SECONDS = max(CELEBRITY_READ_SECONDS, NORWEGIAN_READ_DEADLINE_SECONDS)
DYNAMODB_CALL_TIMEOUT_SECONDS = 15
CHECKER_STORE_SECONDS_PER_SEARCH = 60
CHECKER_HEADROOM_SECONDS = 30
LAMBDA_MAX_TIMEOUT_SECONDS = 900
CHECKER_TIMEOUT_SECONDS = LAMBDA_MAX_TIMEOUT_SECONDS
CHECKER_MEMORY_MIB = 256
CHECKER_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The checker is the checks queue's consumer (E0.7-T04-S01, D104): an SQS event source mapping
# gives it one message an invocation. Each message's group is its cruise line, and SQS delivers no
# message of a group while another of it is in flight, so each line is read by one check at a time
# and the lines in parallel: at most one invocation a line.
CHECKS_BATCH_SIZE = 1
# The lines with an adapter, `sailing::CruiseLine`'s variants (`tests/test_checker.py` pins them).
CHECKER_LINES = 2
# The mapping's maximum concurrency: one invocation a line, and never below 2, the least Lambda's
# maximum-concurrency setting allows.
CHECKS_MAX_CONCURRENCY = max(2, CHECKER_LINES)
# Invocations made by hand at once: `check-run.yml` invokes the checker one search at a time
# (`max-parallel: 1`), and two runs never overlap (its `concurrency` group).
CHECKER_HAND_INVOCATIONS = 1
# Slots above those, as a margin against throttling (D117), as AWS's guide to Lambda's SQS trigger
# recommends where a function's concurrency is reserved: the trigger's pollers MAY briefly invoke
# more than its maximum concurrency while they scale.
CHECKER_THROTTLE_MARGIN = 2
# The checker's reserved concurrency, 5: the mapping's maximum, 2, one run by hand, and the margin
# of 2, so that **no invocation the mapping makes is throttled**. A throttled invocation is retried
# by the trigger until its message's visibility timeout runs out; the message then goes back to the
# queue, and with `maxReceiveCount` 1 its next receive moves it to the dead-letter queue, unchecked.
# A run by hand that finds no slot is throttled itself, synchronously, and its job fails with
# nothing checked, to be run again.
CHECKER_RESERVED_CONCURRENCY = (
    CHECKS_MAX_CONCURRENCY + CHECKER_HAND_INVOCATIONS + CHECKER_THROTTLE_MARGIN
)
# The queue's visibility timeout: six times the checker's timeout, as Lambda's SQS trigger asks,
# so that a message is never visible again while its check may still run.
CHECKS_VISIBILITY_TIMEOUT_SECONDS = 6 * CHECKER_TIMEOUT_SECONDS
# No retry (D57, D89, D104): a message is received once, and one whose invocation failed moves
# to the dead-letter queue on its next receive.
CHECKS_MAX_RECEIVE_COUNT = 1
# How long the queue keeps a message: one day. A message MUST be handled within the UTC day it is
# sent (D101), which is at most 24 hours, so none expires, unread and silently, on its own day; and
# one left past that day is dropped by the checker as stale anyway (`crates/checker-lambda`,
# `queue.rs`), so a longer retention only keeps waste.
CHECKS_RETENTION = Duration.days(1)
# How long the dead-letter queue keeps a failed message: 14 days, SQS's longest, so that a failed
# check MAY be looked at long after it failed. A FIFO dead-letter queue counts from the move.
CHECKS_DEAD_LETTER_RETENTION = Duration.days(14)
# The SQS actions the checker's role holds on the queue, for the mapping to receive, delete and
# hide its messages and read the queue's attributes, and nothing wider.
CHECKER_QUEUE_ACTIONS = (
    "sqs:ChangeMessageVisibility",
    "sqs:DeleteMessage",
    "sqs:GetQueueAttributes",
    "sqs:ReceiveMessage",
)
# The DynamoDB actions `store::DynamoStore` calls, and no other: `GetItem` and `Query` to read,
# `PutItem` and `DeleteItem` to write, each on the data table alone.
CHECKER_TABLE_ACTIONS = (
    "dynamodb:DeleteItem",
    "dynamodb:GetItem",
    "dynamodb:PutItem",
    "dynamodb:Query",
)

# The rehearsal's crate (E0.4-T03-S02), built as the checker is, with `--bin rehearsal-lambda`.
REHEARSAL_MANIFEST = (
    Path(__file__).resolve().parents[2] / "crates" / "rehearsal-lambda" / "Cargo.toml"
)
REHEARSAL_BINARY = "rehearsal-lambda"

# The rehearsal makes no request: its responses are compiled into it. Since E0.6-T01-S04 each step
# checks two searches, Celebrity's and Norwegian's. Its timeout is its DynamoDB calls, each bounded
# as the checker's are (`DYNAMODB_CALL_TIMEOUT`, 15 s a call with its retries):
#   Step 1 empties the table: one Scan page and a DeleteItem an item. After step 4 the table holds
#   about 50 items (2 searches, 8 checks, 8 listings, 4 changes, 10 versions, and since
#   E0.8-T06-S01 8 sailings' ids and their 8 lookups)                                       30 s
#   Each search's check, as the checker's store budget for one search             2 x 60 s = 120 s
#   Each search's history: 3 queries and one a sailing listed                     2 x 30 s =  60 s
#   The start, the client and the answer                                                    30 s
#   A margin above that sizing, the architect's call                                        60 s
#                                                                                         300 s
# Each 30 s holds two calls at their full 15 s, and hundreds at the tens of milliseconds a call
# takes within the region. Running out costs the step, never the history: a check cut off is
# finished by the next one (D66), and step 1 MAY be run again.
REHEARSAL_SEARCHES = 2
REHEARSAL_EMPTY_SECONDS = 30
HISTORY_READ_SECONDS_PER_SEARCH = 30
REHEARSAL_HEADROOM_SECONDS = 30
REHEARSAL_MARGIN_SECONDS = 60
REHEARSAL_TIMEOUT_SECONDS = (
    REHEARSAL_EMPTY_SECONDS
    + REHEARSAL_SEARCHES * (CHECKER_STORE_SECONDS_PER_SEARCH + HISTORY_READ_SECONDS_PER_SEARCH)
    + REHEARSAL_HEADROOM_SECONDS
    + REHEARSAL_MARGIN_SECONDS
)
REHEARSAL_MEMORY_MIB = 256
# One step at a time: two steps at once would race on the one table (step 1 empties it).
REHEARSAL_RESERVED_CONCURRENCY = 1
REHEARSAL_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The DynamoDB actions the rehearsal calls through `store::DynamoStore`, and no other: the
# checker's four, and the Scan with which step 1 finds every item to delete, all on the rehearsal's
# table alone.
REHEARSAL_TABLE_ACTIONS = (
    "dynamodb:DeleteItem",
    "dynamodb:GetItem",
    "dynamodb:PutItem",
    "dynamodb:Query",
    "dynamodb:Scan",
)

# The history function's crate (E0.4-T03-S02), built with `--bin history-lambda`.
HISTORY_MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "history-lambda" / "Cargo.toml"
HISTORY_BINARY = "history-lambda"
# The history function reads one page of the watches' searches an invocation (E0.7-T02-S02,
# `history_lambda::PAGE_SIZE`), each search's history 30 s at most, as the rehearsal's, and makes
# no request: 10 x 30 s + 30 s for the start, the client and the answer = 330 s, however many
# searches the watches hold. Its timeout stays Lambda's longest, 900 s, so that the workflow's read
# timeout, which MUST be longer, is one constant.
HISTORY_PAGE_SIZE = 10
HISTORY_HEADROOM_SECONDS = 30
HISTORY_PAGE_SECONDS = (
    HISTORY_PAGE_SIZE * HISTORY_READ_SECONDS_PER_SEARCH + HISTORY_HEADROOM_SECONDS
)
HISTORY_TIMEOUT_SECONDS = LAMBDA_MAX_TIMEOUT_SECONDS
HISTORY_MEMORY_MIB = 256
HISTORY_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The one DynamoDB action the history function calls: each of `history_view::history_of`'s reads,
# and the watches' read, is a Query, on the data table alone.
HISTORY_TABLE_ACTIONS = ("dynamodb:Query",)

# The sailing ids' backfill's crate (E0.8-T06-S01, D143, 4), built as the checker is, with
# `--bin sailing-ids-lambda`.
SAILING_IDS_MANIFEST = (
    Path(__file__).resolve().parents[2] / "crates" / "sailing-ids-lambda" / "Cargo.toml"
)
SAILING_IDS_BINARY = "sailing-ids-lambda"
# The backfill makes no request to a cruise line: its time is its DynamoDB calls, each bounded as
# the checker's are (`DYNAMODB_CALL_TIMEOUT`, 15 s a call with its retries). A run makes:
#   The sailings, found by their first versions: one Scan, a call for each page of it  1 call a page
#   Each sailing: its id item read; for one with none, its lookup and its id item put; and
#   for one a check made an id for meanwhile, its id item read again and its own lookup
#   deleted                                                                     at most 5 calls
# The sailings are not configuration, so no sum bounds every run, and the timeout is Lambda's
# longest, 900 s, as the notifier's and the dispatcher's are. 900 s holds 58 calls at their full
# 15 s, and a call within the region takes tens of milliseconds, so it holds thousands. After the
# first run every sailing has its id, and a run is the Scan and one GetItem a sailing. A run cut off
# by the timeout keeps the ids it made, and fails, and so does the deploy's `sailing-ids` job; the
# job run again finishes the rest, since a sailing that has its id keeps it (D143, 2).
SAILING_IDS_TIMEOUT_SECONDS = LAMBDA_MAX_TIMEOUT_SECONDS
SAILING_IDS_MEMORY_MIB = 256
# One run at a time. Two at once are safe, since each id is made by D104's identity pattern, but the
# deploy makes one a push, and deploys never overlap.
SAILING_IDS_RESERVED_CONCURRENCY = 1
SAILING_IDS_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The DynamoDB actions the backfill calls through `store::DynamoStore`, and no other (D143, 4): the
# Scan that finds every sailing, `GetItem` to read an id item, `PutItem` to put a lookup and an id
# item, and `DeleteItem` for the lookup of a writer that lost, on the data table alone.
SAILING_IDS_TABLE_ACTIONS = (
    "dynamodb:DeleteItem",
    "dynamodb:GetItem",
    "dynamodb:PutItem",
    "dynamodb:Scan",
)

# The notifier's crate (E0.6-T02-S01, E0.6-T03-S01), built as the checker is, with
# `--bin notifier-lambda`.
NOTIFIER_MANIFEST = (
    Path(__file__).resolve().parents[2] / "crates" / "notifier-lambda" / "Cargo.toml"
)
NOTIFIER_BINARY = "notifier-lambda"
# The notifier makes no request to a cruise line: its time is its calls, each bounded as the
# checker's DynamoDB calls are (`DYNAMODB_CALL_TIMEOUT`: 3 s to connect, 5 s an attempt, at most 3
# attempts, 15 s a call in all), SES's `SendEmail` too (`crates/notifier-lambda`, `ses.rs`). A run
# makes, at most:
#   The owner, read once                                                               1 call
#   The watches, listed twice (D112): once for the day's searches and once to decide each
#   watch, each one Query, a call for each page of them                     2 x 1 call a page
#   Each configured search's alert: its state and its check read, its new state put     3 calls
#   The owner's day: its claim and the read of a lost one, the one email, and its result
#   read, put and read again when the put's condition fails                            6 calls
#   Each watch: for each of its searches, at most one a line (D2), its check and its day's
#   changes read; its claim and the read of a lost one; its result read, put and read
#   again                                                                    2 x 2 + 2 + 3 = 9 calls
#   and, beyond those, two version reads for each change of the day, one id read for each
#   sailing a summary links (E0.8-T06-S01, D143), and one SendEmail for each recipient.
# The watches, their recipients and the day's changes are not configuration, so no sum bounds every
# run, and the timeout is Lambda's longest, 900 s, as the checker's and the history function's are.
# Terry's instance, with its two searches and one watch, makes 1 + 2 + 2 x 3 + 6 + 9 = 24 calls
# before its sends and version reads; at the full 15 s each that is 360 s, and with 30 s for the
# start, the clients and the answer, 390 s, which leaves 510 s, 34 more calls at their full 15 s,
# for the sends, version reads and id reads. A call within the region takes tens of milliseconds,
# so 900 s holds thousands. Running out costs a watch's day, never a duplicate: a watch is claimed
# before its sends, so one cut off after its claim is reported as a claim with no result and never
# sent again by itself (D96), and one never reached stays unclaimed, for a later run that day, such
# as `summary-run.yml`'s. `tests/test_notifier.py` pins the sum.
NOTIFIER_OWNER_CALLS = 1
NOTIFIER_WATCHES_CALLS = 2
NOTIFIER_ALERT_CALLS_PER_SEARCH = 3
NOTIFIER_OWNER_DAY_CALLS = 6
NOTIFIER_SEARCHES_PER_WATCH = 2
NOTIFIER_READS_PER_WATCH_SEARCH = 2
NOTIFIER_CLAIM_CALLS = 2
NOTIFIER_RESULT_CALLS = 3
NOTIFIER_HEADROOM_SECONDS = 30
NOTIFIER_TIMEOUT_SECONDS = LAMBDA_MAX_TIMEOUT_SECONDS
NOTIFIER_MEMORY_MIB = 256
# One invocation at a time. Two runs at once are safe, since every watch's day and the owner's are
# claimed by a conditional write, but SES's sandbox sends at most one email a second, and one run
# sends its emails one after another. With one at a time, `summary-run.yml` invoked while the
# schedule's run is going is throttled and its job fails, to be run again; the schedule's own
# invocation is asynchronous, so a throttle never loses it: Lambda keeps a throttled asynchronous
# event and tries it again for up to 6 hours, whatever its retry attempts.
NOTIFIER_RESERVED_CONCURRENCY = 1
NOTIFIER_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The DynamoDB actions the notifier calls through `store::DynamoStore`, and no other: `GetItem` (the
# owner, a check, a version, a day's claim and an alert state), `Query` (the watches and a search's
# changes) and `PutItem` (a day's claim and its result, and an alert state). It deletes and scans
# nothing. A day's run uses the data table alone; a rehearsal reads the owner from the data table
# and reads and writes the rehearsal's table, so the role holds the three on both.
NOTIFIER_TABLE_ACTIONS = (
    "dynamodb:GetItem",
    "dynamodb:PutItem",
    "dynamodb:Query",
)
# The DKIM key SES makes for the domain identity, Easy DKIM's longer one.
DKIM_KEY_LENGTH = "RSA_2048_BIT"
# The three DKIM CNAME records SES gives for the identity, each an output of the stack as two:
# `DkimRecord<n>Name` and `DkimRecord<n>Value`, which Terry adds in Cloudflare's DNS
# (infra/README.md, "After the notifier's first deploy").
DKIM_RECORDS = 3

# The dispatcher's crate (E0.7-T02-S02), built as the checker is, with `--bin dispatcher-lambda`.
DISPATCHER_MANIFEST = (
    Path(__file__).resolve().parents[2] / "crates" / "dispatcher-lambda" / "Cargo.toml"
)
DISPATCHER_BINARY = "dispatcher-lambda"
# The dispatcher makes no request to a cruise line: its time is its calls, each bounded as the
# checker's are (`DYNAMODB_CALL_TIMEOUT`, 15 s a call with its retries; its SQS client has the same
# bounds, `dispatcher_lambda::sqs_config`). A run makes:
#   The watches, listed once: one Query, a call for each page of them            1 call a page
#   One SendMessageBatch for each 10 of the day's searches (`BATCH_SIZE`)       1 call a batch
# The watches and their searches are not configuration, so no sum bounds every run, and the timeout
# is Lambda's longest, 900 s, as the notifier's is. Terry's instance, with its one watch and two
# searches, makes 1 + 1 = 2 calls: 30 s at their full 15 s each, and with 30 s for the start, the
# clients and the answer, 60 s. 900 s holds 58 calls at their full 15 s, one page of watches and 57
# batches, 570 searches; a call within the region takes tens of milliseconds, so it holds
# thousands. A run cut off by the timeout has sent the batches before it, and fails, and the
# searches it did not queue are checked the next day, or queued by the API as they are added.
DISPATCHER_WATCHES_CALLS = 1
DISPATCHER_BATCH_SIZE = 10
DISPATCHER_HEADROOM_SECONDS = 30
DISPATCHER_TIMEOUT_SECONDS = LAMBDA_MAX_TIMEOUT_SECONDS
DISPATCHER_MEMORY_MIB = 256
# One run at a time. A second run the same day queues nothing twice within SQS's five minutes of
# deduplication, and an attempt is claimed before each read, so two runs are safe, but one is all
# the schedule makes. Its schedule's invocation is asynchronous, so a throttle never loses it.
DISPATCHER_RESERVED_CONCURRENCY = 1
DISPATCHER_LOG_RETENTION = logs.RetentionDays.ONE_MONTH
# The one DynamoDB action the dispatcher calls: the watches' Query, on the data table alone.
DISPATCHER_TABLE_ACTIONS = ("dynamodb:Query",)
# The one SQS action it calls, for `SendMessageBatch`, on the checks queue alone.
DISPATCHER_QUEUE_ACTIONS = ("sqs:SendMessage",)


class AppStack(Stack):
    """ItineraryWatch's application stack.

    It holds the tables (E0.4-T01-S03): `itinerarywatch-data`, which keeps the history and is
    retained (D10, D37), and `itinerarywatch-rehearsal`, in the same layout, which goes with the
    stack. It holds the probe (E0.2-T04-S01) too: a Rust Lambda function that reads one fixed
    Celebrity search and one fixed Norwegian search, its log group, and the role `probe-run.yml`
    assumes to invoke it (D51). And it holds the checker (E0.4-T03-S01): a Rust Lambda function
    that checks one search of the watches an invocation into the data table, and its log group;
    since E0.7-T04-S01 it is triggered by the checks queue, a FIFO queue with a dead-letter queue,
    which the dispatcher, a Rust Lambda function with its log group, role and daily schedule, fills
    with the day's searches. And it
    holds the rehearsal and the history function (E0.4-T03-S02), each with its log group and its
    role, and the role `rehearsal-run.yml`, `history-show.yml` and `check-run.yml` assume to invoke
    them and the checker. And it holds the notifier (E0.6-T03-S01): SES's domain identity with Easy
    DKIM, whose three DKIM records are the stack's outputs, a Rust Lambda function that emails each
    watch's daily summary and the owner's alert through it, its log group and role, and one daily
    EventBridge Scheduler schedule, the backstop at 12:00 UTC, with a role of its own; the checker
    MAY invoke it too, and the same GitHub role, assumed by `summary-run.yml`. And it holds the API
    (E0.7-T04-S02, `api.py`): an HTTP API whose one route sends every request to a Rust Lambda
    function, with its log group and role, and, once the owner's certificate's id is configured,
    its custom domain; and the function's warming schedule, every 3 minutes, with a role of its
    own (E0.8-T02-S03, D129). And it holds the sailing ids' backfill (E0.8-T06-S01, D143): a Rust
    Lambda function that gives every sailing in the data table its id, with its log group and
    role, which the same GitHub role, assumed by `deploy.yml`'s `sailing-ids` job, MAY invoke.
    Later stories add the rest of the backend (D34).

    `data_table` and `rehearsal_table` are the two tables, and `checks_queue` the checks queue, for
    the functions that later stories grant access to them: E0.7-T04-S02's API sends to the queue.
    """

    data_table: dynamodb.Table
    rehearsal_table: dynamodb.Table
    checks_queue: sqs.Queue

    def __init__(
        self,
        scope: Construct,
        construct_id: str,
        *,
        synthesizer: IStackSynthesizer,
        github_subject: str,
        instance: Instance,
    ) -> None:
        """Create the stack in the instance's region, with the probe role trusting `github_subject`.

        Its environment (`config.environment`), the dispatcher's schedule time, SES's domain and
        sender, and the API's settings are the instance's values, checked when they were read
        (`config.parse_instance`).
        """
        super().__init__(
            scope,
            construct_id,
            env=environment(instance),
            synthesizer=synthesizer,
            tags={PROJECT_TAG_KEY: PROJECT_TAG_VALUE},
        )
        self.data_table = self._data_table()
        self.rehearsal_table = self._rehearsal_table()
        # GitHub's OIDC provider is the deploy-role stack's (D43, D48): it is referenced by its
        # ARN, which its URL fixes, and MUST NOT be created here (D51). Both invoker roles trust it.
        provider = iam.OpenIdConnectProvider.from_open_id_connect_provider_arn(
            self,
            "GitHubOidcProvider",
            f"arn:aws:iam::{self.account}:oidc-provider/{GITHUB_OIDC_HOST}",
        )
        probe = self._probe()
        self._probe_invoker(probe, provider, github_subject)
        config = checker_config(instance)
        self.checks_queue = self._checks_queue()
        rehearsal = self._rehearsal()
        history = self._history()
        sailing_ids = self._sailing_ids()
        email = email_config(instance)
        # The API's settings, the web app's origin among them, which the notifier's sailing links
        # name too (E0.8-T03-S02, D124).
        api = api_config(self, instance)
        identity = self._email_identity(email)
        notifier = self._notifier(email, identity, api.web_origin)
        self._notifier_schedule(notifier, config)
        checker = self._checker(self.checks_queue, notifier)
        dispatcher = self._dispatcher(self.checks_queue)
        self._dispatcher_schedule(dispatcher, config)
        self._history_invoker(
            [checker, rehearsal, history, notifier, sailing_ids], provider, github_subject
        )
        # The API (E0.7-T04-S02), in `api.py`, which queues a search no watch held before on the
        # checks queue (D113).
        add_api(
            self,
            table=self.data_table,
            queue=self.checks_queue,
            config=api,
        )

    def _data_table(self) -> dynamodb.Table:
        # The history MUST NOT be discarded (D10): the table is kept when the stack is deleted or
        # the resource replaced, DynamoDB refuses to delete it while deletion protection is on, and
        # point-in-time recovery restores it to any second of the last 35 days. `Table` makes an
        # `AWS::DynamoDB::Table`, which the execution policy covers; `TableV2` makes an
        # `AWS::DynamoDB::GlobalTable`, whose handlers also call Application Auto Scaling and
        # CloudWatch, which it does not (infra/README.md, "The tables").
        return dynamodb.Table(
            self,
            "DataTable",
            table_name=DATA_TABLE_NAME,
            partition_key=dynamodb.Attribute(
                name=TABLE_PARTITION_KEY,
                type=dynamodb.AttributeType.STRING,
            ),
            sort_key=dynamodb.Attribute(name=TABLE_SORT_KEY, type=dynamodb.AttributeType.STRING),
            billing_mode=dynamodb.BillingMode.PAY_PER_REQUEST,
            removal_policy=RemovalPolicy.RETAIN,
            deletion_protection=True,
            point_in_time_recovery_specification=dynamodb.PointInTimeRecoverySpecification(
                point_in_time_recovery_enabled=True,
            ),
        )

    def _rehearsal_table(self) -> dynamodb.Table:
        # The rehearsal's sailings, derived from real ones, MUST NOT mix with the history, so they
        # have a table of their own in the same layout. Its step 1 empties it, so it holds nothing
        # worth keeping, and it goes with the stack.
        return dynamodb.Table(
            self,
            "RehearsalTable",
            table_name=REHEARSAL_TABLE_NAME,
            partition_key=dynamodb.Attribute(
                name=TABLE_PARTITION_KEY,
                type=dynamodb.AttributeType.STRING,
            ),
            sort_key=dynamodb.Attribute(name=TABLE_SORT_KEY, type=dynamodb.AttributeType.STRING),
            billing_mode=dynamodb.BillingMode.PAY_PER_REQUEST,
            removal_policy=RemovalPolicy.DESTROY,
            deletion_protection=False,
        )

    def _probe(self) -> lambda_.IFunction:
        # The log group is made here, named as Lambda names it, so that it has a retention and the
        # function's role needs no right to create one. It goes with the stack: a probe's log is
        # not kept past the probe.
        log_group = logs.LogGroup(
            self,
            "ProbeLogGroup",
            log_group_name=f"/aws/lambda/{PROBE_FUNCTION_NAME}",
            retention=PROBE_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # The role is made here rather than by the function, so that it gets no AWS managed policy:
        # it MAY write to its own log group and do nothing else.
        role = iam.Role(
            self,
            "ProbeExecutionRole",
            role_name=PROBE_EXECUTION_ROLE_NAME,
            description="The probe function's execution role: it writes to its own log group.",
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        return RustFunction(
            self,
            "Probe",
            manifest_path=str(PROBE_MANIFEST),
            binary_name="probe",
            function_name=PROBE_FUNCTION_NAME,
            description="Reads one Celebrity and one Norwegian US search once (E0.2-T04-S01).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=PROBE_MEMORY_MIB,
            timeout=PROBE_TIMEOUT,
            role=role,
            log_group=log_group,
        )

    def _probe_invoker(
        self,
        probe: lambda_.IFunction,
        provider: iam.IOpenIdConnectProvider,
        github_subject: str,
    ) -> None:
        iam.Role(
            self,
            "GitHubProbeRole",
            role_name=PROBE_INVOKER_ROLE_NAME,
            description="Assumed by probe-run.yml on main through OIDC to invoke the probe (D51).",
            max_session_duration=Duration.hours(1),
            assumed_by=iam.OpenIdConnectPrincipal(
                provider,
                conditions={
                    "StringEquals": {
                        f"{GITHUB_OIDC_HOST}:aud": GITHUB_OIDC_AUDIENCE,
                        f"{GITHUB_OIDC_HOST}:sub": github_subject,
                    },
                },
            ),
            inline_policies={
                "InvokeProbe": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[probe.function_arn],
                        ),
                    ],
                ),
            },
        )

    def _checks_queue(self) -> sqs.Queue:
        # The checks queue and its dead-letter queue (E0.7-T04-S01, D104): FIFO, named with the
        # prefix, tagged by the stack, and encrypted with SQS's own keys, so that no role needs a
        # KMS permission. The dispatcher sets each message's deduplication id, `<day>-<id>`, so the
        # queue's content-based deduplication is off. Both go with the stack: a message is a day's
        # request, not history.
        dead_letters = sqs.Queue(
            self,
            "ChecksDeadLetterQueue",
            queue_name=CHECKS_DEAD_LETTER_QUEUE_NAME,
            fifo=True,
            encryption=sqs.QueueEncryption.SQS_MANAGED,
            retention_period=CHECKS_DEAD_LETTER_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        return sqs.Queue(
            self,
            "ChecksQueue",
            queue_name=CHECKS_QUEUE_NAME,
            fifo=True,
            content_based_deduplication=False,
            encryption=sqs.QueueEncryption.SQS_MANAGED,
            visibility_timeout=Duration.seconds(CHECKS_VISIBILITY_TIMEOUT_SECONDS),
            retention_period=CHECKS_RETENTION,
            dead_letter_queue=sqs.DeadLetterQueue(
                max_receive_count=CHECKS_MAX_RECEIVE_COUNT,
                queue=dead_letters,
            ),
            removal_policy=RemovalPolicy.DESTROY,
        )

    def _checker(self, queue: sqs.Queue, notifier: lambda_.IFunction) -> lambda_.IFunction:
        # Made here, as the probe's is, so that it has a retention and the role needs no right to
        # create one.
        log_group = logs.LogGroup(
            self,
            "CheckerLogGroup",
            log_group_name=f"/aws/lambda/{CHECKER_FUNCTION_NAME}",
            retention=CHECKER_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # Its own role, with no AWS managed policy: it MAY read and write the data table's items
        # with the four calls the store makes, receive the checks queue's messages as its mapping
        # does, invoke the notifier at the day's last check (D112), write its own log group, and
        # nothing else. The statements are written out, not granted, so that no
        # `AWS::IAM::Policy` is made beside the role and the mapping's create, which checks that the
        # role can receive from the queue, finds them in place.
        role = iam.Role(
            self,
            "CheckerExecutionRole",
            role_name=CHECKER_EXECUTION_ROLE_NAME,
            description=(
                "The checker's execution role: the data table's items, the checks queue's"
                " messages, the notifier's invoke and its own logs."
            ),
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "ReadWriteHistory": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(CHECKER_TABLE_ACTIONS),
                            resources=[self.data_table.table_arn],
                        ),
                    ],
                ),
                "ReceiveChecks": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(CHECKER_QUEUE_ACTIONS),
                            resources=[queue.queue_arn],
                        ),
                    ],
                ),
                "InvokeNotifier": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[notifier.function_arn],
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        checker = RustFunction(
            self,
            "Checker",
            manifest_path=str(CHECKER_MANIFEST),
            binary_name=CHECKER_BINARY,
            function_name=CHECKER_FUNCTION_NAME,
            description=(
                "Checks the one search of the watches its message or a run by hand names"
                " (E0.7-T04-S01)."
            ),
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=CHECKER_MEMORY_MIB,
            timeout=Duration.seconds(CHECKER_TIMEOUT_SECONDS),
            reserved_concurrent_executions=CHECKER_RESERVED_CONCURRENCY,
            # Nothing invokes it asynchronously now; were anything to, Lambda's own two retries are
            # off, so that a check cut off by the timeout is not read again (D57).
            retry_attempts=0,
            # The table, the notifier by its function's name, not its ARN (D112), and the checks
            # queue's URL, for a failed invocation's release of its message (D117).
            environment={
                CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME,
                CHECKER_NOTIFIER_VARIABLE: NOTIFIER_FUNCTION_NAME,
                CHECKER_QUEUE_VARIABLE: queue.queue_url,
            },
            role=role,
            log_group=log_group,
        )
        # The queue's trigger: one message an invocation, at most one invocation a line at once,
        # held under the reserved concurrency with a slot for a run by hand and a margin of 2, so
        # that the mapping is not throttled (`CHECKER_RESERVED_CONCURRENCY`).
        lambda_.EventSourceMapping(
            self,
            "CheckerQueueTrigger",
            target=checker,
            event_source_arn=queue.queue_arn,
            batch_size=CHECKS_BATCH_SIZE,
            max_concurrency=CHECKS_MAX_CONCURRENCY,
            enabled=True,
        )
        return checker

    def _dispatcher(self, queue: sqs.Queue) -> lambda_.IFunction:
        log_group = logs.LogGroup(
            self,
            "DispatcherLogGroup",
            log_group_name=f"/aws/lambda/{DISPATCHER_FUNCTION_NAME}",
            retention=DISPATCHER_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # Its own role, with no AWS managed policy: it MAY query the data table for the watches,
        # send to the checks queue, write its own log group, and nothing else.
        role = iam.Role(
            self,
            "DispatcherExecutionRole",
            role_name=DISPATCHER_EXECUTION_ROLE_NAME,
            description=(
                "The dispatcher's execution role: the watches' query, the checks queue's sends and"
                " its own logs."
            ),
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "ReadWatches": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(DISPATCHER_TABLE_ACTIONS),
                            resources=[self.data_table.table_arn],
                        ),
                    ],
                ),
                "SendChecks": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(DISPATCHER_QUEUE_ACTIONS),
                            resources=[queue.queue_arn],
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        return RustFunction(
            self,
            "Dispatcher",
            manifest_path=str(DISPATCHER_MANIFEST),
            binary_name=DISPATCHER_BINARY,
            function_name=DISPATCHER_FUNCTION_NAME,
            description="Queues each of the day's searches of the watches (E0.7-T04-S01).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=DISPATCHER_MEMORY_MIB,
            timeout=Duration.seconds(DISPATCHER_TIMEOUT_SECONDS),
            reserved_concurrent_executions=DISPATCHER_RESERVED_CONCURRENCY,
            # The schedule invokes it asynchronously, and Lambda retries a failed one twice by
            # default: none here, so that a run that failed is looked at, as the notifier's is.
            retry_attempts=0,
            environment={
                CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME,
                DISPATCHER_QUEUE_VARIABLE: queue.queue_url,
            },
            role=role,
            log_group=log_group,
        )

    def _dispatcher_schedule(self, dispatcher: lambda_.IFunction, config: CheckerConfig) -> None:
        # Its own role, as the notifier's schedule has: it MAY invoke the dispatcher and nothing
        # else, and only EventBridge Scheduler in this account MAY assume it.
        role = iam.Role(
            self,
            "DispatcherScheduleRole",
            role_name=DISPATCHER_SCHEDULE_ROLE_NAME,
            description="Assumed by the dispatcher's schedule to invoke the dispatcher (D104).",
            assumed_by=iam.ServicePrincipal(
                "scheduler.amazonaws.com",
                conditions={"StringEquals": {"aws:SourceAccount": self.account}},
            ),
            inline_policies={
                "InvokeDispatcher": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[dispatcher.function_arn],
                        ),
                    ],
                ),
            },
        )
        # Once a day at `checkerScheduleTime`, with no retry and no flexible window (D66). Its
        # input is the constant `{}`, the dispatcher's one payload.
        minutes = config.dispatcher_minutes
        scheduler.CfnSchedule(
            self,
            "DispatcherSchedule",
            name=DISPATCHER_SCHEDULE_NAME,
            description=(
                "Queues the day's searches once a day at"
                f" {minutes // 60:02d}:{minutes % 60:02d} UTC (E0.7-T04-S01)."
            ),
            schedule_expression=config.dispatcher_expression,
            schedule_expression_timezone="UTC",
            flexible_time_window=scheduler.CfnSchedule.FlexibleTimeWindowProperty(mode="OFF"),
            state="ENABLED",
            target=scheduler.CfnSchedule.TargetProperty(
                arn=dispatcher.function_arn,
                role_arn=role.role_arn,
                input="{}",
                retry_policy=scheduler.CfnSchedule.RetryPolicyProperty(maximum_retry_attempts=0),
            ),
        )

    def _rehearsal(self) -> lambda_.IFunction:
        # Made here, as the checker's is, so that it has a retention and the role needs no right to
        # create one.
        log_group = logs.LogGroup(
            self,
            "RehearsalLogGroup",
            log_group_name=f"/aws/lambda/{REHEARSAL_FUNCTION_NAME}",
            retention=REHEARSAL_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # Its own role, with no AWS managed policy: it MAY read, write and delete the rehearsal
        # table's items with the five calls it makes, write its own log group, and nothing else.
        # It cannot reach the data table.
        role = iam.Role(
            self,
            "RehearsalExecutionRole",
            role_name=REHEARSAL_EXECUTION_ROLE_NAME,
            description="The rehearsal's execution role: the rehearsal table's items and its logs.",
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "ReadWriteRehearsal": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(REHEARSAL_TABLE_ACTIONS),
                            resources=[self.rehearsal_table.table_arn],
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        # No environment: the table and the search are fixed in the crate, and the payload is the
        # step alone.
        return RustFunction(
            self,
            "Rehearsal",
            manifest_path=str(REHEARSAL_MANIFEST),
            binary_name=REHEARSAL_BINARY,
            function_name=REHEARSAL_FUNCTION_NAME,
            description="Runs one rehearsal step from recorded responses (E0.4-T03-S02).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=REHEARSAL_MEMORY_MIB,
            timeout=Duration.seconds(REHEARSAL_TIMEOUT_SECONDS),
            reserved_concurrent_executions=REHEARSAL_RESERVED_CONCURRENCY,
            # `rehearsal-run.yml` invokes it synchronously, so Lambda never retries it; were it
            # ever invoked asynchronously, Lambda's own two retries are off, so that a step is run
            # once a call.
            retry_attempts=0,
            role=role,
            log_group=log_group,
        )

    def _history(self) -> lambda_.IFunction:
        log_group = logs.LogGroup(
            self,
            "HistoryLogGroup",
            log_group_name=f"/aws/lambda/{HISTORY_FUNCTION_NAME}",
            retention=HISTORY_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # Its own role, with no AWS managed policy: it MAY query the data table, write its own log
        # group, and nothing else. It writes no item.
        role = iam.Role(
            self,
            "HistoryExecutionRole",
            role_name=HISTORY_EXECUTION_ROLE_NAME,
            description="The history function's execution role: it reads the data table.",
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "ReadHistory": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(HISTORY_TABLE_ACTIONS),
                            resources=[self.data_table.table_arn],
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        # Read-only, so two invocations at once cannot race, and it has no reserved concurrency.
        # `history-show.yml` invokes it synchronously, and a retry would only read again.
        return RustFunction(
            self,
            "History",
            manifest_path=str(HISTORY_MANIFEST),
            binary_name=HISTORY_BINARY,
            function_name=HISTORY_FUNCTION_NAME,
            description="Reads a page of the watches' searches' history (E0.7-T02-S02).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=HISTORY_MEMORY_MIB,
            timeout=Duration.seconds(HISTORY_TIMEOUT_SECONDS),
            # The table alone: the searches are the watches' (D104).
            environment={CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME},
            role=role,
            log_group=log_group,
        )

    def _sailing_ids(self) -> lambda_.IFunction:
        log_group = logs.LogGroup(
            self,
            "SailingIdsLogGroup",
            log_group_name=f"/aws/lambda/{SAILING_IDS_FUNCTION_NAME}",
            retention=SAILING_IDS_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        # Its own role, with no AWS managed policy (D143, 4): it MAY scan the data table and read,
        # put and delete its items with the four calls the backfill makes, write its own log group,
        # and nothing else. It cannot reach the rehearsal's table.
        role = iam.Role(
            self,
            "SailingIdsExecutionRole",
            role_name=SAILING_IDS_EXECUTION_ROLE_NAME,
            description="The sailing ids' backfill's execution role: the data table and its logs.",
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "BackfillSailingIds": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(SAILING_IDS_TABLE_ACTIONS),
                            resources=[self.data_table.table_arn],
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        return RustFunction(
            self,
            "SailingIds",
            manifest_path=str(SAILING_IDS_MANIFEST),
            binary_name=SAILING_IDS_BINARY,
            function_name=SAILING_IDS_FUNCTION_NAME,
            description="Gives every sailing in the data table its id (E0.8-T06-S01).",
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=SAILING_IDS_MEMORY_MIB,
            timeout=Duration.seconds(SAILING_IDS_TIMEOUT_SECONDS),
            reserved_concurrent_executions=SAILING_IDS_RESERVED_CONCURRENCY,
            # `deploy.yml` invokes it synchronously, so Lambda never retries it; were it ever
            # invoked asynchronously, Lambda's own two retries are off, so that a run is made once
            # a call.
            retry_attempts=0,
            # The table alone.
            environment={CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME},
            role=role,
            log_group=log_group,
        )

    def _email_identity(self, email: EmailConfig) -> ses.CfnEmailIdentity:
        # SES's domain identity (D96), with Easy DKIM: SES makes the key pair, signs every email
        # from the domain, and gives three CNAME records, which verify the domain once they are in
        # its DNS. No custom MAIL FROM domain and no configuration set: SES's own MAIL FROM is
        # used. The stack's tag reaches it, which the execution policy requires on its create
        # (`EmailCreate`) and its changes (`EmailOwned`), and the boundary on every send (D47).
        identity = ses.CfnEmailIdentity(
            self,
            "EmailIdentity",
            email_identity=email.domain,
            dkim_signing_attributes=ses.CfnEmailIdentity.DkimSigningAttributesProperty(
                next_signing_key_length=DKIM_KEY_LENGTH,
            ),
        )
        for number in range(1, DKIM_RECORDS + 1):
            CfnOutput(
                self,
                f"DkimRecord{number}Name",
                description=f"The name of DKIM CNAME record {number} for {email.domain}.",
                value=identity.get_att(f"DkimDNSTokenName{number}").to_string(),
            )
            CfnOutput(
                self,
                f"DkimRecord{number}Value",
                description=f"The target of DKIM CNAME record {number} for {email.domain}.",
                value=identity.get_att(f"DkimDNSTokenValue{number}").to_string(),
            )
        return identity

    def _notifier(
        self,
        email: EmailConfig,
        identity: ses.CfnEmailIdentity,
        web_origin: str,
    ) -> lambda_.IFunction:
        log_group = logs.LogGroup(
            self,
            "NotifierLogGroup",
            log_group_name=f"/aws/lambda/{NOTIFIER_FUNCTION_NAME}",
            retention=NOTIFIER_LOG_RETENTION,
            removal_policy=RemovalPolicy.DESTROY,
        )
        tables = [self.data_table.table_arn, self.rehearsal_table.table_arn]
        domain_identity = self.format_arn(
            service="ses",
            resource="identity",
            resource_name=identity.ref,
        )
        # SES checks `ses:SendEmail` against the identity of the From address, the domain's. While
        # the account is in SES's sandbox it MAY also check it against each recipient's verified
        # address identity: SES's developer guide says only that the sandbox "will prevent the
        # implementation of some of these policies"
        # (https://docs.aws.amazon.com/ses/latest/dg/control-user-access.html), and SES's sandbox
        # sends only to verified addresses
        # (https://docs.aws.amazon.com/ses/latest/dg/request-production-access.html). So the role
        # MAY send to the account's address identities too, `identity/*@*`, which no domain
        # identity's name matches, and only with the configured sender as the From
        # (`ses:FromAddress`), so that it sends from no other identity. The boundary allows a send
        # only through an identity tagged `project: itinerarywatch` (D47), so each address Terry
        # verifies carries that tag (infra/README.md). It MAY be cut to the domain's identity once
        # the account leaves the sandbox (v1.0).
        address_identities = self.format_arn(
            service="ses",
            resource="identity",
            resource_name="*@*",
        )
        # Its own role, with no AWS managed policy: it MAY read the tables' items and put them with
        # the three calls it makes, send email from the sender only, write its own log group, and
        # nothing else.
        role = iam.Role(
            self,
            "NotifierExecutionRole",
            role_name=NOTIFIER_EXECUTION_ROLE_NAME,
            description=(
                "The notifier's execution role: the tables' items, SES's SendEmail from the"
                " sender, and its own logs."
            ),
            assumed_by=iam.ServicePrincipal("lambda.amazonaws.com"),
            inline_policies={
                "ReadWriteWatches": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=list(NOTIFIER_TABLE_ACTIONS),
                            resources=tables,
                        ),
                    ],
                ),
                "SendFromTheSender": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["ses:SendEmail"],
                            resources=[domain_identity, address_identities],
                            conditions={"StringEquals": {"ses:FromAddress": email.sender}},
                        ),
                    ],
                ),
                "WriteOwnLogs": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["logs:CreateLogStream", "logs:PutLogEvents"],
                            resources=[log_group.log_group_arn],
                        ),
                    ],
                ),
            },
        )
        return RustFunction(
            self,
            "Notifier",
            manifest_path=str(NOTIFIER_MANIFEST),
            binary_name=NOTIFIER_BINARY,
            function_name=NOTIFIER_FUNCTION_NAME,
            description=(
                "Emails each watch's daily summary and the owner's alert once a UTC day"
                " (E0.6-T03-S01)."
            ),
            runtime="provided.al2023",
            architecture=lambda_.Architecture.ARM_64,
            bundling=BundlingOptions(
                architecture=lambda_.Architecture.ARM_64,
                cargo_lambda_flags=["--locked"],
            ),
            memory_size=NOTIFIER_MEMORY_MIB,
            timeout=Duration.seconds(NOTIFIER_TIMEOUT_SECONDS),
            reserved_concurrent_executions=NOTIFIER_RESERVED_CONCURRENCY,
            # The schedule invokes it asynchronously, and Lambda retries a failed one twice by
            # default: none here, so that a run that failed is looked at before another sends.
            retry_attempts=0,
            # The data table, as the checker is told it, the sender, and the web app's origin, under
            # which each summary links every sailing to its history page (E0.8-T03-S02, D124): the
            # checked `webOrigin`, the origin the API's CORS allows. The searches are the watches'
            # (D104).
            environment={
                CHECKER_TABLE_VARIABLE: DATA_TABLE_NAME,
                NOTIFIER_SENDER_VARIABLE: email.sender,
                NOTIFIER_WEB_ORIGIN_VARIABLE: web_origin,
            },
            role=role,
            log_group=log_group,
        )

    def _notifier_schedule(self, notifier: lambda_.IFunction, config: CheckerConfig) -> None:
        # Its own role, as the dispatcher's schedule has: it MAY invoke the notifier and nothing
        # else, and only EventBridge Scheduler in this account MAY assume it.
        role = iam.Role(
            self,
            "NotifierScheduleRole",
            role_name=NOTIFIER_SCHEDULE_ROLE_NAME,
            description="Assumed by the notifier's daily schedule to invoke the notifier (D96).",
            assumed_by=iam.ServicePrincipal(
                "scheduler.amazonaws.com",
                conditions={"StringEquals": {"aws:SourceAccount": self.account}},
            ),
            inline_policies={
                "InvokeNotifier": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[notifier.function_arn],
                        ),
                    ],
                ),
            },
        )
        # The backstop (D104): once a day at 12:00 UTC, in case no check starts the notifier, with
        # no retry and no flexible window, as the dispatcher's is. Its input is the constant `{}`,
        # the day's run, which sends nothing twice (D96).
        minutes = config.notifier_minutes
        scheduler.CfnSchedule(
            self,
            "NotifierSchedule",
            name=NOTIFIER_SCHEDULE_NAME,
            description=(
                "Runs the notifier as the day's backstop at"
                f" {minutes // 60:02d}:{minutes % 60:02d} UTC (E0.7-T04-S01)."
            ),
            schedule_expression=config.notifier_expression,
            schedule_expression_timezone="UTC",
            flexible_time_window=scheduler.CfnSchedule.FlexibleTimeWindowProperty(mode="OFF"),
            state="ENABLED",
            target=scheduler.CfnSchedule.TargetProperty(
                arn=notifier.function_arn,
                role_arn=role.role_arn,
                input="{}",
                retry_policy=scheduler.CfnSchedule.RetryPolicyProperty(maximum_retry_attempts=0),
            ),
        )

    def _history_invoker(
        self,
        functions: list[lambda_.IFunction],
        provider: iam.IOpenIdConnectProvider,
        github_subject: str,
    ) -> None:
        # Trusted exactly as the probe's invoker is (D50, D51): GitHub's OIDC for main only, by its
        # immutable subject, with StringEquals, for one-hour sessions. It MAY invoke the checker,
        # the rehearsal, the history function, the notifier and the sailing ids' backfill (D143,
        # 5), by their ARNs, and nothing else.
        iam.Role(
            self,
            "GitHubHistoryRole",
            role_name=HISTORY_INVOKER_ROLE_NAME,
            description=(
                "Assumed by check-run.yml, rehearsal-run.yml, history-show.yml, summary-run.yml and"
                " deploy.yml's sailing-ids job on main through OIDC to invoke their functions"
                " (D51, D66, E0.6-T03-S01, D143)."
            ),
            max_session_duration=Duration.hours(1),
            assumed_by=iam.OpenIdConnectPrincipal(
                provider,
                conditions={
                    "StringEquals": {
                        f"{GITHUB_OIDC_HOST}:aud": GITHUB_OIDC_AUDIENCE,
                        f"{GITHUB_OIDC_HOST}:sub": github_subject,
                    },
                },
            ),
            inline_policies={
                "InvokeHistoryFunctions": iam.PolicyDocument(
                    statements=[
                        iam.PolicyStatement(
                            actions=["lambda:InvokeFunction"],
                            resources=[function.function_arn for function in functions],
                        ),
                    ],
                ),
            },
        )
