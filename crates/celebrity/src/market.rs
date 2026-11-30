//! The market the adapter and the one-request reader state in their requests and check in the
//! response (D9, D33), in one place.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A read MUST be of the US market in US dollars (D33, the epic's rules). The search URL's
//!   `country=USA&currency=USD` names it, and its absence means it.
//! - **The adapter's statement** is [`HEADERS`]: `Country: USA`, `Currency: USD`, `Language: en`
//!   and `Office: MIA`, beside `Brand: C`, as Celebrity's own search page builds its `/graph`
//!   requests' headers, which `/graph` accepted (`docs/research/celebrity-days.md`, D33, D50).
//!   **The adapter MUST NOT send the `currency` variable**, which the site's own query does not
//!   declare. Whether Celebrity reads the headers is not known, so **they MUST NOT be relied on
//!   either**: the check below is what makes a read trustworthy.
//! - **The one-request reader's statement.** Terry's working request (D24, relayed on 2026-11-29)
//!   carried `"currency": "USD"` in the GraphQL `variables`, beside `filters` and `pagination`, so
//!   the reader's request MUST carry [`VARIABLE`] there. **Open:** whether `cruiseSearch`, or the
//!   operation, declares a matching variable or argument is not known, so the query does not
//!   declare it, and it is sent as Terry's request sent it. A GraphQL server passes a variable the operation does
//!   not declare to no field (inferred, from the GraphQL specification), so it can have an effect
//!   only if Celebrity reads the request's variables outside GraphQL. **The statement MUST NOT be
//!   relied on**: the check below is what makes a read trustworthy. The reader keeps this
//!   statement, and sends no market header; the probe no longer uses it, and has run the adapter
//!   since E0.3-T03-S01.
//! - **The check.** Each sailing has `stateroomClassPricing { price { currency { code } }
//!   stateroomClass { id } }` (D24, Terry, 2026-11-29). The query MUST ask for those fields
//!   ([`SAILING_FIELDS`]) and no price value. A read MUST fail with `other_market` unless every
//!   currency code on every sailing read is [`CURRENCY`]. Celebrity answered those fields, all in
//!   `USD`, on 2026-11-29 (`docs/research/celebrity-market.md`).
//! - **A sailing that states no currency** (no pricing, or no entry with a currency code) is a
//!   sailing whose market is not stated, so the read MUST fail with `other_market` for it, as D33
//!   says of a market not stated where the reader checks it. An entry whose `price` is null, such
//!   as a class with no fare, states nothing and is passed over, provided another entry of the
//!   same sailing states the currency.
//! - **The country is not checked:** the response is not known to state one, so the report's
//!   `market.country` is null, and its `market.currency` is the currency the sailings state.

use serde_json::Value;

/// The currency every sailing read MUST be priced in.
pub(crate) const CURRENCY: &str = "USD";

/// The entry the request's GraphQL `variables` carry to state the market, beside `filters` and
/// `pagination`: Terry's working request's (D24). **Open:** whether Celebrity reads it.
pub(crate) const VARIABLE: (&str, &str) = ("currency", "USD");

/// The headers the adapter's requests carry to state the market, beside `Brand: C`: Celebrity's
/// own search page's names and its values for the US market (`docs/research/celebrity-days.md`).
pub(crate) const HEADERS: [(&str, &str); 4] = [
    ("Country", "USA"),
    ("Currency", CURRENCY),
    ("Language", "en"),
    ("Office", "MIA"),
];

/// The fields of each sailing the query asks for to check its market: the currency of each
/// stateroom class's price, and no price value (D24).
pub(crate) const SAILING_FIELDS: &str =
    "stateroomClassPricing { price { currency { code } } stateroomClass { id } }";

/// The currency codes one sailing's pricing states, in their order, with repeats.
///
/// # Errors
///
/// A sentence when the pricing is there but not in the shape asked for.
pub(crate) fn sailing_currencies(sailing: &Value) -> Result<Vec<String>, String> {
    let pricing = match sailing.get("stateroomClassPricing") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(pricing)) => pricing,
        Some(_) => return Err("A sailing's `stateroomClassPricing` is not a list.".to_owned()),
    };
    let mut codes = Vec::new();
    for entry in pricing {
        match entry.pointer("/price/currency/code") {
            Some(Value::String(code)) => codes.push(code.clone()),
            None | Some(Value::Null) => {}
            Some(_) => {
                return Err("A sailing's price currency code is not a string.".to_owned());
            }
        }
    }
    Ok(codes)
}

/// What the sailings read say of their market.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    /// Every sailing states a currency, and every currency stated is [`CURRENCY`].
    Usd,
    /// This many sailings state no currency, and none states another.
    NotStated(usize),
    /// Some sailing states another currency: the distinct codes stated, in their order.
    Other(Vec<String>),
}

/// Checks the currencies of every sailing read, one list per sailing.
pub(crate) fn check<'a>(sailings: impl IntoIterator<Item = &'a [String]>) -> Check {
    let mut not_stated = 0;
    let mut stated: Vec<String> = Vec::new();
    for codes in sailings {
        if codes.is_empty() {
            not_stated += 1;
        }
        for code in codes {
            if !stated.contains(code) {
                stated.push(code.clone());
            }
        }
    }
    if stated.iter().any(|code| code != CURRENCY) {
        Check::Other(stated)
    } else if not_stated > 0 {
        Check::NotStated(not_stated)
    } else {
        Check::Usd
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Check, check, sailing_currencies};

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|code| (*code).to_owned()).collect()
    }

    #[test]
    fn currencies_are_read_from_each_class() {
        let sailing = json!({"startDate": "2028-01-17", "stateroomClassPricing": [
            {"price": {"currency": {"code": "USD"}}, "stateroomClass": {"id": "INTERIOR"}},
            {"price": null, "stateroomClass": {"id": "SUITE"}},
            {"price": {"currency": {"code": "USD"}}, "stateroomClass": {"id": "BALCONY"}}
        ]});
        assert_eq!(sailing_currencies(&sailing), Ok(codes(&["USD", "USD"])));
        assert_eq!(
            sailing_currencies(&json!({"startDate": "2028-01-17"})),
            Ok(Vec::new())
        );
        assert!(sailing_currencies(&json!({"stateroomClassPricing": {}})).is_err());
    }

    #[test]
    fn every_sailing_must_be_in_dollars() {
        let usd = codes(&["USD"]);
        let gbp = codes(&["GBP", "USD"]);
        let none = Vec::new();
        assert_eq!(check([usd.as_slice(), usd.as_slice()]), Check::Usd);
        assert_eq!(
            check([usd.as_slice(), none.as_slice()]),
            Check::NotStated(1)
        );
        assert_eq!(
            check([usd.as_slice(), gbp.as_slice(), none.as_slice()]),
            Check::Other(codes(&["USD", "GBP"]))
        );
    }
}
