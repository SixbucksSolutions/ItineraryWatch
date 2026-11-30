//! The canonical form of a Norwegian search (E0.5-T01-S02), through `canonical_search`: what two
//! URLs share exactly when they read as one search, and what keeps two searches that could list
//! different itineraries apart. A search's id is a hash of it, so a test here pins the text
//! itself. No test makes a request.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Two URLs MUST share a form exactly when they differ only in what the reader ignores**: the
//!   `sort`, a tracking parameter, the fragment, the order of the parameters, the case of the
//!   scheme and the host, the default port, and how a value is spelled (plain or percent-encoded).
//! - **`canonical_search` MUST refuse exactly the URLs `search_request` refuses.**
//! - The generated tests use a fixed seed, so that a failure is the same on every run.

use norwegian::{canonical_search, search_request};

/// Terry's example search (D2).
const TERRY: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// Terry's search's canonical form. A search's id is a hash of this text, so a change to it splits
/// every stored search's history.
const TERRY_CANONICAL: &str = "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

/// The canonical form of a URL that is a search.
fn canonical(url: &str) -> String {
    canonical_search(url).unwrap_or_else(|error| panic!("{url:?} is a search: {error}"))
}

/// A search URL with these three values, in the site's order, and nothing else.
fn with(destinations: &str, dates: &str, durations: &str) -> String {
    format!(
        "https://www.ncl.com/vacations?destinations={destinations}&dates={dates}&durations={durations}"
    )
}

/// A small deterministic pseudo-random generator (xorshift64*), so that no dependency is needed.
struct Random(u64);

impl Random {
    /// The next number below `bound`.
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let next = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33;
        usize::try_from(next).expect("A 31-bit number fits") % bound
    }

    /// A choice from `items`.
    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }

    /// Whether a coin lands heads.
    fn coin(&mut self) -> bool {
        self.below(2) == 0
    }
}

#[test]
fn terrys_search_has_the_form_the_documents_give() {
    assert_eq!(canonical(TERRY), TERRY_CANONICAL);
}

#[test]
fn the_form_starts_with_norwegian_and_holds_the_three_filters_in_order() {
    let form = canonical(TERRY);

    assert!(form.starts_with("norwegian:"), "{form}");
    let destinations = form.find("destinations=").expect("destinations");
    let dates = form.find("&dates=").expect("dates");
    let durations = form.find("&durations=").expect("durations");
    assert!(destinations < dates && dates < durations, "{form}");
    assert!(!form.contains("sort"), "{form}");
    assert!(!form.contains('#'), "{form}");
}

#[test]
fn the_form_is_the_same_each_time() {
    assert_eq!(canonical(TERRY), canonical(TERRY));
}

#[test]
fn the_sort_does_not_change_the_form() {
    let plain = with("CARIBBEAN", "Jan-2028", "15,9-14");
    let base = canonical(&plain);
    for sort in [
        "duration_desc",
        "duration_asc",
        "price_asc",
        "recommended",
        "anything",
        "duration%5Fdesc",
    ] {
        assert_eq!(canonical(&format!("{plain}&sort={sort}")), base, "{sort}");
    }
    assert_eq!(base, TERRY_CANONICAL);
}

#[test]
fn tracking_parameters_and_the_fragment_do_not_change_the_form() {
    let base = canonical(TERRY);
    for url in [
        format!("{TERRY}&utm_source=x&gclid=y"),
        format!("{TERRY}&fbclid=z"),
        format!("{TERRY}&utm_source=x&utm_source=y"),
        format!("{TERRY}&UTM_SOURCE=x&GCLID=&fbclid"),
        format!("{TERRY}&utm_=x&%75tm_medium=y"),
        TERRY.replacen("vacations?", "vacations?utm_medium=mail&gclid=abc&", 1),
        format!("{TERRY}#results"),
        format!("{TERRY}#&ships=GEM"),
        format!("{TERRY}&gclid=a#&dates=Feb-2028"),
    ] {
        assert_eq!(canonical(&url), base, "{url}");
    }
    assert!(!base.contains("utm_"), "{base}");
    assert!(!base.contains("gclid"), "{base}");
}

