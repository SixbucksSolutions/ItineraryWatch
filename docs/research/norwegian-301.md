# Norwegian's 301 from the Worker: an independent look

RFC 2119 keywords; the capitals are load-bearing.

**Status:** an independent investigator's report (Fable 5.2/high, a subagent of the architect, at
Terry's request), written on 2026-11-29 between 2:14pm and 2:35pm EST from the agentspace host on
AWS us-east-2 (public address in Columbus, Ohio). It makes no design call. Each statement is marked
**observed** (seen today, by me or in the repository's run records), **documented** (a public source
says so, cited by URL) or **inferred**. Nothing was deployed, the Worker was not changed, nothing
was pushed and no probe route was called.

## The short answer

- **The 301 is reproducible from the AWS host by adding one header (observed).** The probe's exact
  request, sent from this host with `X-Forwarded-For: 2a06:98c0:3600::103` added, got
  `301` from `server: AkamaiGHost` with `Location: https://www.ncl.com/uk/en/api/v2/vacations/search?...`.
  The same request 19 seconds later without that header got `200` JSON from `istio-envoy`, with
  `x-nclh-country: us`, 13 itineraries and `USD`.
- **`2a06:98c0:3600::103` is the address Cloudflare documents as the "Worker client IP"
  (documented)**, and Akamai's own lookup tool places it in **London, England, GB** (observed).
- **Most likely cause (inferred, one link unproven):** Cloudflare adds a forwarded-address header
  carrying that address to the Worker's `fetch`, and Norwegian's Akamai edge decides its market
  redirect from the first address in `X-Forwarded-For` when one is present, not from the address
  the connection comes from. The Worker is therefore treated as a London visitor wherever it runs.
- **The unproven link** is that the Worker's request to a non-Cloudflare origin really carries
  `X-Forwarded-For: 2a06:98c0:3600::103`. Run 6's `/probe/where` settles it without a call to
  Norwegian ("What run 6 should show", below).
- **Where the Worker runs and which address it egresses from are probably not the cause**, so
  Smart Placement, placement hints, Regional Services and dedicated egress addresses would not fix
  it.

## What was observed today

### Requests to Norwegian: 3 of the 3 allowed, one at a time, no retries

All three used the probe's `User-Agent` and `Accept`, no cookie, no redirect followed.

| # | When (local, UTC) | Request | Result |
| --- | --- | --- | --- |
| 1 | 2:19pm EST, 19:19:49Z | The search API, un-prefixed, `limit=12`, plus `X-Forwarded-For: 2a06:98c0:3600::103` | `301`, `server: AkamaiGHost`, `content-length: 0`, no `content-type`, `Location` = the same path and the whole query under `/uk/en/`. `x-nclh-country: us`. Cookies set: `ak_country=USA`, `Ncl_region=OH`, `ak_location` naming Columbus |
| 2 | 2:20pm EST, 19:20:08Z | The same request with no `X-Forwarded-For` (the control) | `200`, `application/json`, `server: istio-envoy`, `x-nclh-country: us`, `total` 13, 12 returned, `USD` |
| 3 | 2:20pm EST, 19:20:24Z | `/uk/en/api/v2/vacations/search` with the same query and the same `X-Forwarded-For` (what following the redirect would get) | `200`, `application/json`, `server: istio-envoy`, `x-nclh-country: gb`, `total` 13, 12 returned, `GBP` |

- **Request 1 matches the Worker's five failures** in status, missing `content-type` and
  `Location` path. Its `server` is `AkamaiGHost`: the redirect is made at Akamai's edge, not by
  Norwegian's application and not by Cloudflare.
- **The edge used two different addresses in one response (observed, request 1).** The geolocation
  cookies described this host (USA, OH, Columbus) while the redirect went to `/uk/en/`.
  **Inferred:** the cookies come from the connecting address and the redirect rule from
  `X-Forwarded-For`. That is why run 4's `Cookie: ak_country=USA` changed nothing: the redirect does
  not read that cookie.
- **The query was not dropped.** Request 1's `Location` carried the full query. The run records say
  "its query left out" because `backend/src/probe/report.ts` (lines 199 and 218) reports a
  redirect's scheme, host and path only and adds that phrase when the `Location` had a query.
