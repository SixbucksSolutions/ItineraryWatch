//! The fake `Fetch`, the fake clock, the fixtures, the builders of constructed responses and the
//! assertions every test file of the adapter's suite shares.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every constructed case is built in code** by changing a parsed copy of a recorded fixture,
//!   or by building a response from a list of days. No fixture file is added or changed.
//! - **No test makes a live request.** Every response comes from [`Fake`], which panics on a URL
//!   no test served, so a read that asks for a URL it should not is a failed test.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use norwegian::{Clock, NorwegianAdapter, NorwegianRead, ResponseCache};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Fetch, FetchError, HttpRequest, HttpResponse,
    Itinerary, Port, ReadError, Sailing, Stop, TimeOfDay,
};
use serde_json::{Value, json};

/// Terry's search, as he would paste it.
pub(crate) const TERRY_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// The canonical form of Terry's search.
pub(crate) const TERRY_CANONICAL: &str =
    "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

/// The search request for Terry's search.
pub(crate) const SEARCH_URL: &str = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0";

/// Norwegian Joy's itinerary, from the recorded search.
pub(crate) const JOY_CODE: &str = "JOY9MIANASCBRORJWILFMHMIA";

/// Norwegian Joy's package, from the recorded search.
pub(crate) const JOY_PACKAGE: &str = "27216624";

/// Joy's sailings request for Terry's search.
pub(crate) const JOY_SAILINGS_URL: &str =
    "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028";

/// Joy's events request, which has no query.
pub(crate) const JOY_EVENTS_URL: &str =
    "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624";

/// Norwegian Pearl's itinerary, from the recorded search.
pub(crate) const PEARL_CODE: &str = "PEARL12PHLPHISLUBGIANUSJUPOPPHL";

/// Norwegian Pearl's package, from the recorded search.
pub(crate) const PEARL_PACKAGE: &str = "25389799";

/// Pearl's sailings request for Terry's search.
pub(crate) const PEARL_SAILINGS_URL: &str =
    "https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHISLUBGIANUSJUPOPPHL?dates=Jan-2028";

/// Pearl's events request.
pub(crate) const PEARL_EVENTS_URL: &str =
    "https://www.ncl.com/api/vacations/events/PEARL12PHLPHISLUBGIANUSJUPOPPHL/package/25389799";

/// The `User-Agent` of every request.
pub(crate) const CHROME_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

/// Where the fake clock starts, so that a read that used the clock's reading as a duration would
/// show.
const CLOCK_START: Duration = Duration::from_secs(5_000);

/// The start of the cache sentence a failed read's detail ends with.
const CACHE_LEAD: &str = "Cache (cdn-cache/x-envoy-upstream-service-time), request by request: ";

/// A fixture's bytes, from `fixtures/norwegian/`.
pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/norwegian/{}"),
        name
    );
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {path}: {error}"))
}

/// A JSON fixture, parsed.
pub(crate) fn fixture_json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name))
        .unwrap_or_else(|error| panic!("Fixture {name} is not JSON: {error}"))
}

/// What a fetch gives: a response, or no response.
#[derive(Clone)]
pub(crate) enum Reply {
    /// A response.
    Response(HttpResponse),
    /// No response, with the transport's text.
    NoResponse(String),
}

impl Reply {
    /// A response with a status, headers and a body.
    pub(crate) fn raw(status: u16, headers: &[(&str, &str)], body: impl Into<Vec<u8>>) -> Self {
        let mut builder = http::Response::builder().status(status);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        Self::Response(builder.body(body.into()).expect("A valid response"))
    }

    /// A `200` with the headers the site sends, for the US market, and a JSON body.
    pub(crate) fn json(body: &Value) -> Self {
        Self::json_in(body, Some("us"))
    }

    /// A `200` with the headers the site sends, for `country` (no header when `None`).
    pub(crate) fn json_in(body: &Value, country: Option<&str>) -> Self {
        let mut headers = vec![
            ("content-type", "application/json"),
            ("server", "istio-envoy"),
            ("server-timing", "cdn-cache; desc=HIT"),
            ("x-envoy-upstream-service-time", "156"),
        ];
        if let Some(country) = country {
            headers.push(("x-nclh-country", country));
        }
        Self::raw(200, &headers, body.to_string())
    }