#[test]
fn the_order_of_the_parameters_does_not_change_the_form() {
    let base = canonical(TERRY);
    for url in [
        "https://www.ncl.com/vacations?durations=15,9-14&dates=Jan-2028&destinations=CARIBBEAN",
        "https://www.ncl.com/vacations?sort=duration_desc&durations=15,9-14&destinations=CARIBBEAN&dates=Jan-2028",
        "https://www.ncl.com/vacations?dates=Jan-2028&destinations=CARIBBEAN&sort=duration_desc&durations=15,9-14",
        "https://www.ncl.com/vacations?dates=Jan-2028&durations=15,9-14&destinations=CARIBBEAN&sort=duration_desc",
    ] {
        assert_eq!(canonical(url), base, "{url}");
    }
}

#[test]
fn the_scheme_the_host_and_the_default_port_do_not_change_the_form() {
    let base = canonical(TERRY);
    let tail = &TERRY["https://www.ncl.com".len()..];
    for head in [
        "HTTPS://www.ncl.com",
        "https://WWW.NCL.COM",
        "https://Www.Ncl.Com",
        "https://www.ncl.com:443",
        "HTTPS://WWW.NCL.COM:443",
    ] {
        assert_eq!(canonical(&format!("{head}{tail}")), base, "{head}");
    }
}

#[test]
fn a_percent_encoded_value_gives_the_same_form_as_a_plain_one() {
    let base = canonical(TERRY);
    for url in [
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15%2C9-14",
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15%2c9-14",
        "https://www.ncl.com/vacations?destinations=%43ARIBBEAN&dates=Jan%2D2028&durations=15,9%2D14",
        "https://www.ncl.com/vacations?%64estinations=CARIBBEAN&%64ates=Jan-2028&%64urations=15,9-14",
    ] {
        assert_eq!(canonical(url), base, "{url}");
    }
    assert!(
        !base.contains('%'),
        "No character here needs an escape: {base}"
    );
}

#[test]
fn each_value_is_encoded_as_the_search_request_encodes_it() {
    for (given, form) in [
        ("A%20B", "A%20B"),
        ("A+B", "A%20B"),
        ("A%2BB", "A%2BB"),
        ("A%26B", "A%26B"),
        ("A%3DB", "A%3DB"),
        ("A%2FB", "A%2FB"),
        ("A:B", "A%3AB"),
        ("A%25B", "A%25B"),
        ("A%C3%A9B", "A%C3%A9B"),
        ("A%c3%a9b", "A%C3%A9b"),
        ("A,B", "A,B"),
        ("A%2CB", "A,B"),
        ("A-B_C.D~E", "A-B_C.D~E"),
        ("a%7eb", "a~b"),
    ] {
        let url = with(given, "Jan-2028", "15");
        assert_eq!(
            canonical(&url),
            format!("norwegian:destinations={form}&dates=Jan-2028&durations=15"),
            "{given}"
        );
        // The same bytes the search request sends.
        let request = search_request(&url).expect("A search").uri().to_string();
        assert!(
            request.contains(&format!("destinations={form}&dates=Jan-2028&durations=15")),
            "{request}"
        );
    }
}

#[test]
fn a_value_is_never_reordered_split_or_case_changed() {
    let forms: Vec<String> = [
        ("CARIBBEAN", "Jan-2028", "15,9-14"),
        ("caribbean", "Jan-2028", "15,9-14"),
        ("CARIBBEAN", "jan-2028", "15,9-14"),
        ("CARIBBEAN", "Jan-2028", "9-14,15"),
        ("CARIBBEAN", "Jan-2028", "15,9-14,15"),
        ("CARIBBEAN,ALASKA", "Jan-2028", "15,9-14"),
        ("ALASKA,CARIBBEAN", "Jan-2028", "15,9-14"),
        ("CARIBBEAN", "Jan-2028,Feb-2028", "15,9-14"),
        ("CARIBBEAN", "Feb-2028,Jan-2028", "15,9-14"),
        ("CARIBBEAN", "Jan-2028", "15"),
        ("CARIBBEAN", "Jan-2028", "9-14"),
    ]
    .iter()
    .map(|(destinations, dates, durations)| canonical(&with(destinations, dates, durations)))
    .collect();
    for (index, form) in forms.iter().enumerate() {
        for other in &forms[index + 1..] {
            assert_ne!(form, other);
        }
    }
}

