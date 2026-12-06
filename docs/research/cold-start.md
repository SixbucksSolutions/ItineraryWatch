# The API's cold start, measured

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.8-T01-S04 researcher's measurement on 2026-12-05, from ItineraryWatch's
agentspace host (AWS us-east-2, linux/arm64, the host's zone EST), from 8:30:13pm EST (01:30:13Z on
2026-12-06) to 9:54:25pm EST (02:54:25Z), and the reading of the code, the infrastructure and AWS's
public pricing and documentation around it. **Times are `h:mm:sspm` in the host's zone, EST, with
the seconds because requests were 15 seconds apart; the UTC beside each is on 2026-12-06.**
The story is E0.8-T01-S04 in [the v0.8 epic](../epics/v0.8.md), card #74, bound by the clean room in
[AGENTS.md](../../AGENTS.md) and by D120 (12). **No AWS credential was used and CloudWatch was not
read** (D43, D45), so **the function's own init time is not available**: this document holds only
what a client sees. **It makes no decision**: the recommendation is the researcher's, and **the
architect takes the finding to Terry**, whose word comes before E0.8-T02-S03 starts.
**E0.8-T02-S03 built the fix Terry chose and measured again on 2026-12-06**
([After the fix](#after-the-fix-measured-again-e08-t02-s03)): every clean request was warm, after
4, 6 and 10 minutes of quiet alike.

**Marking.** **Observed** means the researcher saw it in this run's output, in the repository or on
a page read on 2026-12-05. **Inferred** means reasoned from what was observed, and may be wrong.
**Not observed** means this check did not see it. No token, address, account id or secret is
recorded here.

## The short answer

- **A cold start adds about 500 ms to the server part of a request** (observed). Five requests
  were cold, with a server part of 501 to 558 ms (median 528) and a total of 552 to 598 ms (median
  572); 19 clean warm ones had a server part of 15 to 51 ms (median 29) and a total of 22 to 79 ms
  (median 38). The difference of the medians is 499 ms in the server part and 534 ms in the total,
  **the extra 35 ms being mostly DNS** (about 20 ms more on the cold requests), which follows the
  quiet and not the function. Connect and TLS were alike.
- **The environment was kept for 5 minutes of quiet and lost by 6** (inferred, from seven gap
  samples, six of them clean): warm after 5 minutes 3 times of 3, and cold at the one 6-minute
  sample and at every longer gap (8 minutes 48 seconds, disturbed, 10 and 20 minutes). **Only one
  clean sample came after 20 minutes or more** (request 10). **Terry's traffic is "exactly two
  users who hit the site maybe once a month"** (D83), so **almost every request is cold**: the
  first call of a visit costs about half a second more than the next ones.
- **The researcher cannot say how the 500 ms divides** between Lambda's setup, the runtime's Init and
  the first request's work: only the function's own `Init Duration`, in CloudWatch, which no agent
  MAY read (D120 (12)), would. The code does little in Init and **builds its configuration, its
  verifier and its two AWS clients again in every invocation**, and the warm requests, which do all
  of that, take about 30 ms, so **the per-invocation work is at most that**.
- **The fixes' costs, at us-east-2 arm64 prices read on 2026-12-05**: a warming schedule every 3
  minutes about **$0.02 a month** before free tiers (inside them if the account's other use leaves
  room); more memory **nothing the traffic would notice**, but with an effect on the cold start
  that is **not measured**; less work at start nothing in AWS, and **at most 30 ms**, as above;
  **provisioned concurrency $2.16 a month** for one environment at 256 MiB, about 100 times the
  warming schedule.
- **The recommendation is the warming schedule, every 3 minutes**, and no other fix for now: it
  makes nearly every request warm for about two cents a month. It does not help a burst, or the
  first request after a deploy, and the document says what each costs. **The decision is Terry's.**

## The method

- **The request** was `GET https://api.itinerarywatch.com/watches` with no `Authorization` header,
  and it was the only kind the researcher sent to the API. The function runs and answers **401**
  at once, since `Api::respond` asks for the caller before it touches any store (observed in
  `crates/api-lambda/src/api.rs`), so **the request makes no DynamoDB or SQS call**. It measures
  the function's start and its fixed work, and **not** the time of a real read or write. Every
  answer was 401 (observed, the table).
- **Each request was a fresh `curl -sS -o /dev/null`**, so each opened a new connection and TLS
  session, with the fields `time_namelookup`, `time_connect`, `time_appconnect`,
  `time_starttransfer` and `time_total` printed by `-w`, the HTTP status, and the Unix and ISO time
  of its start, appended to a CSV and flushed per line. **No response header was kept except
  `apigw-requestid`**, which holds no address.
- **The parts of a request, as the table gives them** (each a difference of `curl`'s cumulative
  times): **DNS** is `time_namelookup`; **connect** is `time_connect` less `time_namelookup`;
  **TLS** is `time_appconnect` less `time_connect`; **server** is `time_starttransfer` less
  `time_appconnect`, the time from the end of the TLS handshake to the first byte of the answer,
  which holds the request's send, API Gateway, the function's start (if it is cold) and its
  handling, and the answer's return; **total** is `time_total`. **The server part is the number to
  compare between requests**: DNS, connect and TLS are the host's own path to the endpoint and do
  not depend on the function.
- **The host is in the same region as the API** (inferred: a connect takes about 1 ms and a TLS
  handshake about 5 ms), so network time is a few milliseconds and the server part is nearly the
  whole of the difference a user far away would also see. A user far from us-east-2 adds the same
  round trips to each request, warm or cold.
- **The schedule was in four parts, 25 requests in all** (the limit was 40, and no request
  came less than 10 seconds after another):
  1. A first request at once, and six more 15 seconds apart (requests 1 to 7).
  2. Single requests after 5, 10 and 20 minutes of quiet (requests 8, 9 and 10), and five more 15
     seconds after the 20-minute one (11 to 15).
  3. A request after 25 minutes of planned quiet, and five more 15 seconds apart (16 to 21).
     **Disturbed, below**: request 16 is a sample of a shorter gap, not a 25-minute one.
  4. **Added once the first three parts showed the environment lost somewhere between 5 and 10
     minutes**, to narrow it: single requests after 6 minutes (22), 5 minutes twice more (23 and
     24) and a planned 4 minutes (25). **Request 25 was disturbed, below**, so there is no 4-minute
     sample.
- **The quiet before a request is the time since the researcher's previous request began**, to the
  second. No other request of the researcher's reached the API, and no request went to a cruise
  line. The script was `bash` with `curl` 8.18.0, and its CSV and the scripts are in the
  researcher's scratch folder, **not committed**; the table holds every line of the CSV but the
  `apigw-requestid`.

## Disturbances

**Every deploy and request known to have touched the function during or just after the run, from
outside the researcher's script, is listed here, one letter each**, so that the record of who
touched it is complete. They are the dev lead's words to the researcher, and the deploys' times
are from the dev lead's `gh run view` (the researcher did not run it). **The researcher could not
see the function's invocations** (**not observed** here). The dev lead sent no other request to the
API during the schedule.

| Label | When (EST) | Who | What | Effect on the readings |
| --- | --- | --- | --- | --- |
| A | 9:15:33pm to 9:23:44pm (the deploy job 9:15:35pm to 9:23:14pm) | S01's merge, run 47597284546 | Changed the function's configuration, an environment variable | Replaced every environment; request 16 follows it |
| B | 9:24:21pm | The dev lead | One `OPTIONS /watches`, answered 405 | Warmed the function; request 16 is disturbed |
| C | 9:44:04pm to 9:53:01pm (the deploy job 9:44:57pm to 9:52:37pm) | PR #84's merge, run 47599721416 | Changed `infra/` only, an API Gateway route, and not the function's code or configuration | None known: no environment replaced |
| D | 9:53:10pm | The dev lead | Two `OPTIONS /watches` within a second, answered 405 | Warmed the function; request 25 is disturbed |
| E | 9:54:42pm | The dev lead | `GET /%77atches` | After request 25; none |
| F | 9:54:53pm | The dev lead | `GET /watches` | After request 25; none |
| G | 9:55:30pm | The dev lead | `DELETE /users/a%2Fb` | After request 25; none |

- **A** replaced every warm environment, so a request's first answer after it is cold because of
  the deploy, not only because of the quiet. **Requests 1 to 15 (8:30pm to 9:08pm EST) came before
  it**: request 10, the last after a long quiet, was at 9:06:53pm, 8 minutes 40 seconds before A
  began.
- **B** reached the function (405), so it invoked and warmed it. **Request 16, planned as 25
  minutes of quiet after request 15, had only 8 minutes 48 seconds** since B, and met an
  environment that A or B had made. **It is marked disturbed (A, B)**, and is used below only as a
  sample of a gap of 8 minutes 48 seconds, and without the claim that nothing else touched it.
- **C overlaps two quiet gaps**: the whole of the gap before request 24 (9:45:25pm to 9:50:25pm,
  inside C's 9:44:04pm to 9:53:01pm) and the last 1 minute 21 seconds of the gap before request 23
  (9:40:25pm to 9:45:25pm). **It does not change those readings, because it replaced no
  environment**: it touched only `infra/`, an API Gateway route, and not the function's code or
  configuration, so Lambda had no reason to replace the function's environment (the dev lead's
  word, inferred as a consequence; **not observed** here). **Requests 23 and 24 were warm**, which
  agrees: an environment replaced by C would have made one of them cold.
- **D** reached the function (405) twice, which was invoked and warm at 9:53:10pm, 9 seconds after
  C finished. **Request 25, planned as 4 minutes of quiet after request 24 (9:50:25pm), had 1
  minute 15 seconds** since D: **it is marked disturbed (D) and is not a sample of any gap**. It is
  warm, as it had to be, and it is left out of the warm figures below.
- **E, F and G came after the schedule's last request** (request 25, 9:54:25pm), so **none of the
  25 readings is affected**. All three reached the function.

**The other quiet gaps held none of these**: those before requests 8, 9 and 10 ended at 9:06:53pm,
before A began; the 6 minute gap (22) ran from 9:34:25pm to 9:40:25pm, after B and before C; the
gaps before 23 and 24 are C's, above.

**The researcher sent no request to the API after request 25**, and none beyond the 25: D128 allows
none unless the architect has approved it first.

**The limit the method has**, which no agent can remove: **anyone may call the API during a quiet
gap**, such as Terry, a bot or a scanner on the internet, and a call warms the function. A request
the table shows cold was cold in spite of that. A request the table shows warm after a long gap may
have met an environment someone else kept warm (**not observed either way**, since the researcher
cannot read the function's invocations).

## The requests

**All 25 requests**, in the order made, every one a `GET /watches` with no token. All times are
milliseconds except the time of day. The date is 2026-12-05 EST (2026-12-06 UTC). **Cold** means a
server part of 500 ms or more, and every request is either under 60 ms or over 500 ms
(observed), so the line between them is not close.

| # | Time EST | UTC | Quiet before | Status | DNS ms | Connect ms | TLS ms | Server ms | Total ms | Reading |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 8:30:13pm | 01:30:13Z | None, the first | 401 | 71 | 1 | 5 | 501 | 578 | Cold |
| 2 | 8:30:28pm | 01:30:28Z | 15 s | 401 | 1 | 1 | 5 | 32 | 38 | Warm |
| 3 | 8:30:43pm | 01:30:43Z | 15 s | 401 | 1 | 1 | 5 | 41 | 47 | Warm |
| 4 | 8:30:58pm | 01:30:58Z | 15 s | 401 | 1 | 1 | 5 | 22 | 28 | Warm |
| 5 | 8:31:14pm | 01:31:14Z | 16 s | 401 | 3 | 0 | 5 | 25 | 33 | Warm |
| 6 | 8:31:29pm | 01:31:29Z | 15 s | 401 | 2 | 0 | 5 | 28 | 35 | Warm |
| 7 | 8:31:45pm | 01:31:45Z | 16 s | 401 | 1 | 0 | 5 | 25 | 31 | Warm |
| 8 | 8:36:45pm | 01:36:45Z | 5 min | 401 | 23 | 0 | 5 | 45 | 73 | Warm |
| 9 | 8:46:50pm | 01:46:50Z | 10 min 5 s | 401 | 29 | 1 | 10 | 558 | 598 | Cold |
| 10 | 9:06:53pm | 02:06:53Z | 20 min 3 s | 401 | 22 | 1 | 5 | 526 | 553 | Cold |
| 11 | 9:07:08pm | 02:07:08Z | 15 s | 401 | 1 | 1 | 5 | 25 | 31 | Warm |
| 12 | 9:07:23pm | 02:07:23Z | 15 s | 401 | 1 | 1 | 5 | 35 | 42 | Warm |
| 13 | 9:07:38pm | 02:07:38Z | 15 s | 401 | 1 | 1 | 5 | 26 | 33 | Warm |
| 14 | 9:07:54pm | 02:07:54Z | 16 s | 401 | 2 | 1 | 5 | 47 | 55 | Warm |
| 15 | 9:08:09pm | 02:08:09Z | 15 s | 401 | 3 | 1 | 5 | 40 | 49 | Warm |
| 16 | 9:33:09pm | 02:33:09Z | 8 min 48 s (planned 25 min) since B at 9:24:21pm | 401 | 25 | 1 | 5 | 541 | 572 | Cold, disturbed (A, B) |
| 17 | 9:33:24pm | 02:33:24Z | 15 s | 401 | 1 | 1 | 5 | 25 | 31 | Warm |
| 18 | 9:33:39pm | 02:33:39Z | 15 s | 401 | 1 | 1 | 5 | 29 | 35 | Warm |
| 19 | 9:33:54pm | 02:33:54Z | 15 s | 401 | 1 | 1 | 5 | 35 | 41 | Warm |
| 20 | 9:34:09pm | 02:34:09Z | 15 s | 401 | 1 | 1 | 5 | 15 | 22 | Warm |
| 21 | 9:34:25pm | 02:34:25Z | 16 s | 401 | 12 | 1 | 5 | 24 | 41 | Warm |
| 22 | 9:40:25pm | 02:40:25Z | 6 min | 401 | 18 | 1 | 5 | 528 | 552 | Cold |
| 23 | 9:45:25pm | 02:45:25Z | 5 min | 401 | 24 | 0 | 5 | 51 | 79 | Warm |
| 24 | 9:50:25pm | 02:50:25Z | 5 min | 401 | 3 | 1 | 5 | 40 | 50 | Warm |
| 25 | 9:54:25pm | 02:54:25Z | 1 min 15 s (planned 4 min) since D at 9:53:10pm | 401 | 2 | 1 | 5 | 40 | 48 | Warm, disturbed (D) |

- **The quiet before a request** is the time since the previous request began. Requests 2 to 7, 11
  to 15 and 17 to 21 are the 15-second bursts.
- **DNS** is the host's resolver: it is 18 to 71 ms on requests 1, 8, 9, 10, 16, 22 and 23, which
  came after 5 minutes or more of quiet; 3 ms on request 24, which also came after 5 minutes, so
  the cache did not always expire; and 1 to 12 ms on the other 17 (observed). It follows the time
  since the host last asked, which the cold requests share with the long gaps, and **not the
  function's start**. It is **not** in the server part.
- **Connect** is 0 or 1 ms and **TLS** 5 ms in 24 of the 25 requests (10 ms in request 9): the host
  is near the endpoint, so the server part is nearly all there is.
- **The reading of the disturbed ones**: request 16 (A, B) was cold; request 25 (D) was warm and
  proves nothing, since the dev lead's requests had warmed the function 75 seconds before.

### The cold times and the warm times

| Reading | Requests | Server part, median | Server part, range | Total, median | Total, range |
| --- | --- | --- | --- | --- | --- |
| Cold | 5 (1, 9, 10, 16, 22) | 528 ms | 501 to 558 ms | 572 ms | 552 to 598 ms |
| Warm | 19 (2 to 8, 11 to 15, 17 to 21, 23, 24) | 29 ms | 15 to 51 ms | 38 ms | 22 to 79 ms |

- **The difference, the cold start's share of what a client sees, is about 500 ms**: the server
  part's 528 less 29 at the medians (499 ms). **The total's difference, 572 less 38 (534 ms), is
  that plus about 20 ms of DNS**, which follows the quiet and not the cold start, and a little
  noise. **Connect and TLS do not differ**, so **the whole of the cold start is in the server part,
  which holds the function's start** (inferred: nothing else on the path differs, but **the
  researcher cannot split the 500 ms between Lambda's creation of the environment, the runtime's
  Init and the first request's first-time work**, "What the function does at start").
- **The five cold requests are alike** (501 to 558 ms), whether they followed 6, 8 minutes 48
  seconds, 10 or 20 minutes of quiet, or, for request 1, a quiet of unknown length. **The cold
  start is a step, not a slope** (observed): a request is about 30 ms or about 530 ms.
- **Where the environment is lost** (inferred, from seven gap samples, six of them clean): after
  **5 minutes** of quiet the next request was warm **3 times of 3** (requests 8, 23 and 24: 45, 51
  and 40 ms); after **6 minutes** it was cold (request 22, 528 ms, **the one 6-minute sample**);
  after **8 minutes 48 seconds**, from a request that had warmed it, cold (request 16, the
  disturbed sample); after **10 minutes** and **20 minutes** cold (requests 9 and 10). **So the
  environment was warm at 5 minutes and cold at the one 6-minute sample and at every longer gap**,
  which puts the edge between 5 and 6 minutes **if it is sharp, and one 6-minute sample cannot
  show that**. **Only one clean sample came after 20 minutes or more** (request 10: the planned
  25-minute one, request 16, was disturbed), and **a 4-minute gap was not sampled**. **AWS documents
  no such time**: its documentation says only that Lambda keeps an environment "for some time" and
  replaces them "every few hours" even under steady invocation (the lifecycle page above). **The 5
  to 6 minutes is what this run saw on one function, on one evening**, and it can differ at
  another time.
- **The warm times are not all alike**: 15 to 51 ms, most under 41. **Nothing in the data separates
  a second environment from variation**, and the researcher cannot tell if one request met another
  environment (**not observed**).

## What the function does at start

**From the code** (observed in `crates/api-lambda/src/main.rs`, `config.rs`, `api.rs` and
`token.rs`, and `infra/itinerarywatch_infra/api.py`):

- **The function** is `itinerarywatch-api`: `provided.al2023` on **arm64**, **256 MiB**, a
  **25-second timeout**, **no reserved concurrency**, behind an HTTP API (payload format 2.0) with a
  29-second integration timeout (`API_MEMORY_MIB`, `API_TIMEOUT_SECONDS`,
  `API_INTEGRATION_TIMEOUT_SECONDS`; `infra/README.md`, "The API's timeout").
- **Its Init, once per execution environment, is little.** `main` starts Tokio's multi-thread
  runtime, installs the `tracing` subscriber and hands `handle` to `lambda_runtime::run`. **Nothing
  else is built there**: the crate holds no `static`, `OnceLock` or `LazyLock` (observed by search).
- **Everything else is done again in each invocation, in `handle`**: steps 1 to 5 before the
  route runs, and step 6 the route:
  1. `config_from` reads and checks the six variables, among them the PEM public key and the JSON
     list of authorized parties (`config.rs`).
  2. `Api::new` builds the token verifier, which parses the RSA public key from its PEM
     (`DecodingKey::from_rsa_pem`, `jsonwebtoken` on aws-lc-rs), and the demo page's HTML with the
     SHA-256 of its script for the Content-Security-Policy (`page.rs`).
  3. `dynamodb_config` and `sqs_config` build the two AWS clients' configurations from the
     environment's region and static credentials, with the bounded timeouts and retries.
  4. `ApiRequest::from_event` parses the event; a malformed one is a 400.
  5. `aws_sdk_dynamodb::Client::from_conf` (cloned for the two stores) and
     `aws_sdk_sqs::Client::from_conf` build **the SDKs' clients on every request and not once**
     (observed in `main.rs`), **and with them their default HTTPS clients** (the
     `default-https-client` feature: rustls on aws-lc-rs; inferred, since the SDK's source was not
     read, so whether that client is built here or at its first call is not known).
  6. `spawn_blocking` runs `Api::respond`, which for `GET /watches` with no token ends at the
     caller's check: no store or queue is called, and the answer is 401.
- **So a cold request pays what a warm one pays, plus the environment's creation** (inferred):
  Lambda's download of the code and start of the environment, the runtime's Init, and the process's
  **first-time work**: the first use of aws-lc, of the TLS configuration and its root certificates
  when a client is first built (inferred from the SDK's feature, **not observed**: the researcher
  did not read the SDK's source), and page faults of a cold binary, all on **0.145 of a vCPU**
  (256 MiB of the 1,769 MiB that is one vCPU; the AWS documentation read below).
- **Which of these costs most is not observable from outside.** The warm requests do all six steps
  and take a server part of 15 to 51 ms (the table), which bounds the per-invocation work: it
  is at most that, and the rest of a cold request's extra time is the environment's creation and
  the process's first use of things, **which only the function's own `Init Duration` and
  `Duration` in CloudWatch's REPORT line would split** (**not observed**: D120 (12), no agent MAY
  read CloudWatch; Terry MAY read it himself).
- **A real request does more than the measured one** (inferred): a request that passes the token
  check calls DynamoDB, and the first call on a new client opens a TLS connection to it (tens of
  milliseconds from the same region, as this host's own TLS handshake shows). **The 401 path does
  not measure that**, and **because the clients are rebuilt in each invocation, a warm environment
  does not reuse a connection either** (inferred from `Client::from_conf` being inside `handle`;
  whether the SDK shares one HTTPS client between clients was not read).

## The fixes, each one's cost and effect

**Prices are AWS's, for us-east-2 on arm64, read on 2026-12-05** from the public price lists the
pricing pages are built from, and the pages themselves:

- Lambda: <https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/AWSLambda/current/us-east-2/index.json>,
  published 2026-11-25. It gives, for US East (Ohio) and ARM: **$0.0000133334 per GB-second**
  (the first tier, up to 7.5 billion GB-seconds a month), **$0.20 per million requests**
  ($0.0000002 each), **provisioned concurrency $0.0000033334 per GB-second**, and the compute of
  an invocation on provisioned concurrency **$0.0000077778 per GB-second**. The page
  <https://aws.amazon.com/lambda/pricing/> gives the free tier, **1 million requests and 400,000
  GB-seconds a month**, and says that duration charges apply to the initialization code as well as
  the handler's; its tables are not in the text a fetch returns, so the price list above is the
  source of the numbers.
- EventBridge Scheduler: <https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/AWSEvents/current/us-east-2/index.json>,
  published 2026-11-25: **$1.00 per million scheduled invocations** in US East (Ohio), the first 14
  million a month free; the page <https://aws.amazon.com/eventbridge/pricing/> gives the same free
  tier, counted across all Regions.
- The Lambda documentation: <https://docs.aws.amazon.com/lambda/latest/dg/configuration-memory.html>
  (CPU in proportion to memory, **one vCPU at 1,769 MB**, 128 to 10,240 MB),
  <https://docs.aws.amazon.com/lambda/latest/dg/lambda-runtime-environment.html> (Init, the
  environment kept "for some time", and replaced "every few hours") and
  <https://docs.aws.amazon.com/lambda/latest/dg/provisioned-concurrency.html>.

**A month is 30 days (2,592,000 seconds) in what follows**; with AWS's 730 hours (2,628,000
seconds) each provisioned-concurrency figure is 1.4 percent higher, and it is given beside.
**Every figure is before the free tiers**, which an account's other use also draws on and which
this document cannot see. **The traffic is small**: Terry, 2026-11-30 (D83): "This deploy will
have exactly two users who hit the site maybe once a month", which the web app of v0.8 raises a
little. At that traffic **nearly every request meets a cold function**, since the environment is
lost after a few minutes (the table), so the cold start is the usual case for a person and not the
rare one.

### 1. A scheduled warming invocation

**What it is.** An EventBridge Scheduler schedule, `rate(3 minutes)`, that invokes `itinerarywatch-api`
directly with a constant payload, as the dispatcher's schedule invokes the dispatcher (`infra/README.md`,
"`itinerarywatch-dispatcher-daily`": no flexible window, no retry, the `default` group, and a role
only `scheduler.amazonaws.com` MAY assume that MAY invoke that function and nothing else). It does
not pass through API Gateway.

**What it keeps.** **One execution environment warm**, if the gap stays under what AWS keeps one for.
This run saw an environment kept for 5 minutes and lost by 6 (above), so **a ping every 3 minutes
leaves two minutes of margin under the longest warm gap seen**; every 4 minutes would leave one,
every 5 minutes none. The margin is the reason for 3, and the cost of it is below the cent.

**Its cost** (arm64, us-east-2, before the free tiers; a 30-day month has 43,200 minutes). A
warming invocation's duration is not observable; **100 ms billed at 256 MiB is assumed, which is
generous**, since the warm 401 took 30 ms in all, API Gateway included, and 0.25 GB for 0.1 s is
0.025 GB-seconds:

| Every | Invocations a month | GB-seconds | Compute at $0.0000133334 | Requests at $0.0000002 | Scheduler at $0.000001 | Total |
| --- | --- | --- | --- | --- | --- | --- |
| 3 minutes | 14,400 | 360 | $0.00480 | $0.00288 | $0.01440 | **$0.02208** |
| 4 minutes | 10,800 | 270 | $0.00360 | $0.00216 | $0.01080 | $0.01656 |
| 5 minutes | 8,640 | 216 | $0.00288 | $0.00173 | $0.00864 | $0.01325 |

- **The arithmetic**, for 3 minutes: 43,200 / 3 = 14,400 invocations; 14,400 x 0.25 GB x 0.1 s =
  360 GB-seconds; 360 x $0.0000133334 = $0.0048; 14,400 x $0.0000002 = $0.00288; 14,400 x
  $0.000001 = $0.0144; the sum is $0.02208.
- **About $0.02 a month before the free tiers, and inside them if the account's other use leaves
  room**: the Lambda free tier is 400,000 GB-seconds and 1 million requests a month and
  Scheduler's is 14 million invocations, which the account's other functions also draw on and
  which this document cannot see. **Its CloudWatch Logs are not priced here**: each
  invocation writes about four lines, perhaps 0.5 KB, so 14,400 of them are about 7 MB a month
  (inferred), and no price was read.
- **What it does not do.** **A burst** meets a cold environment for every request past the first
  that is still running: two calls at once, such as a page that asks for the user and the watches
  together, can find the second one cold, if the first has not finished (inferred; each warm
  request takes tens of milliseconds, so the overlap is narrow). **A deploy that changes the
  function** (S01's did, above) replaces the environment, and the next request, the ping or a
  person's, is cold, so **a person is exposed for up to the 3 minutes until the next ping**. And
  **Lambda replaces environments "every few hours"** on its own (the lifecycle page), which the ping
  meets, more likely than a person does (inferred). **It also does not warm API Gateway**, which
  the warm requests' 15 to 51 ms, API Gateway included, suggest costs no cold start of its own
  (inferred).
- **What it needs.** One schedule and one role in `app_stack.py` or `api.py`, of the same two
  kinds the dispatcher and the notifier already have (**Scheduler is priced because the stack's
  existing schedules use it; EventBridge's scheduled rules were not priced**), and a way for the
  function to answer the ping: **today a payload that is not an API Gateway event is a 400
  (`ApiResponse::bad_event`) after the configuration, the verifier and the clients'
  configurations are built (steps 1 to 3) and before any SDK client is** (`ApiRequest::from_event`
  fails before `Client::from_conf`), **and logs `Request other other: status 400`**, which would be
  14,400 log lines a month of noise. **So a ping as the function stands builds no SDK client**,
  and the first real request in a kept environment would then pay whatever first-use work the
  clients' construction has (inferred; the table's warm requests do build them). **How the
  function answers a ping, and whether it builds the clients first, is the fix story's call**
  (E0.8-T02-S03). **The policy appears to
  need no change** (inferred from `infra/README.md`: the `Schedules` and `PassRoles` rows allow
  schedules, groups and roles named `itinerarywatch-*`, and the boundary allows
  `lambda:InvokeFunction` on `itinerarywatch-*`), which the story MUST check against the policy
  files (D47).

### 2. More memory

**What it is.** `API_MEMORY_MIB`, now 256, raised in `itinerarywatch_infra/api.py`
(`tests/test_api.py` pins 256 and changes with it). **Lambda gives CPU in proportion to
memory**, and one vCPU at 1,769 MB (the memory page above), so the function now has **0.145 of a
vCPU**:

| Memory | vCPU (memory / 1,769) | Compute per 100 ms at $0.0000133334 per GB-s | Each 100,000 requests, 50 ms billed |
| --- | --- | --- | --- |
| 256 MiB | 0.145 | $0.000000333 | $0.0167 compute, $0.02 requests |
| 512 MiB | 0.289 | $0.000000667 | $0.0333 compute, $0.02 requests |
| 1,024 MiB | 0.579 | $0.000001333 | $0.0667 compute, $0.02 requests |
| 1,769 MiB | 1.000 | $0.000002303 | $0.1152 compute, $0.02 requests |

- **The arithmetic**, for 1,024 MiB: 1 GB x 0.05 s x $0.0000133334 = $0.000000667 an invocation;
  100,000 of them are $0.0667; the requests are 100,000 x $0.0000002 = $0.02 at every size. **A
  cold invocation bills its Init as well** (the lifecycle page's "charged for this time"): about
  0.55 s at 1 GB is $0.0000073, at 256 MiB $0.0000018.
- **At Terry's traffic (D83: "exactly two users who hit the site maybe once a month") the cost
  is nothing**: even 1,769 MiB for 100,000 requests a month is 14 cents, and the traffic is a
  handful of visits a month, not a hundred thousand requests (inferred from D83).
- **The effect on the cold start is not measured, and cannot be from here**: it needs a deploy at
  each size and the same measurement again, which is cheap (a story, with one constant changed).
  **It is bounded**: the part of the 500 ms that is the function's own CPU work (the process's
  first use of its TLS library and root certificates, loading a cold binary, the runtime's start)
  shrinks with the CPU, **at most to 0.145 / 1.0 of itself at 1,769 MiB** (500 ms to about 72 ms,
  if all of it were CPU, which it is not); **the part that is Lambda's own creation of the
  environment does not depend on the function's memory** (inferred, **not observed**). So the
  effect lies between a little and a large share of 500 ms.
- **It does not remove the cold start**: an environment lost after 6 minutes is cold at any size.
  **It also speeds the warm request** (its fixed work is CPU), by an amount that is not measured.

### 3. Less work at start

**What it is.** Changing what `handle` does in each invocation (`crates/api-lambda/src/main.rs`):

1. **Build once per environment, not once per invocation** (the configuration check, the verifier
   and its PEM parse, the two SDK clients): a `OnceCell`, or built in `main` before
   `lambda_runtime::run`. **This does not shorten the cold start** (inferred): the work moves into
   Init, which Lambda runs before the first invocation, so a cold request still waits for it, and
   **Init is billed** like the rest (the lifecycle page). **It does shorten each warm request**
   by what steps 1 to 3 and 5 of the list above cost, which is **at most about 30 ms**, the whole
   of the warm request, and it **lets a warm environment reuse its DynamoDB connection** where it
   today opens one per request (inferred: the clients and their HTTPS client are rebuilt in each
   invocation), which would save a TLS handshake (about 5 ms on this host's path to the API,
   and tens of ms to DynamoDB, **not measured**) on each real request.
2. **Defer what a request does not need.** The SQS client is used only by `POST /watches` and
   `PATCH /watches/{id}` that queue a search; the DynamoDB client only after the token checks, so a
   401 needs neither; and the demo page's HTML and hash are for `GET /` alone, which E0.8-T04-S01
   removes. **Built lazily, each is skipped by the requests that do not use it, and paid by the
   ones that do**, so **a cold request that is authorized and writes gains nothing** (inferred),
   and the saving is **at most the time to build a client, a part of the 30 ms above**.
3. **A smaller binary and fewer dependencies** shorten the code's download and load. **Not
   measured**: no build was made (this story has no build), so the binary's size is not known here.

- **Its cost in AWS is nothing**, and **its cost in work is a story** and a design call: **the
  documented rule in `main.rs` is that the configuration "is read and checked once per
  invocation"**, with a refusal failing the invocation, and building once per environment changes
  that rule (a refused configuration then fails Init, which Lambda reports differently, and
  retries at the first invocation). **The fix story would record that call in `docs/decisions.md`.**
- **Its effect on the cold start is the least of the four** (inferred): of the 500 ms, the 30 ms
  or less that a warm request spends is all this can remove, and only if it is not moved into
  Init.

### 4. Provisioned concurrency

**What it is.** One environment kept initialized, always, by Lambda: `PutProvisionedConcurrencyConfig`
with 1 on a **published version or an alias, not `$LATEST`** (the provisioned-concurrency page
above). **It removes the cold start for as many concurrent requests as it holds**, 1 here, and the
Init runs when the concurrency is configured and as Lambda recycles it, "even if the environment
instance never processes a request" (the same page): **Lambda bills the initialization**, which
at the cold start's 0.55 s and 0.25 GB is $0.0000018 an Init (the memory arithmetic below), so
under a cent a month even at ten Inits a day (inferred), **and it is negligible beside the
provisioned concurrency's own price**.

**Its cost** (arm64, us-east-2, $0.0000033334 per GB-second provisioned), **for one environment
for the whole month**:

| Memory | GB | GB-seconds in 30 days (x 2,592,000) | At $0.0000033334 | With AWS's 730 hours (x 2,628,000) |
| --- | --- | --- | --- | --- |
| 256 MiB | 0.25 | 648,000 | **$2.16** | $2.19 |
| 512 MiB | 0.5 | 1,296,000 | $4.32 | $4.38 |
| 1,024 MiB | 1 | 2,592,000 | $8.64 | $8.76 |

- **The arithmetic**, for 256 MiB: 0.25 GB x 2,592,000 s = 648,000 GB-seconds; 648,000 x
  $0.0000033334 = $2.1600. **The invocations on it are billed apart**, at $0.0000077778 a
  GB-second and $0.20 a million requests, which is under a cent at this traffic (100,000 requests
  at 50 ms: 0.25 x 0.05 x 100,000 x $0.0000077778 = $0.0097).
- **The free tier does not apply to it.** The Lambda pricing page says: "The Lambda free tier does
  not apply to functions enabling Provisioned Concurrency." **Enabling it therefore takes the
  function's own invocations out of the free tier too**: its requests and duration, a cent or so
  at this traffic, are billed in full.
- **About 100 times the warming schedule** ($2.16 against $0.0221), for **a guarantee the schedule
  does not give**: **no cold request for one at a time, including the first after a deploy** if
  the version's environment is ready before the alias moves to it (**not observed**: the researcher
  did not read how CloudFormation orders that). **Two requests at once still meet a cold second
  environment**, as the schedule's do.
- **It needs a code change in the stack**: a version of the function, an alias, API Gateway's
  integration and the Lambda permission pointed at the alias, and the provisioned-concurrency
  setting; every deploy that changes the function then makes a new version. **The policy appears
  to need no change** (inferred: the `Functions` statement allows `lambda:Create*`, `lambda:Put*`
  and `lambda:PublishVersion` on `function:itinerarywatch-*`, which an alias's ARN matches), which
  the story MUST check (D47). It also **takes one unit from the account's unreserved
  concurrency**, which agentspace shares (D46).

## The recommendation

**The researcher recommends the scheduled warming invocation, every 3 minutes, and none of the other
three, for now.** The reasons, each from the data above:

- **It is the fix that matches the problem.** At "exactly two users who hit the site maybe once a
  month" (Terry, D83), a request is cold because the environment was lost after 5 to 6 minutes of
  quiet; a ping every 3 minutes keeps it from being lost, so a person's first call is a server
  part of about 30 ms and not about 530 ms. **It works for the case that is nearly every case**,
  and **it costs about $0.02 a month**, before free tiers.
- **Provisioned concurrency buys little more for 100 times the price.** What it adds, no cold start
  after a deploy and none whatever the environment's age, is a guarantee, and the traffic and the
  users do not need one: a half second once after a deploy is not an outage. Its code change in the
  stack is also the largest.
- **More memory is a gamble on a number that was not measured**, and cheap to try but **it does
  not remove the cold start**, only shortens it by an unknown part of 500 ms. **It is worth a
  second look only if Terry finds half a second at the first call acceptable and wants less**,
  and then **as an addition to the schedule** (a warm request is faster too) and measured with this
  document's method before and after.
- **Less work at start does not address the cold start** (at most 30 ms of 500), and it changes a
  documented rule. **It is a cleanup worth making for other reasons** (the DynamoDB connection's
  reuse, a handler that does less per request) **and not the fix for #74**.

**What Terry would be choosing between**, in his terms: nothing (about half a second on the first
call after 5 minutes of quiet, which is almost every first call), the schedule (about 2 cents a
month, and half a second only after a deploy that replaces the environment, a burst, or Lambda's
own replacement of environments "every few hours"), or provisioned concurrency ($2.16 a month,
which may also spare the first request after a deploy: **not observed**, as above). **If he
chooses the schedule, E0.8-T02-S03 builds it and measures again with this document's method**,
with the 4-minute gap sampled (and 7 and 8 minutes, if the cadence is to be longer), which this
run could not; 5 minutes was sampled three times.

## After the fix: measured again (E0.8-T02-S03)

**The warming schedule Terry chose (D129) was built in E0.8-T02-S03** (#88, D133): EventBridge
Scheduler invokes `itinerarywatch-api` with `{"warm":true}` every 3 minutes. **The dev lead measured
again on 2026-12-06, with this document's method** (above: the same request, the same `curl`
fields, the same parts), from the same host, from 1:47:00pm to 2:28:00pm EST (18:47:00Z to
19:28:00Z), on the schedule the architect approved (D128): **11 requests**, 3 at once 15 seconds
apart, single requests after 4, 6 and 10 minutes of quiet, the same three gaps again, and 2 more 15
seconds apart. No other request of the dev lead's reached the API, none went to a cruise line, and
**no deploy ran during it**: the last before it, #87's run 47686147470, finished its deploy at
1:42:10pm EST (18:42:10Z) and its web job at 1:42:37pm, by its `gh run view`, and the architect
pushed nothing to `main` until it ended. **Times are on 2026-12-06, EST.**

| # | Time EST | UTC | Quiet before | Status | DNS ms | Connect ms | TLS ms | Server ms | Total ms | Reading |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1:47:00pm | 18:47:00Z | None, the first | 401 | 36 | 0 | 5 | 248 | 289 | Disturbed: 4 min 50 s after a deploy |
| 2 | 1:47:15pm | 18:47:15Z | 15 s | 401 | 1 | 0 | 5 | 38 | 44 | Warm |
| 3 | 1:47:30pm | 18:47:30Z | 15 s | 401 | 1 | 0 | 5 | 28 | 33 | Warm |
| 4 | 1:51:30pm | 18:51:30Z | 4 min | 401 | 7 | 1 | 5 | 49 | 62 | Warm |
| 5 | 1:57:30pm | 18:57:30Z | 6 min | 401 | 23 | 1 | 5 | 45 | 74 | Warm |
| 6 | 2:07:30pm | 19:07:30Z | 10 min | 401 | 24 | 1 | 5 | 33 | 62 | Warm |
| 7 | 2:11:30pm | 19:11:30Z | 4 min | 401 | 2 | 1 | 5 | 44 | 51 | Warm |
| 8 | 2:17:30pm | 19:17:30Z | 6 min | 401 | 28 | 1 | 5 | 26 | 59 | Warm |
| 9 | 2:27:30pm | 19:27:30Z | 10 min | 401 | 22 | 1 | 5 | 50 | 78 | Warm |
| 10 | 2:27:45pm | 19:27:45Z | 15 s | 401 | 1 | 1 | 5 | 34 | 42 | Warm |
| 11 | 2:28:00pm | 19:28:00Z | 15 s | 401 | 1 | 1 | 5 | 37 | 44 | Warm |

- **Every clean request was warm** (observed): the 10 after the first had a server part of 26 to
  50 ms (median 38) and a total of 33 to 78 ms (median 55), against 15 to 51 ms (median 29) and
  22 to 79 ms (median 38) for the warm requests before the fix. **The longer totals are DNS**, which
  again follows the quiet (22 to 28 ms after 6 and 10 minutes), and not the function.
- **The gaps that were cold before the fix are warm now** (observed): after **6 minutes** of quiet,
  45 and 26 ms (before: 528 ms, request 22); after **10 minutes**, 33 and 50 ms (before: 558 ms,
  request 9). **The 4-minute gap, not sampled before, is warm**: 49 and 44 ms. **No request of the
  ten was cold**, so the schedule kept the environment through 10 minutes of quiet twice (inferred:
  the pings are the only other invocations the dev lead knows of, and a ping is not visible to a
  client).
- **Request 1 is marked disturbed and proves nothing**: it came 4 minutes 50 seconds after #87's
  deploy finished, inside the 5 minutes the architect set apart. **Its server part, 248 ms, is
  neither warm nor cold by the readings above** (observed); why is **not observed**. It MAY have met
  an environment that only the deploy's first pings had started, but no agent can read the
  function's REPORT lines to say (D120 (12)). The first request after a deploy was already accepted
  as possibly cold (D129).
- **What this does not show**: the 401 path only, as before, so an authorized request's DynamoDB
  connection, built in each invocation, is not measured (D133); **one afternoon, ten clean
  samples**, so a quiet gap longer than 10 minutes was not sampled, though the pings make the gap
  the environment sees at most 3 minutes; and **nobody else's request can be seen**, as before.
  **The pings themselves were not observed**: their invocations are in CloudWatch, which only Terry
  can read.
- **The fix works for the case #74 was about** (inferred, from the readings): a person's first call
  after a quiet visit now meets a warm environment, with a server part of about 40 ms rather than
  about 530.

## What this document did not do

- **It did not read the function's init time.** No agent MAY read CloudWatch or use an AWS
  credential (D43, D45, D120 (12)), and the host has none. **Only Terry could read `Init Duration`
  and `Duration` in the function's REPORT lines**, and with them the split of the 500 ms that this
  document infers and does not know.
- **It measured only the 401 path.** A request that passes the token check also calls DynamoDB,
  which opens a connection from a client built in that invocation, and a login or a write calls
  more than once. **A cold authorized request is slower than 530 ms by that**, and a warm one than
  30 ms; neither was measured, and the researcher MUST NOT send a token.
- **It is one evening and few samples**: 5 cold and 19 warm; 3 samples of a 5-minute gap and one
  of 6, with no clean sample at 4, 7 or 8 minutes, **and only one clean sample after 20 minutes
  or more** (request 10). **AWS documents no retention time**, so the 5 to 6 minutes can differ on
  another day.
- **It was disturbed four times before its end** (A to D, above: the deploys A and C and the
  requests B and D), and **it cannot see anyone else's request**: a caller
  who warmed the function during a quiet gap would have turned a cold reading warm, and none of
  the cold readings shows that.
- **It tried none of the fixes.** Their effects on the cold start are inferred, or bounded, and
  not measured; their prices are AWS's list prices for this Region on 2026-12-05, before free
  tiers and without CloudWatch Logs, and **no bill was read**.
- **It measured from a host in the same Region.** A person farther away adds the same network time
  to a warm request and a cold one, so the difference holds; the totals do not.