    /// A response with the status and headers of a `.meta.json` fixture and a body.
    pub(crate) fn recorded(meta_file: &str, body: &Value) -> Self {
        let meta = fixture_json(meta_file);
        let status = u16::try_from(meta["status"].as_u64().expect("The meta has a status"))
            .expect("The status fits");
        let headers: Vec<(String, String)> = meta["headers"]
            .as_object()
            .expect("The meta has headers")
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().expect("A text").to_owned()))
            .collect();
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        Self::raw(status, &headers, body.to_string())
    }

    /// No response.
    pub(crate) fn none(message: &str) -> Self {
        Self::NoResponse(message.to_owned())
    }
}

/// A fake transport: it serves the reply routed to each request's URL, keeps every request it was
/// given, and moves its clock on after each request by a step the test set.
pub(crate) struct Fake {
    routes: RefCell<HashMap<String, Reply>>,
    seen: RefCell<Vec<HttpRequest>>,
    now: Rc<Cell<Duration>>,
    steps: Vec<Duration>,
}

impl Fake {
    /// A transport with no route.
    pub(crate) fn new() -> Self {
        Self {
            routes: RefCell::new(HashMap::new()),
            seen: RefCell::new(Vec::new()),
            now: Rc::new(Cell::new(CLOCK_START)),
            steps: Vec::new(),
        }
    }

    /// Serves `reply` to every request for `url`, in place of any earlier route.
    pub(crate) fn route(&self, url: &str, reply: Reply) {
        self.routes.borrow_mut().insert(url.to_owned(), reply);
    }

    /// Moves the clock on by these many seconds after the request of the same place in the list
    /// (the first after the first request), and by nothing after the rest.
    pub(crate) fn with_steps(mut self, seconds: &[u64]) -> Self {
        self.steps = seconds
            .iter()
            .map(|seconds| Duration::from_secs(*seconds))
            .collect();
        self
    }

    /// The clock the transport moves on.
    pub(crate) fn clock(&self) -> StepClock {
        StepClock(Rc::clone(&self.now))
    }

    /// Every request it was given, in order.
    pub(crate) fn requests(&self) -> Vec<HttpRequest> {
        self.seen.borrow().clone()
    }

    /// The URL of every request it was given, in order.
    pub(crate) fn urls(&self) -> Vec<String> {
        self.seen
            .borrow()
            .iter()
            .map(|request| request.uri().to_string())
            .collect()
    }

    /// The number of requests it was given.
    pub(crate) fn count(&self) -> usize {
        self.seen.borrow().len()
    }

    /// Reads Terry's search over this transport.
    pub(crate) fn read(&self) -> NorwegianRead {
        self.read_url(TERRY_URL)
    }

    /// Reads a search over this transport, with its clock.
    pub(crate) fn read_url(&self, search_url: &str) -> NorwegianRead {
        NorwegianAdapter.read_with_cache(search_url, self, &self.clock())
    }
}

impl Fetch for Fake {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let url = request.uri().to_string();
        let number = self.seen.borrow().len();
        self.seen.borrow_mut().push(request);
        if let Some(step) = self.steps.get(number) {
            self.now.set(self.now.get() + *step);
        }
        let reply = self
            .routes
            .borrow()
            .get(&url)
            .cloned()
            .unwrap_or_else(|| panic!("The read asked for {url}, which no test served."));
        match reply {
            Reply::Response(response) => Ok(response),
            Reply::NoResponse(message) => Err(FetchError(message)),
        }
    }
}

/// A clock the fake transport moves on.
pub(crate) struct StepClock(Rc<Cell<Duration>>);

impl Clock for StepClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

/// The recorded search of 2026-11-30, whole.
pub(crate) fn recorded_search() -> Value {
    fixture_json("recorded-2026-11-30-search.json")
}

/// The recorded search with only the itineraries `codes`, in that order, and `total` their number.
pub(crate) fn search_of(codes: &[&str]) -> Value {
    let mut search = recorded_search();
    let all = search["itineraries"]
        .as_array()
        .expect("The search has its itineraries")
        .clone();
    let kept: Vec<Value> = codes
        .iter()
        .map(|code| {
            all.iter()
                .find(|itinerary| itinerary["code"].as_str() == Some(code))
                .unwrap_or_else(|| panic!("The recorded search has no {code}"))
                .clone()
        })
        .collect();
    search["total"] = json!(kept.len());
    search["itineraries"] = Value::Array(kept);
    search
}

/// The recorded search with these itineraries and this `total`.
pub(crate) fn search_with(itineraries: Vec<Value>, total: u64) -> Value {
    let mut search = recorded_search();
    search["total"] = json!(total);
    search["itineraries"] = Value::Array(itineraries);
    search
}