#[test]
fn each_duration_bucket_gives_its_own_form() {
    let forms: Vec<String> = ["1-4", "5-8", "9-14", "15"]
        .iter()
        .map(|bucket| canonical(&with("CARIBBEAN", "Jan-2028", bucket)))
        .collect();
    for (index, form) in forms.iter().enumerate() {
        assert!(
            form.ends_with(&["1-4", "5-8", "9-14", "15"][index]),
            "{form}"
        );
        for other in &forms[index + 1..] {
            assert_ne!(form, other);
        }
    }
}

#[test]
fn two_searches_never_share_a_form_however_a_value_ends() {
    // The values are escaped, so what one holds cannot read as the next parameter.
    let forms: Vec<String> = [
        with("CARIBBEAN", "Jan-2028", "15"),
        with("CARIBBEAN%26dates=Jan-2028", "Jan-2028", "15"),
        with("CARIBBEAN", "Jan-2028%26durations=15", "15"),
        with(
            "CARIBBEAN%26dates%3DJan-2028%26durations%3D15",
            "Jan-2028",
            "15",
        ),
    ]
    .iter()
    .map(|url| canonical(url))
    .collect();
    for (index, form) in forms.iter().enumerate() {
        for other in &forms[index + 1..] {
            assert_ne!(form, other);
        }
    }
}

/// How one value of a search is spelled in a URL: its decoded text, and the spellings of it.
const VALUES: [(&str, &[&str]); 8] = [
    ("CARIBBEAN", &["CARIBBEAN", "%43ARIBBEAN", "CARIBBEA%4E"]),
    ("ALASKA", &["ALASKA", "ALASKA"]),
    (
        "CARIBBEAN,ALASKA",
        &[
            "CARIBBEAN,ALASKA",
            "CARIBBEAN%2CALASKA",
            "CARIBBEAN%2cALASKA",
        ],
    ),
    ("A B", &["A%20B", "A+B", "A%20B"]),
    ("A&B=C", &["A%26B%3DC", "A%26B%3dC"]),
    ("Jan-2028", &["Jan-2028", "Jan%2D2028"]),
    ("jan-2028", &["jan-2028", "%6Aan-2028"]),
    ("é", &["%C3%A9", "%c3%a9"]),
];

/// A search URL for the values at `chosen` in [`VALUES`] (`destinations`, `dates`, `durations`),
/// spelled and decorated at random with what the reader ignores. `durations` indexes the bucket
/// lists inside.
fn decorated(random: &mut Random, chosen: [usize; 2], durations: usize) -> String {
    const BUCKETS: [(&str, &[&str]); 4] = [
        ("15,9-14", &["15,9-14", "15%2C9-14", "15%2c9%2D14"]),
        ("9-14,15", &["9-14,15", "9-14%2C15"]),
        ("1-4", &["1-4", "%31-4"]),
        ("1-4,5-8,9-14,15", &["1-4,5-8,9-14,15"]),
    ];
    let spell =
        |random: &mut Random, spellings: &[&str]| -> String { random.pick(spellings).to_owned() };
    let mut parameters = vec![
        format!("destinations={}", spell(random, VALUES[chosen[0]].1)),
        format!("dates={}", spell(random, VALUES[chosen[1]].1)),
        format!("durations={}", spell(random, BUCKETS[durations].1)),
    ];
    for extra in [
        "sort=duration_desc",
        "sort=price_asc",
        "utm_source=mail",
        "UTM_Medium=x",
        "gclid=",
        "fbclid",
        "gclid=a&gclid=b",
        "",
    ] {
        // A URL MAY have one sort at most, so the two sorts are never both added.
        let is_second_sort = extra == "sort=price_asc"
            && parameters
                .iter()
                .any(|parameter| parameter.starts_with("sort="));
        if random.coin() && !is_second_sort {
            let at = random.below(parameters.len() + 1);
            parameters.insert(at, extra.to_owned());
        }
    }
    // Shuffle the required three and the extras together.
    for index in (1..parameters.len()).rev() {
        let other = random.below(index + 1);
        parameters.swap(index, other);
    }
    let head = random.pick(&[
        "https://www.ncl.com",
        "HTTPS://WWW.NCL.COM",
        "https://www.NCL.com:443",
        "https://Www.ncl.com",
    ]);
    let fragment = random.pick(&["", "", "#results", "#&ships=GEM"]);
    format!("{head}/vacations?{}{fragment}", parameters.join("&"))
}