- **The UK API serves the UK market (observed, request 3).** The same 12 itinerary codes in the
  same order as request 2, with `currencyCode` `GBP`, UK titles ("Return trip" for "Round-trip")
  and different prices and deals. Under D33 that is a failed read.
- **The request with a forwarded address was a diagnostic to reproduce the failure**, not a way to
  read results: it moved this host out of the US market.

### Akamai's own lookup tool (no request to Norwegian)

`https://whatismyip.akamai.com/advanced` answers with the client address, Akamai's location for
it and, with `?debug`, the request headers it received. Observed between 2:18pm and 2:22pm EST:

| Sent | Akamai's answer |
| --- | --- |
| No extra header | `Client-IP` this host, `Location: COLUMBUS, OH, US`, `Network: aws AS 16509` |
| `X-Forwarded-For: 2a06:98c0:3600::103` | `Client-IP` still this host, `Location: LONDON, EN, GB`, `Network: AS 132892` |
| `CF-Connecting-IP`, `True-Client-IP` or `X-Real-IP` with that address, each alone | Columbus: no effect |
| `X-Forwarded-For` with two addresses | The location of the first one |
| `X-Forwarded-For: unknown`, an empty value, or `10.0.0.1` | Columbus: falls back to the connecting address |
| `X-Forwarded-For: unknown, 2a06:98c0:3600::103` | London: the first usable public address wins |
| `X-Forwarded-For` with sample Azure `westus2` addresses | `QUINCY, WA, US`, `microsoft AS 8075` |
| `X-Forwarded-For` with sample Cloudflare IPv4 addresses | US cities by data centre (Chicago, Seattle, Los Angeles, Newark, Atlanta) for six samples in `172.68` to `172.71`, `162.158`, `108.162` and `104.23`; `LONDON, EN, GB` for `141.101.98.1` |

- **This shows the tool's behaviour, and Norwegian's edge matched it in the one case tested**
  (requests 1 and 2). Norwegian's exact rule is not visible from outside.
- **Sending those sample addresses was a lookup against Akamai's tool only.** None was sent to
  Norwegian.

### Other checks

- **Cloudflare does not front `www.ncl.com` (observed, 2:17pm EST).** A request to a Cloudflare
  edge address with `Host: www.ncl.com` got Cloudflare's `409` `error code: 1001`, and the TLS
  handshake for that name failed. So the Worker's `fetch` is not being routed to some Cloudflare
  zone of Norwegian's: it leaves Cloudflare and reaches Akamai. Neither attempt reached Norwegian.
- **`www.ncl.com` has no IPv6 address (observed)**, so the Worker connects to it over IPv4.
- **The proof runs' callers were in the US (observed).** The logs of runs 1 and 4 say
  `Region: westus2` for the GitHub-hosted runner. A Worker runs near its caller, so it ran in a
  US data centre (inferred), and Akamai places `westus2` addresses in Washington state (table).
  The GB verdict therefore did not come from the caller's address.