/// Makes exactly the options `codes` of `filter` selected in a search response.
pub(crate) fn set_selected(search: &mut Value, filter: &str, codes: &[&str]) {
    let options = search["filters"][filter]["options"]
        .as_array_mut()
        .expect("The filter has its options");
    for option in options {
        let selected = codes.contains(&option["code"].as_str().expect("An option has a code"));
        option["isSelected"] = json!(selected);
    }
}

/// A made-up itinerary of 9 days, which is Joy's with its own code, package, ship and title.
pub(crate) fn itinerary_n(index: usize) -> Value {
    let mut itinerary = search_of(&[JOY_CODE])["itineraries"][0].clone();
    itinerary["code"] = json!(format!("TEST{index:02}"));
    itinerary["packageId"] = json!(format!("9{index:03}"));
    itinerary["ship"]["title"] = json!(format!("Norwegian Test {index}"));
    itinerary["title"] = json!(format!("Test itinerary {index}"));
    itinerary
}

/// Removes the value `pointer` points to, which MUST exist.
pub(crate) fn remove_at(value: &mut Value, pointer: &str) {
    let (parent, key) = pointer.rsplit_once('/').expect("A pointer with a parent");
    let parent = value
        .pointer_mut(parent)
        .unwrap_or_else(|| panic!("{parent} exists"));
    match parent {
        Value::Object(map) => {
            map.remove(key).unwrap_or_else(|| panic!("{key} exists"));
        }
        Value::Array(list) => {
            list.remove(key.parse::<usize>().expect("An index"));
        }
        other => panic!("{other} has no children"),
    }
}

/// Sets the value `pointer` points to, which MUST exist.
pub(crate) fn set_at(value: &mut Value, pointer: &str, new: Value) {
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("{pointer} exists")) = new;
}

/// `start` (`YYYY-MM-DD`) plus `days` days, as text.
pub(crate) fn plus(start: &str, days: u16) -> String {
    date(start).add_days(days).expect("A real date").to_string()
}

/// A sailings row.
pub(crate) fn row(
    sail_id: &str,
    package: &str,
    start: &str,
    end: &str,
    sequence: &str,
    room: &str,
) -> Value {
    json!({
        "sailId": sail_id,
        "packageId": package,
        "sailingEventSequence": sequence,
        "sailStartDate": format!("{start}T00:00"),
        "sailEndDate": format!("{end}T00:00"),
        "stateroomType": room,
        "status": "AVAILABLE",
        "currencyCode": "USD",
    })
}

/// A sailings response for `code` with these rows.
pub(crate) fn sailings_body(code: &str, rows: &[Value]) -> Value {
    json!({ "itineraryCode": code, "pricingStateRooms": rows })
}