#[test]
fn two_urls_share_a_form_exactly_when_they_differ_only_in_what_is_ignored() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut urls = Vec::new();
    for _ in 0..600 {
        let chosen = [random.below(VALUES.len()), random.below(VALUES.len())];
        let durations = random.below(4);
        let url = decorated(&mut random, chosen, durations);
        urls.push((chosen, durations, url));
    }
    let forms: Vec<String> = urls.iter().map(|(_, _, url)| canonical(url)).collect();
    let mut same = 0;
    let mut different = 0;
    for (index, (chosen, durations, _)) in urls.iter().enumerate() {
        for (other_index, (other_chosen, other_durations, _)) in
            urls.iter().enumerate().skip(index + 1)
        {
            // The decoded values are what a form holds: equal values, equal forms.
            let same_values = VALUES[chosen[0]].0 == VALUES[other_chosen[0]].0
                && VALUES[chosen[1]].0 == VALUES[other_chosen[1]].0
                && durations == other_durations;
            let same_form = forms[index] == forms[other_index];
            assert_eq!(
                same_values, same_form,
                "{} and {}",
                urls[index].2, urls[other_index].2
            );
            if same_form {
                same += 1;
            } else {
                different += 1;
            }
        }
    }
    assert!(same > 300, "Only {same} pairs shared a form");
    assert!(different > 100_000, "Only {different} pairs differed");
}

#[test]
fn every_generated_form_starts_with_norwegian_and_is_made_of_escaped_text() {
    let mut random = Random(0x1234_5678_9abc_def1);
    for _ in 0..300 {
        let chosen = [random.below(VALUES.len()), random.below(VALUES.len())];
        let durations = random.below(4);
        let url = decorated(&mut random, chosen, durations);
        let form = canonical(&url);
        assert!(form.starts_with("norwegian:destinations="), "{form}");
        assert!(
            form.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b":=&-._~,%".contains(&byte)),
            "{form}"
        );
        // The three values are escaped, so the form holds exactly three `=` and two `&`.
        assert_eq!(form.matches('=').count(), 3, "{form}");
        assert_eq!(form.matches('&').count(), 2, "{form}");
    }
}

/// Every URL the reader refuses as not a search, from `src/search.rs`'s tests and the table's
/// refusals' kinds.
const NOT_SEARCHES: [&str; 30] = [
    "not a url",
    "",
    "http://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://www.celebritycruises.com/cruises?search=nights:7",
    "https://www.ncl.com:8443/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://user@www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://user:pass@www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://www.ncl.com/uk/en/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://www.ncl.com/vacations/?destinations=CARIBBEAN&dates=Jan-2028&durations=15",
    "https://www.ncl.com/vacations",
    "https://www.ncl.com/vacations?dates=Jan-2028&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028",
    "https://www.ncl.com/vacations?destinations=&dates=Jan-2028&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&destinations=ALASKA&dates=Jan-2028&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&dates=Feb-2028&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&durations=15",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&sort=a&sort=b",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&sort=",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&ships=GEM",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&utm=x",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=10-14",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=0",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&=x",
    "https://www.ncl.com/vacations?utm_source=x&gclid=y",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=1-5#results",
];

#[test]
fn every_url_the_request_refuses_is_refused_by_the_canonical_form_too() {
    for url in NOT_SEARCHES {
        assert!(
            search_request(url).is_err(),
            "`search_request` reads {url:?}"
        );
        let error = canonical_search(url).expect_err(url);
        let sentence = error.to_string();
        assert!(
            sentence.starts_with(char::is_uppercase),
            "{url:?}: {sentence}"
        );
        assert!(sentence.ends_with('.'), "{url:?}: {sentence}");
    }
}

#[test]
fn a_search_the_request_reads_has_a_canonical_form_in_every_spelling_it_accepts() {
    for url in [
        TERRY.to_owned(),
        with("CARIBBEAN", "Jan-2028", "15"),
        format!("{}&utm_source=x", with("CARIBBEAN", "Jan-2028", "15")),
        format!("{}&sort=duration_desc", with("CARIBBEAN", "Jan-2028", "15")),
        format!("{}#results", with("CARIBBEAN", "Jan-2028", "15")),
        with("anything at all", "not a month", "1-4,5-8"),
    ] {
        assert!(search_request(&url).is_ok(), "{url}");
        assert!(canonical_search(&url).is_ok(), "{url}");
    }
}

