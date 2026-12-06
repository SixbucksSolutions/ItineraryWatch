//! The web app's origin, read from the function's environment (E0.8-T01-S03).

use summary::WebOrigin;

use crate::Refused;

/// The environment variable that holds the web app's `https` origin, such as
/// `https://example.com`. **Unset or empty, a summary carries no sailing links**; set, it MUST be
/// an `https` origin (`summary::WebOrigin::parse`). **It MUST NOT be logged** beyond its name.
pub const WEB_ORIGIN_VARIABLE: &str = "ITINERARYWATCH_WEB_ORIGIN";

/// The web origin in `text`, the value of [`WEB_ORIGIN_VARIABLE`]: `None` where it is unset or
/// empty, so that no summary carries sailing links.
///
/// # Errors
///
/// [`Refused::Malformed`] when it is set and is not an `https` origin: a scheme other than
/// `https`, userinfo, a path other than one trailing `/`, a query, a fragment, or a host or port
/// that is not one. **The refusal names the variable and never holds its value.**
pub fn web_origin_from(text: Option<String>) -> Result<Option<WebOrigin>, Refused> {
    let Some(text) = text.filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    WebOrigin::parse(&text)
        .map(Some)
        .map_err(|error| Refused::Malformed {
            variable: WEB_ORIGIN_VARIABLE,
            why: format!("It is not an https origin: {error}."),
        })
}

#[cfg(test)]
mod tests {
    use super::{WEB_ORIGIN_VARIABLE, web_origin_from};
    use crate::Refused;

    fn read(text: &str) -> Result<Option<String>, Refused> {
        web_origin_from(Some(text.to_owned())).map(|origin| origin.map(|o| o.as_str().to_owned()))
    }

    #[test]
    fn unset_or_empty_is_no_origin() {
        assert_eq!(web_origin_from(None), Ok(None));
        assert_eq!(web_origin_from(Some(String::new())), Ok(None));
    }

    #[test]
    fn an_https_origin_is_read_and_a_trailing_slash_dropped() {
        assert_eq!(
            read("https://example.com"),
            Ok(Some("https://example.com".to_owned()))
        );
        assert_eq!(
            read("https://example.com/"),
            Ok(Some("https://example.com".to_owned()))
        );
        assert_eq!(
            read("https://example.com:8443/"),
            Ok(Some("https://example.com:8443".to_owned()))
        );
    }

    #[test]
    fn anything_else_is_refused_naming_the_variable_and_never_its_value() {
        for text in [
            "http://example.com",
            "https://example.com/app",
            "https://example.com/?x=1",
            "https://example.com?x=1",
            "https://example.com#zz-top",
            "https://zz-user@example.com",
            "https://example.com//",
            "example.com",
            " ",
            "https://",
        ] {
            let refused = read(text).expect_err("Refused");
            assert!(
                matches!(&refused, Refused::Malformed { variable, .. }
                    if *variable == WEB_ORIGIN_VARIABLE),
                "{text}"
            );
            let sentence = refused.to_string();
            assert!(sentence.contains(WEB_ORIGIN_VARIABLE), "{sentence}");
            for held in ["example.com", "zz-user", "zz-top", "x=1", "/app"] {
                assert!(!sentence.contains(held), "{text}: {sentence}");
            }
        }
    }
}