/// One event of a day, as the events response lists it.
#[derive(Clone, Copy)]
pub(crate) enum Ev {
    /// A `DEPARTURE`: port code, title, time.
    Dep(&'static str, &'static str, &'static str),
    /// An `ARRIVAL`: port code, title, time.
    Arr(&'static str, &'static str, &'static str),
    /// An `AT_SEA`.
    Sea,
    /// A `SCENIC`: port code, title, time.
    Scenic(&'static str, &'static str, &'static str),
    /// Any other kind of event: its kind, port code, title, time.
    Other(&'static str, &'static str, &'static str, &'static str),
}

impl Ev {
    /// The event's kind, port code, title and time.
    fn parts(
        self,
    ) -> (
        &'static str,
        &'static str,
        Option<&'static str>,
        &'static str,
    ) {
        match self {
            Self::Dep(code, title, time) => ("DEPARTURE", code, Some(title), time),
            Self::Arr(code, title, time) => ("ARRIVAL", code, Some(title), time),
            Self::Sea => ("AT_SEA", "", None, "00:00"),
            Self::Scenic(code, title, time) => ("SCENIC", code, Some(title), time),
            Self::Other(kind, code, title, time) => (kind, code, Some(title), time),
        }
    }
}

/// A port pair: its `ARRIVAL` then its `DEPARTURE`.
pub(crate) fn pair(
    code: &'static str,
    title: &'static str,
    arrival: &'static str,
    departure: &'static str,
) -> Vec<Ev> {
    vec![
        Ev::Arr(code, title, arrival),
        Ev::Dep(code, title, departure),
    ]
}

/// The days of the recorded Joy sailing, as events: 10 days.
pub(crate) fn joy_days() -> Vec<Vec<Ev>> {
    vec![
        vec![Ev::Dep("MIA", "Miami, Florida", "16:00")],
        pair("NAS", "Nassau, Bahamas", "07:00", "15:00"),
        vec![Ev::Sea],
        pair("CBR", "Cabo Rojo, Dominican Republic", "09:00", "16:00"),
        pair("ORJ", "Oranjestad, Aruba", "11:00", "20:00"),
        pair("WIL", "Willemstad, Curaçao", "07:00", "19:00"),
        vec![Ev::Sea],
        pair("FMH", "Falmouth, Jamaica", "07:00", "15:00"),
        vec![Ev::Sea],
        vec![Ev::Arr("MIA", "Miami, Florida", "07:00")],
    ]
}

/// The days of a plain cruise of `nights` nights: Miami, `nights - 1` days at sea, Miami.
pub(crate) fn standard_days(nights: u16) -> Vec<Vec<Ev>> {
    let mut days = vec![vec![Ev::Dep("MIA", "Miami, Florida", "16:00")]];
    days.extend((1..nights).map(|_| vec![Ev::Sea]));
    days.push(vec![Ev::Arr("MIA", "Miami, Florida", "07:00")]);
    days
}

/// An events response for `code` and `package` of a sailing that departs on `start`, with `days`
/// (the first dated `start`, each next one a day on).
pub(crate) fn events_body(code: &str, package: &str, start: &str, days: &[Vec<Ev>]) -> Value {
    let mut events: Vec<Value> = Vec::new();
    for (index, day) in days.iter().enumerate() {
        let number = index + 1;
        let on = plus(start, u16::try_from(index).expect("A few days"));
        for event in day {
            let (kind, port_code, title, time) = event.parts();
            let order = events.len() + 1;
            let mut value = json!({
                "eventOrder": order,
                "date": format!("{on}T{time}"),
                "relativeCalendarDay": number,
                "cruisingDay": number,
                "event": kind,
                "description": "Made-up text.",
                "portCode": port_code,
                "portTag": "",
                "isTender": false,
                "isEmbarkation": order == 1,
                "isDisembarkation": number == days.len() && day.len() == 1,
                "isIdlCrossing": false,
            });
            if let Some(title) = title {
                value["title"] = json!(title);
            }
            events.push(value);
        }
    }
    json!({ "itineraryCode": code, "packageId": package, "events": events })
}

/// The `sailingEventSequence` the events encode to: for each event its code (`ATSEA` for an
/// `AT_SEA`, else its `portCode`), consecutive equal codes written once, followed by the run's
/// length when it is more than 1.
pub(crate) fn sequence_of(events: &Value) -> String {
    let codes: Vec<&str> = events["events"]
        .as_array()
        .expect("The events response has its events")
        .iter()
        .map(|event| {
            if event["event"] == "AT_SEA" {
                "ATSEA"
            } else {
                event["portCode"].as_str().expect("A port code")
            }
        })
        // An empty port code, which only scenic cruising may have, adds nothing.
        .filter(|code| !code.is_empty())
        .collect();
    let mut sequence = String::new();
    let mut index = 0;
    while index < codes.len() {
        let run = codes[index..]
            .iter()
            .take_while(|code| **code == codes[index])
            .count();
        sequence.push_str(codes[index]);
        if run > 1 {
            sequence.push_str(&run.to_string());
        }
        index += run;
    }
    sequence
}

/// The responses a read of one itinerary over a search is served: Joy's, by default.
#[derive(Clone)]
pub(crate) struct World {
    /// The search's response.
    pub(crate) search: Value,
    /// Joy's sailings response.
    pub(crate) sailings: Value,
    /// Joy's events response.
    pub(crate) events: Value,
}

impl World {
    /// The recorded Joy sailing: the recorded search cut to Joy with `total` 1, and Joy's recorded
    /// sailings and events.
    pub(crate) fn joy() -> Self {
        Self {
            search: search_of(&[JOY_CODE]),
            sailings: fixture_json("recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.json"),
            events: fixture_json(
                "recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json",
            ),
        }
    }

    /// Joy's itinerary and sailing with these days (which MUST be 10), built in code: the events
    /// from the days, and each row's sequence from the events.
    pub(crate) fn joy_with_days(days: &[Vec<Ev>]) -> Self {
        let mut world = Self::joy();
        world.events = events_body(JOY_CODE, JOY_PACKAGE, "2028-01-31", days);
        world.resequence();
        world
    }

    /// Joy's world with a sailing of `nights` nights departing 2028-01-05 on a plain cruise: the
    /// itinerary's `duration.days` is `nights`.
    pub(crate) fn with_nights(nights: u16) -> Self {
        let mut world = Self::joy();
        world.search["itineraries"][0]["duration"]["days"] = json!(nights);
        let start = "2028-01-05";
        world.events = events_body(JOY_CODE, JOY_PACKAGE, start, &standard_days(nights));
        let sequence = sequence_of(&world.events);
        let end = plus(start, nights);
        world.sailings = sailings_body(
            JOY_CODE,
            &[row("63721", JOY_PACKAGE, start, &end, &sequence, "INSIDE")],
        );
        world
    }

    /// Writes the events' sequence into every sailings row.
    pub(crate) fn resequence(&mut self) {
        let sequence = sequence_of(&self.events);
        for row in self.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("The sailings have their rows")
        {
            row["sailingEventSequence"] = json!(sequence);
        }
    }

    /// A transport serving the three responses, as the site sends them.
    pub(crate) fn fake(&self) -> Fake {
        let fake = Fake::new();
        fake.route(SEARCH_URL, Reply::json(&self.search));
        fake.route(JOY_SAILINGS_URL, Reply::json(&self.sailings));
        fake.route(JOY_EVENTS_URL, Reply::json(&self.events));
        fake
    }
}

/// The URLs of Joy's three requests, in order.
pub(crate) const JOY_URLS: [&str; 3] = [SEARCH_URL, JOY_SAILINGS_URL, JOY_EVENTS_URL];

/// A transport for a search of `itineraries` made-up itineraries (`TEST00` and on), each with
/// `per` sailings of 9 nights in January 2028 (the first on the 2nd, the second on the 14th), each
/// with plain events. Each sailing's package is `7`, the itinerary's two digits and the sailing's
/// number.
pub(crate) fn generated(itineraries: usize, per: usize) -> Fake {
    let fake = Fake::new();
    let list: Vec<Value> = (0..itineraries).map(itinerary_n).collect();
    let total = u64::try_from(itineraries).expect("A few itineraries");
    fake.route(SEARCH_URL, Reply::json(&search_with(list, total)));
    for index in 0..itineraries {
        let code = format!("TEST{index:02}");
        let mut rows = Vec::new();
        for number in 0..per {
            let start = ["2028-01-02", "2028-01-14", "2028-01-23"][number];
            let package = format!("7{index:02}{number}");
            let events = events_body(&code, &package, start, &standard_days(9));
            let sequence = sequence_of(&events);
            let end = plus(start, 9);
            for room in ["INSIDE", "BALCONY"] {
                let sail_id = format!("8{index:02}{number}");
                rows.push(row(&sail_id, &package, start, &end, &sequence, room));
            }
            fake.route(
                &format!("https://www.ncl.com/api/vacations/events/{code}/package/{package}"),
                Reply::json(&events),
            );
        }
        fake.route(
            &format!("https://www.ncl.com/api/vacations/sailings/{code}?dates=Jan-2028"),
            Reply::json(&sailings_body(&code, &rows)),
        );
    }
    fake
}

/// A date, `YYYY-MM-DD`.
pub(crate) fn date(text: &str) -> Date {
    text.parse().expect("A real date")
}

/// A time of day, `HH:MM`.
pub(crate) fn time(text: &str) -> TimeOfDay {
    text.parse().expect("A real time")
}

/// A port stop with its times, each `HH:MM` or absent.
pub(crate) fn port(name: &str, arrival: Option<&str>, departure: Option<&str>) -> Stop {
    Stop::Port(Port {
        name: name.to_owned(),
        arrival: arrival.map(time),
        departure: departure.map(time),
    })
}

/// A day of one or more stops.
pub(crate) fn day(on: &str, stops: Vec<Stop>) -> Day {
    Day::new(date(on), stops).expect("A valid day")
}

/// A day at sea.
pub(crate) fn sea_day(on: &str) -> Day {
    Day::at_sea(date(on))
}

/// The recorded Joy sailing as a record, from the day table of the adapter's contract.
pub(crate) fn joy_record() -> Sailing {
    Sailing {
        cruise_line: CruiseLine::Norwegian,
        ship: "Norwegian Joy".to_owned(),
        departure: date("2028-01-31"),
        itinerary: Itinerary {
            code: JOY_CODE.to_owned(),
            title: "9-Day Caribbean Round-Trip Miami: Aruba, Jamaica & Domincan Republic"
                .to_owned(),
        },
        days: vec![
            day(
                "2028-01-31",
                vec![port("Miami, Florida", None, Some("16:00"))],
            ),
            day(
                "2028-02-01",
                vec![port("Nassau, Bahamas", Some("07:00"), Some("15:00"))],
            ),
            sea_day("2028-02-02"),
            day(
                "2028-02-03",
                vec![port(
                    "Cabo Rojo, Dominican Republic",
                    Some("09:00"),
                    Some("16:00"),
                )],
            ),
            day(
                "2028-02-04",
                vec![port("Oranjestad, Aruba", Some("11:00"), Some("20:00"))],
            ),
            day(
                "2028-02-05",
                vec![port("Willemstad, Curaçao", Some("07:00"), Some("19:00"))],
            ),
            sea_day("2028-02-06"),
            day(
                "2028-02-07",
                vec![port("Falmouth, Jamaica", Some("07:00"), Some("15:00"))],
            ),
            sea_day("2028-02-08"),
            day(
                "2028-02-09",
                vec![port("Miami, Florida", Some("07:00"), None)],
            ),
        ],
    }
}

/// The sailing's records of a successful read.
pub(crate) fn sailings_of(read: &NorwegianRead) -> &[Sailing] {
    match &read.result {
        Ok(sailings) => sailings,
        Err(error) => panic!("Expected a read, got {error:?}"),
    }
}

/// The cache sentence a failed read's detail MUST end with for these responses.
pub(crate) fn cache_sentence(responses: &[ResponseCache]) -> String {
    let pairs: Vec<String> = responses
        .iter()
        .map(|response| {
            format!(
                "{}/{}",
                response.cdn_cache.as_deref().unwrap_or("none"),
                response.upstream_service_time.as_deref().unwrap_or("none"),
            )
        })
        .collect();
    format!("{CACHE_LEAD}{}.", pairs.join(", "))
}

/// Checks that `read` failed for `reason`, and gives the failure. The detail MUST be a sentence
/// that starts with a capital, hold no cookie and no `User-Agent`, and end with the cache sentence
/// of the responses that came back (and hold none when none came back).
pub(crate) fn failure_of(read: &NorwegianRead, reason: FailureReason) -> &Failure {
    let Err(ReadError::Failed(failure)) = &read.result else {
        panic!(
            "Expected a failed read for {reason:?}, got {:?}",
            read.result
        );
    };
    assert_eq!(failure.reason, reason, "{}", failure.detail);
    assert!(
        failure
            .detail
            .chars()
            .next()
            .is_some_and(char::is_uppercase),
        "The detail starts with a capital: {:?}",
        failure.detail
    );
    for secret in ["ak_country", "Mozilla", "no-cache"] {
        assert!(
            !failure.detail.contains(secret),
            "The detail holds no header value but the market's: {:?}",
            failure.detail
        );
    }
    if read.responses.is_empty() {
        assert!(
            !failure.detail.contains("Cache ("),
            "With no response the detail has no cache sentence: {:?}",
            failure.detail
        );
    } else {
        let tail = format!(" {}", cache_sentence(&read.responses));
        let own = failure.detail.strip_suffix(&tail).unwrap_or_else(|| {
            panic!(
                "The detail ends with the cache sentence {tail:?}: {:?}",
                failure.detail
            )
        });
        assert!(
            !own.is_empty() && !own.contains("Cache ("),
            "The failure's own sentence comes first: {:?}",
            failure.detail
        );
    }
    failure
}

/// Reads Terry's search over `fake` and checks that the read failed for `reason` after exactly
/// `requests` requests. Gives the read.
pub(crate) fn assert_fails(fake: &Fake, reason: FailureReason, requests: usize) -> NorwegianRead {
    let read = fake.read();
    failure_of(&read, reason);
    assert_eq!(
        fake.count(),
        requests,
        "The requests made: {:?}",
        fake.urls()
    );
    read
}

/// Checks that Terry's search read over `fake` is the single Joy sailing and that `requests`
/// requests were made.
pub(crate) fn assert_reads_joy(fake: &Fake, requests: usize) {
    let read = fake.read();
    assert_eq!(sailings_of(&read), [joy_record()], "The sailings read");
    assert_eq!(
        fake.count(),
        requests,
        "The requests made: {:?}",
        fake.urls()
    );
}

/// A request header's value.
pub(crate) fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}