/// A generated URL: mostly a search, and about a third of the time with one or two flaws that
/// make it one the reader refuses, or with ignored extras.
fn generated_url(random: &mut Random) -> String {
    let mut scheme = "https";
    let mut host = "www.ncl.com";
    let mut path = "/vacations";
    let mut parameters = vec![
        format!(
            "destinations={}",
            random.pick(&["CARIBBEAN", "ALASKA,CARIBBEAN", "A%20B"])
        ),
        format!(
            "dates={}",
            random.pick(&["Jan-2028", "Jan-2028,Feb-2028", "x"])
        ),
        format!(
            "durations={}",
            random.pick(&["15", "15,9-14", "1-4,5-8", "9-14,15"])
        ),
    ];
    for _ in 0..random.below(3) {
        if random.below(3) != 0 {
            continue;
        }
        match random.below(14) {
            0 => scheme = random.pick(&["http", "ftp", "HTTPS"]),
            1 => host = random.pick(&["ncl.com", "www.ncl.com:8443", "www.celebritycruises.com"]),
            2 => host = random.pick(&["WWW.NCL.COM", "www.ncl.com:443", "user@www.ncl.com"]),
            3 => path = random.pick(&["/vacations/", "/VACATIONS", "/uk/vacations", ""]),
            4 => {
                parameters.remove(random.below(parameters.len()));
            }
            5 => {
                let at = random.below(parameters.len());
                let name = parameters[at].split('=').next().expect("A name").to_owned();
                parameters[at] = format!("{name}=");
            }
            6 => {
                let at = random.below(parameters.len());
                parameters.push(parameters[at].clone());
            }
            7 => parameters.push("sort=duration_desc".to_owned()),
            8 => parameters.push(random.pick(&["sort=a&sort=b", "sort="]).to_owned()),
            9 => parameters.push(
                random
                    .pick(&["ships=GEM", "utm=x", "page=2", "=x"])
                    .to_owned(),
            ),
            10 => parameters.push(
                random
                    .pick(&["utm_source=x", "GCLID=y", "fbclid"])
                    .to_owned(),
            ),
            11 => {
                let at = parameters.len() - 1;
                if parameters[at].starts_with("durations=") {
                    parameters[at] =
                        format!("durations={}", random.pick(&["10-14", "15,", "0", "1-5"]));
                }
            }
            12 => parameters.push("&".to_owned()),
            _ => {}
        }
    }
    for index in (1..parameters.len()).rev() {
        let other = random.below(index + 1);
        parameters.swap(index, other);
    }
    let fragment = random.pick(&["", "", "", "#results"]);
    format!("{scheme}://{host}{path}?{}{fragment}", parameters.join("&"))
}

#[test]
fn the_canonical_form_refuses_exactly_what_the_request_refuses() {
    let mut random = Random(0xdead_beef_cafe_f00d);
    let mut accepted = 0;
    let mut refused = 0;
    for _ in 0..4000 {
        let url = generated_url(&mut random);
        let request = search_request(&url);
        let form = canonical_search(&url);
        assert_eq!(
            request.is_ok(),
            form.is_ok(),
            "{url}: {request:?} and {form:?}"
        );
        if form.is_ok() {
            accepted += 1;
        } else {
            refused += 1;
        }
    }
    assert!(
        accepted > 200,
        "Only {accepted} generated URLs were searches"
    );
    assert!(refused > 200, "Only {refused} generated URLs were refused");
}

#[test]
fn an_accepted_generated_form_is_the_requests_own_filters() {
    let mut random = Random(0x0bad_cafe_0bad_cafe);
    let mut compared = 0;
    for _ in 0..4000 {
        let url = generated_url(&mut random);
        let (Ok(form), Ok(request)) = (canonical_search(&url), search_request(&url)) else {
            continue;
        };
        let uri = request.uri().to_string();
        let (_, query) = uri.split_once('?').expect("A query");
        let filters: Vec<&str> = query.split('&').take(3).collect();
        assert_eq!(form, format!("norwegian:{}", filters.join("&")), "{url}");
        compared += 1;
    }
    assert!(compared > 200, "Only {compared} URLs were compared");
}