- **The registry and public databases disagree about the address (observed).** RIPE lists
  `2a06:98c0:3000::/36` as `CLOUDFLARENET-EU`, country `GB`
  (<https://rest.db.ripe.net/search.json?query-string=2a06:98c0:3600::103>); ipinfo.io and
  ip-api.com place the address in Portland, Oregon. Akamai follows the registry's country.

## Explaining the 301

### What the documents say

- **Cloudflare adds headers to a Worker's `fetch`.** `CF-Worker` "is added to all Worker
  subrequests sent via `fetch()`" and names the zone that owns the Worker. `CF-Connecting-IP`
  depends on the destination: for a cross-zone subrequest it "will be set to the Worker client IP
  address `2a06:98c0:3600::103`"; for "a non-Cloudflare customer zone, the Worker script controls
  the client IP headers" and "both `CF-Connecting-IP` and `x-real-ip` can be altered by the Worker".
  `X-Forwarded-For` "has an identical value to the `CF-Connecting-IP` header" when the incoming
  request had none. `CF-IPCountry` "is removed from requests made from a Worker to an origin that
  is not proxied behind Cloudflare".
  Source: <https://developers.cloudflare.com/fundamentals/reference/http-headers/>
- **Akamai can geolocate by `X-Forwarded-For`.** Its EdgeWorkers location object: "If the HTTP
  request contains an `X-Forwarded-For` header, this header will be used to provide the location."
  Its property match on location offers "Connecting IP only", "X-Forwarded-For IPs only" or both,
  and notes "the first IP should be the original client".
  Sources: <https://techdocs.akamai.com/edgeworkers/docs/user-location-object> and
  <https://techdocs.akamai.com/property-mgr/docs/user-loc-data>
- **Akamai sends its geolocation (EdgeScape) to the origin** in `X-Akamai-Edgescape`, and an
  address's values can be checked only with credentials, in Edge Diagnostics.
  Source: <https://techdocs.akamai.com/property-mgr/docs/content-tgting>
- **Browser Rendering's traffic is a browser's own.** "All rendering traffic comes from Cloudflare
  IP ranges and requests include automatic headers, such as `cf-biso-request-id` and
  `cf-biso-devtools`", and sessions open "close to the incoming request". The FAQ names no
  client-address header. Source: <https://developers.cloudflare.com/browser-run/faq/>
- **Cloudflare's egress addresses are per data centre**, and "an IP identifies a datacenter".
  Source: <https://blog.cloudflare.com/cloudflare-servers-dont-own-ips-anymore/>
- **Norwegian picks a visitor's market site from the visitor's address.** Customers abroad report
  being redirected to their country's site and needing a VPN for the US one; these are forum
  anecdotes from 2017 to 2023, not Norwegian's statement.
  Sources: <https://boards.cruisecritic.co.uk/topic/2649206-how-do-you-view-ncl-us-site-from-outside-us/>
  and <https://boards.cruisecritic.com.au/topic/2716861-from-uk-but-want-access-us-site>

### What I infer

- **The probe builds a new request, so no caller's address travels with it, and Cloudflare fills
  the client-address headers with its fixed Worker address.** The documents state this value only
  for cross-zone subrequests; that it is also used here is the unproven link.
- **Norwegian's edge geolocates the first `X-Forwarded-For` address, finds GB, and redirects any
  path outside `/uk/en/` to the same path under it.** This explains run 3 (`/us/en/...` sent,
  `/uk/en/us/en/...` returned) and run 4 (the cookie ignored).
- **Browser Rendering got the US market because Chrome sends no `X-Forwarded-For`**, so Akamai
  used the connecting address, a Cloudflare address in a US data centre, which Akamai places in
  the US.
- **Celebrity was read because its request names its market** (`country=USA&currency=USD`) and its
  edge made no market redirect.
- **`server: cloudflare` is Cloudflare's stamp, not the origin's (inferred).** Every Worker-side
  response carried it, Celebrity's 200 included, beside `cf-cache-status`, while the same
  responses seen directly say `AkamaiGHost` (the 301) and `istio-envoy` (the 200). A Worker's
  `fetch` passes through Cloudflare's proxy and cache, which rewrites `Server` as it does for
  proxied sites. I found no Cloudflare page that says so; the ticket below asks.
- **Cloudflare's cache did not serve a stored 301.** The `cf-cache-status: DYNAMIC` of the
  `no-store` run says so, and the 301 is reproduced with no Cloudflare in the path.

### What run 6 should show

Run 6's `/probe/where` reads `request.cf.colo`, `https://www.cloudflare.com/cdn-cgi/trace`, Akamai's
echo with `?debug`, the same echo with `X-Forwarded-For` deleted, and `https://httpbin.org/anything`.

| Reading | If the forwarded header is the cause | If Akamai places the egress address itself in GB | If neither |
| --- | --- | --- | --- |
| `request.cf.colo` | A US data centre near the runner's region | The same | The same |
| `cdn-cgi/trace` | `ip=2a06:98c0:3600::103`, because `www.cloudflare.com` is a Cloudflare zone and the fetch is cross-zone. It never shows the IPv4 address Akamai sees | The same | The same |
| Akamai echo, `Client-IP` | A Cloudflare IPv4 address | A Cloudflare IPv4 address | A Cloudflare IPv4 address |
| Akamai echo, `Location` and `Network` | `LONDON, EN, GB`, `AS 132892` (the network of the forwarded address, not of the egress address, which is AS 13335) | GB with `AS 13335` | A US city, `AS 13335` |
| Akamai echo, `?debug` headers | `X-Forwarded-For: 2a06:98c0:3600::103`, which the probe did not set | No `X-Forwarded-For` | No `X-Forwarded-For` |
| The echo with `X-Forwarded-For` deleted | A US city and no header if the runtime honours the deletion; unchanged if Cloudflare adds the header after the Worker's code | Unchanged | Unchanged |
| `httpbin.org/anything` | The first entry of `origin` is the fixed Worker address and a second entry follows it; `Cf-Worker` names the workers.dev zone. The header list itself cannot show `X-Forwarded-For` (see "Run 6's partial results") | `origin` holds one address | To be read |

- **`httpbin.org` has IPv6 addresses**, so the address it reports MAY be an IPv6 one that Norwegian
  never sees. Akamai's echo is the reading to trust for the egress address.
- **If the third column appears**, Norwegian's edge reads something else that Cloudflare adds, and
  the `httpbin` header list is the place to look.

## Solutions that keep a plain request

"Works" means a read with `x-nclh-country: us`. Likelihoods are my estimates and assume run 6
confirms the forwarded header. **Setting `X-Forwarded-For` to a US address is excluded**: D33
forbids spoofing a visitor's location.

| Rank | Solution | Likely to work | Cost and complexity | D32, D33, D24 |
| --- | --- | --- | --- | --- |
| 1 | **A small relay outside Cloudflare, for Norwegian only**: an AWS Lambda function URL in a US region makes the plain GET and returns the body to the Worker | Very high. The same request from AWS us-east-2 has returned 200 `us` every time, most recently at 2:20pm EST | Money: inside Lambda's free tier of one million requests a month (<https://aws.amazon.com/lambda/pricing/>). Complexity: a second platform to deploy, a shared secret between Worker and function, and an AWS account for every self-hosted instance (D3) | Inside all three. D15 already names AWS for the checker if a Worker cannot read a line |
| 2 | **A raw TCP socket from the Worker** (`connect()` from `cloudflare:sockets` with TLS, and a hand-written HTTP/1.1 GET) | Medium to high. A socket is a byte stream, so Cloudflare cannot add HTTP headers (inferred; the page does not say). Unknown: how Akamai places the sockets' addresses, which come "from a prefix that is not part of" Cloudflare's published ranges, and how Akamai's bot defence scores the different TLS client | No money. About 150 lines and tests: writing the request, reading a chunked and compressed response. Source: <https://developers.cloudflare.com/workers/runtime-apis/tcp-sockets/> | Inside D32. D33 needs the architect's reading: nothing is spoofed and no location is stated, but `CF-Worker`, Cloudflare's own label on the request, is no longer sent |
| 3 | **Browser Rendering loads only the JSON URL** | High. The browser's own call to this API read 200 `us` twice; a direct navigation to the URL is a slightly different request and is untested | Seconds of browser time per search. Workers Paid includes 10 browser hours a month, then $0.09 an hour (<https://developers.cloudflare.com/browser-rendering/pricing/>). The binding already exists | D32's last resort, and the reason could now be recorded. Inside D33: the browser is not disguised |
| 4 | **A market choice that Norwegian's own site honours**: whatever its country selector sets when a visitor abroad chooses the US site | Unknown, perhaps one in three. Forum posts say URL edits sometimes work and sometimes do not. Not tested: my 3 requests were spent on the cause | No money, a few lines if it exists. Finding it needs a few more research requests to Norwegian, which the architect would have to allow | The cleanest fit for D33, which allows "a path, a query parameter, a header or a cookie" the site itself uses |
| 5 | **Deleting or emptying `X-Forwarded-For` in the Worker** | Low. Cloudflare probably adds it after the Worker's code runs. Run 6 tests it at no cost | None | Inside all three: it states nothing |
| 6 | **A Cloudflare support ticket** (draft below) | Certain to get an answer about behaviour; low odds of a switch that removes the header | Free on Workers Paid; days, not minutes | Inside all three. Worth filing beside whichever fix is tried |
| 7 | **The Worker states its own egress address** in `X-Forwarded-For`, learned from an echo call in the same run | Medium. It needs the Worker to be able to set the header, and Akamai to place that address in the US | One more request per run to a third party, and the address MAY differ between two requests | It needs Terry's ruling. The address is the request's true source and no visitor's, but the coordinator has said setting any address is out, so it is listed only for completeness |
| 8 | **Following the redirect, or calling `/uk/en/api/...` directly** | Works today (request 3): 200, the same 12 codes | None | Outside D33 as written: `x-nclh-country: gb` and `GBP` are another market's results. Only Terry can change that |
| 9 | **Another Norwegian hostname or API path** | Low. The redirect prefixed whatever path was sent, `/us/en/` included, which looks like one rule over the whole host. Not tested | None | Inside all three |
| 10 | **Cloudflare features that move the Worker or its address**: Smart Placement, placement hints, Regional Services, dedicated egress addresses, Workers VPC or a tunnel | Very low for this cause: none of them changes the header. A tunnel is a relay that needs an always-on host, which is worse than rank 1 | Dedicated egress addresses come through an account team (<https://developers.cloudflare.com/smart-shield/configuration/dedicated-egress-ips/other-products/>) | Inside all three, but beside the point |

**What I would try first, and why.**

1. **Read run 6.** It costs Norwegian nothing and decides whether ranks 2, 5 and 7 are even
   possible. If Akamai's echo shows no forwarded header, this ranking MUST be redone.
2. **If deletion works (rank 5), make one Norwegian proof run with it.** It is the smallest change
   and stays a plain `fetch`.
3. **Otherwise point a raw-socket GET at Akamai's echo first (rank 2).** If the echo shows a US
   location and no forwarded header, make one Norwegian proof run. It keeps everything on
   Workers at no cost, which is what D32 asks for, and its two unknowns are answered before
   Norwegian is called.
4. **If the socket fails or the architect reads D33 against it, Terry chooses between rank 1 and
   rank 3.** Rank 1 is the surest plain request; rank 3 is less to build and costs cents.
5. **File the ticket now**, and ask the architect whether rank 4 is worth a few research requests.

**A second risk for the real checker, whichever fix is chosen (documented and inferred).** Cron
Triggers "run on underutilized machines"
(<https://developers.cloudflare.com/workers/configuration/cron-triggers/>), and placement "only
affects the execution of fetch event handlers"
(<https://developers.cloudflare.com/workers/configuration/placement/>). Once the forwarded header is
out of the way, Akamai will geolocate the connecting address, and a scheduled run in a data centre
outside the US could be sent to another market (Akamai placed one Cloudflare sample address in
London). The proof runs do not show this, because a US runner called the Worker. The checker
SHOULD check `x-nclh-country` on every read, as D33 already requires, and a placement hint such as
`region = "aws:us-east-1"` on a Worker whose fetch handler the scheduled handler calls is the
feature to try if it happens. Ranks 2 and 3 carry this risk; rank 1 does not.

## Run 6's partial results, and what they do to the hypothesis

Added at 2:25pm EST, after the coordinator relayed run 6 (2:24pm EST).

- **Reported:** the Worker ran in MSP, country US. `cdn-cgi/trace` gave
  `ip=2a06:98c0:3600::103`, `colo=MSP`, `loc=US`, as predicted. `httpbin.org/anything` listed
  `Accept-Encoding`, `Cache-Control`, `Cdn-Loop`, `Cf-Ew-Via`, `Cf-Ray`, `Cf-Visitor`, `Cf-Worker`,
  `Host` and `Pragma`, and no `X-Forwarded-For`, `Cf-Connecting-Ip` or `Forwarded`. The Akamai
  echo was not parsed. Norwegian's plain request was still answered 301 to `/uk/en/`.
- **`httpbin`'s header list cannot show `X-Forwarded-For` (observed, 2:25pm EST).** A request from
  this host to `https://httpbin.org/anything` carrying `X-Forwarded-For`, `X-Real-IP`,
  `CF-Connecting-IP` and `Forwarded` came back listing only `Cf-Connecting-Ip` and `Forwarded` of
  the four. httpbin hides `X-Forwarded-For` and `X-Real-Ip` unless the URL has `?show_env=1`, and
  reports the forwarded chain in its `origin` field instead (`192.0.2.7,<this host's address>` in my
  test: the address I sent, then this host's).
- **So the missing `X-Forwarded-For` is not evidence either way.** The reading that decides is
  run 6's `origin` field. Two addresses, the first `2a06:98c0:3600::103`, mean Cloudflare sent the
  header. One address means it did not.
- **The missing `Cf-Connecting-Ip` and `Forwarded` are real**, since httpbin does show those. My
  prediction that `Cf-Connecting-Ip` would carry the fixed Worker address was wrong, and the
  table above is corrected. **This weakens the hypothesis a little**: Cloudflare's reference says
  `X-Forwarded-For` normally equals `CF-Connecting-IP`, so an absent `CF-Connecting-IP` makes an
  absent `X-Forwarded-For` more plausible than I had assumed.
- **What Akamai's edge could see that httpbin's listing does not:** `X-Forwarded-For` (hidden, as
  above), and the connecting address. `httpbin.org` has IPv6 addresses and `www.ncl.com` has
  none, so the Worker MAY have reached httpbin from an IPv6 address and Norwegian from an IPv4
  one.
- **Two explanations remain, and they are the first two columns of the table above.** Either the
  header is sent and Akamai geolocates it, or no header is sent and Akamai places the MSP data
  centre's IPv4 egress address outside the US. Akamai placed six of my seven Cloudflare sample
  addresses in US cities and one in London, so the second is possible. What is established either
  way: Norwegian's redirect is made at Akamai's edge from its geolocation, and it follows
  `X-Forwarded-For` when one is present (requests 1 and 2).
- **Run 7's Akamai echo decides between them.** `Network: AS 132892` with an echoed
  `X-Forwarded-For` is the header; `Network: AS 13335` with a location outside the US and no
  echoed header is the egress address. Adding `?show_env=1` to the httpbin URL shows the header
  there too.
- **Parsing the echo:** its body is one line of HTML with `<br>` between fields. The first
  `Client-IP:`, `Location:` and `Network:` are the client's; a second `Location:` and
  `Network:` after `Akamai Server IP:` are the edge server's and MUST NOT be taken for the
  client's. Each of those four labels is followed by one space, then its value. With `?debug` the
  received headers follow the second `<hr>`, each as `Name: value` up to the next `<br>`.
- **If the egress address is the cause, the ranking changes.** Deleting the header (rank 5) and
  the Worker stating its own address (rank 7) no longer apply. The raw socket (rank 2) becomes a
  gamble on how Akamai places a different prefix. The Lambda relay (rank 1) and Browser Rendering
  (rank 3) still work, though Browser Rendering then depends on which address its browser leaves
  from, and its two reads so far were `us`. Placement hints and the ticket's question 5, on
  pinning the egress country, become the Cloudflare-side questions that matter.

## Draft support ticket for Cloudflare

**Subject:** Worker `fetch()` to a non-Cloudflare origin: which client-address headers are sent, and
can they be omitted?

**Product:** Workers (Workers Paid). Worker `itinerarywatch` on
`itinerarywatch.sixbuckssolutions.workers.dev`, compatibility date 2026-11-27, no Smart Placement.

**What we see.** Our Worker makes a plain `fetch()` GET to a third-party site that is served by
Akamai, not Cloudflare (`www.ncl.com`, a CNAME to `edgekey.net`, IPv4 only). The origin answers
`301` to its UK market path in five runs on 2026-11-29 (17:46Z, 18:24Z, 18:33Z, 18:41Z and one
later that afternoon), although the Worker was called from a GitHub-hosted runner in Azure
`westus2`. The same request from a US host outside Cloudflare gets `200`. We reproduced the `301`
from that US host by adding only `X-Forwarded-For: 2a06:98c0:3600::103`, and Akamai's public tool
(`https://whatismyip.akamai.com/advanced`) places that address in London, GB. A page loaded through
Browser Rendering on the same account reaches the same API and gets `200` in the US market. We will
add the Worker's own readings of `request.cf.colo`, `https://whatismyip.akamai.com/advanced?debug`
and `https://httpbin.org/anything` from our next run, with its `cf-ray`.

**Questions.**

1. When a Worker on a `workers.dev` hostname calls `fetch()` with a newly built request to an
   origin that is not on Cloudflare, exactly which headers does Cloudflare add, and with what
   values? In particular, are `CF-Connecting-IP` and `X-Forwarded-For` set to
   `2a06:98c0:3600::103`? The HTTP headers reference describes that value for cross-zone
   subrequests and says only that for a non-Cloudflare zone "the Worker script controls the client
   IP headers".
2. Is the answer different in a `scheduled` handler, where there is no incoming request?
3. Is there a supported way to send no client-address header at all (`X-Forwarded-For`,
   `CF-Connecting-IP`) on such a subrequest, so that a third-party CDN geolocates the connection's
   real source address? Deleting the header in the Worker, an empty value, a compatibility flag
   and a `cf` request option are the candidates we can think of.
4. If they cannot be omitted, is setting them to the Worker's real egress address supported, and
   how can a Worker learn that address?
5. From which addresses does a Worker's `fetch()` egress: the data centre the Worker runs in, and
   always? Can the egress country be pinned, or made to match the Worker's data centre, on Workers
   Paid? Do Smart Placement or placement hints change it, and do they apply to `scheduled`
   handlers?
6. Do outbound TCP sockets (`connect()`) egress from the same data centre, and from which prefix,
   given that the documentation says it is outside the published ranges?
7. Responses to the Worker's `fetch()` report `server: cloudflare` and a `cf-cache-status`, for
   this origin and for another Akamai-served origin that answers `200`. Is the origin's `Server`
   header replaced on every Worker subrequest, and is there a way to read the origin's own value?
8. From which addresses and data centres does Browser Rendering's traffic egress, and does it ever
   carry `X-Forwarded-For` or `CF-Connecting-IP`?

**What we are not asking for.** We do not want to present a false location. We want the origin to
see the request's real source and nothing else.

**No secrets are in this ticket**: no keys, tokens, account identifiers or cookies. The `cf-ray`
values of the failing subrequests are not in our records yet; the next run can capture them if
support needs them.

## What I could not settle

- **Whether the Worker's request carries `X-Forwarded-For: 2a06:98c0:3600::103`.** Inferred from
  the documents and the reproduction, not observed. Run 6 observes it.
- **Whether a Worker can delete or change that header** on a subrequest to a non-Cloudflare
  origin. A 2022 community thread reports that `X-Real-IP` drives both headers
  (<https://community.cloudflare.com/t/overriding-cf-connecting-ip-in-subrequests-destined-for-a-non-cloudflare-customer-zone/352850>);
  I could read only its search summary, because the page refused my fetch.
- **Norwegian's exact edge rule**: which countries map to which market, and whether any cookie,
  parameter or path exempts a request. Only one forwarded address was tried.
- **Whether another Norwegian hostname or path avoids the redirect.** Not tested.
- **How Akamai places the addresses of a Worker's raw sockets, and of a scheduled run's data
  centre.**
- **Why Cloudflare stamps `server: cloudflare`**: inferred from the evidence, with no document
  found.
- **Public echo services built on Workers** would have shown a Worker's outgoing headers directly;
  the three I tried refused (a key was needed, or they were rate limited), so that check is left
  to run 6.

## A second opinion, checked against the runs

**Added by the architect on 2026-11-29**, after Terry relayed another agent's reading of the same
problem. That agent had not seen runs 7 and 8.

- **It held that the placeholder in `X-Forwarded-For` was probably an artifact** of an echo service
  hosted on Cloudflare, since Cloudflare's header reference says a subrequest to a non-Cloudflare
  host carries the client's address. **Runs 7 and 8 say otherwise (observed):** Akamai's own echo,
  served by Akamai, received `X-Forwarded-For: 2a06:98c0:3600::103` with a Cloudflare IPv4 client
  address, and placed the request in London; httpbin, hosted on AWS, received
  `2a06:98c0:3600::103,104.22.17.65`, whose second entry is the connecting Cloudflare address that
  httpbin's own load balancer appends. So a Worker's direct `fetch` to a host outside Cloudflare
  carries the placeholder, which is not what the header reference describes.
- **It asked whether `www.ncl.com` is proxied by Cloudflare.** It is not: it is a CNAME to Akamai's
  `edgekey.net`, and Cloudflare's edge refuses the name with error 1001 (above). So its second case
  holds: Akamai takes the location from `X-Forwarded-For`.
- **It adds that Kenton Varda, the Workers tech lead, has said geo-IP databases place
  `2a06:98c0:3600::103` in GB** (relayed, not checked here), which matches the RIPE record above.
- **Its suggestions, against what was done:** fetching an echo host outside Cloudflare is runs 7 and
  8; deleting `X-Forwarded-For` was tried and Cloudflare added it back; setting it is untested and
  bounded by D33; changing Norwegian's Akamai configuration is not open to ItineraryWatch; and
  `wrangler dev --remote` could not run on the host and adds a `cf-workers-preview-token` header.

**Follow-up card, 2026-11-29:** Terry asked for the first-ranked fix, a US relay, to be carried
forward; it is card #14 in Backlog, "A US relay so Akamai sees a US source for Norwegian", for v0.4
to weigh against the other fixes here.
