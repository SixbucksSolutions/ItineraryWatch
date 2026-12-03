//! The function's configuration, from its environment variables, each checked before any request
//! is answered. **No refusal holds a variable's value**: it names the variable and the rule.

use std::fmt;

/// The data table's name (`docs/history-table.md`), as the checker reads it.
pub const TABLE_VARIABLE: &str = "ITINERARYWATCH_TABLE";
/// Clerk's issuer, the Frontend API's URL, such as `https://clerk.example.com`: `https://` and a
/// host, with no path, port or trailing slash.
pub const ISSUER_VARIABLE: &str = "ITINERARYWATCH_CLERK_ISSUER";
/// Clerk's PEM public key, from its Dashboard's API keys page: `-----BEGIN PUBLIC KEY-----`.
pub const PUBLIC_KEY_VARIABLE: &str = "ITINERARYWATCH_CLERK_PUBLIC_KEY";
/// The authorized parties: a non-empty JSON list of the origins whose pages MAY call the API,
/// each `https://` and a host, such as `["https://api.example.com"]`.
pub const AUTHORIZED_PARTIES_VARIABLE: &str = "ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES";
/// Clerk's publishable key, which the demo page carries (D106): `pk_live_` or `pk_test_`, then
/// base64 characters.
pub const PUBLISHABLE_KEY_VARIABLE: &str = "ITINERARYWATCH_CLERK_PUBLISHABLE_KEY";
/// The checks queue's URL, the dispatcher's variable (`dispatcher_lambda::QUEUE_VARIABLE`): an
/// `https` SQS URL whose path ends in `.fifo`, to which a search no watch held before is sent
/// (E0.7-T03-S01, D104). **It holds the account id, a secret (D92), so it MUST NOT be logged or
/// answered.**
pub use dispatcher_lambda::QUEUE_VARIABLE;

/// The PEM labels a public key MAY carry: an SPKI key, as Clerk gives it, or a PKCS #1 one.
const PUBLIC_KEY_LABELS: [&str; 2] = [
    "-----BEGIN PUBLIC KEY-----",
    "-----BEGIN RSA PUBLIC KEY-----",
];

/// The function's configuration, checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// The data table's name.
    pub table: String,
    /// What a session token is verified against.
    pub token: TokenSettings,
    /// Clerk's publishable key, for the demo page.
    pub publishable_key: String,
    /// The checks queue's URL. **It MUST NOT be logged or answered** (D92).
    pub queue_url: String,
}

/// `Debug` hides the queue's URL, which holds the account id (D92).
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("table", &self.table)
            .field("token", &self.token)
            .field("publishable_key", &self.publishable_key)
            .field("queue_url", &"..")
            .finish()
    }
}

/// What a session token is verified against (D106). [`crate::Verifier::new`] checks it again,
/// so that settings made in code meet the same rules as the variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenSettings {
    /// The issuer the `iss` claim MUST equal exactly.
    pub issuer: String,
    /// Clerk's RSA public key, in PEM.
    pub public_key_pem: String,
    /// The origins one of which the `azp` claim MUST equal exactly.
    pub authorized_parties: Vec<String>,
}

/// Why the configuration is refused: a sentence that names the variable and the rule, and never
/// holds the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError(String);

impl ConfigError {
    /// The refusal of `variable`, for the reason `rule`, a phrase such as "is not set".
    pub(crate) fn new(variable: &str, rule: &str) -> Self {
        Self(format!("{variable} {rule}."))
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// The configuration, from the variables `lookup` gives, each checked.
///
/// # Errors
///
/// A [`ConfigError`] naming the first variable that is not set or breaks its rule (the
/// constants' rustdoc), and never its value.
pub fn config_from(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
    let read =
        |variable: &str| lookup(variable).ok_or_else(|| ConfigError::new(variable, "is not set"));
    let table = read(TABLE_VARIABLE)?;
    check_table(&table)?;
    let issuer = read(ISSUER_VARIABLE)?;
    let public_key_pem = read(PUBLIC_KEY_VARIABLE)?;
    let authorized_parties = parse_authorized_parties(&read(AUTHORIZED_PARTIES_VARIABLE)?)?;
    let publishable_key = read(PUBLISHABLE_KEY_VARIABLE)?;
    let queue_url = read(QUEUE_VARIABLE)?;
    let token = TokenSettings {
        issuer,
        public_key_pem,
        authorized_parties,
    };
    check_token_settings(&token)?;
    check_publishable_key(&publishable_key)?;
    if !dispatcher_lambda::is_fifo_queue_url(&queue_url) {
        return Err(ConfigError::new(
            QUEUE_VARIABLE,
            "is not an https URL of a FIFO queue, whose path ends in `.fifo`",
        ));
    }
    Ok(Config {
        table,
        token,
        publishable_key,
        queue_url,
    })
}

/// Refuses a table name `DynamoDB` does not allow: 3 to 255 letters, digits, `_`, `-` and `.`.
fn check_table(name: &str) -> Result<(), ConfigError> {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.');
    if (3..=255).contains(&name.len()) && name.bytes().all(allowed) {
        Ok(())
    } else {
        Err(ConfigError::new(
            TABLE_VARIABLE,
            "is not a DynamoDB table's name",
        ))
    }
}

/// Reads the authorized parties' JSON list; each origin is checked by [`check_token_settings`].
fn parse_authorized_parties(text: &str) -> Result<Vec<String>, ConfigError> {
    serde_json::from_str::<Vec<String>>(text)
        .map_err(|_| ConfigError::new(AUTHORIZED_PARTIES_VARIABLE, "is not a JSON list of strings"))
}

/// Refuses settings that break the variables' rules: the issuer and each authorized party
/// `https://` and a host, at least one party, and a PEM public key.
pub(crate) fn check_token_settings(settings: &TokenSettings) -> Result<(), ConfigError> {
    if !is_origin(&settings.issuer) {
        return Err(ConfigError::new(
            ISSUER_VARIABLE,
            "is not `https://` and a host in lowercase, with no path, port or trailing slash",
        ));
    }
    if settings.authorized_parties.is_empty() {
        return Err(ConfigError::new(
            AUTHORIZED_PARTIES_VARIABLE,
            "is an empty list: it needs at least one origin",
        ));
    }
    if !settings
        .authorized_parties
        .iter()
        .all(|party| is_origin(party))
    {
        return Err(ConfigError::new(
            AUTHORIZED_PARTIES_VARIABLE,
            "holds an origin that is not `https://` and a host in lowercase, with no path, port or \
             trailing slash",
        ));
    }
    let pem = settings.public_key_pem.trim_start();
    if !PUBLIC_KEY_LABELS.iter().any(|label| pem.starts_with(label)) {
        return Err(ConfigError::new(
            PUBLIC_KEY_VARIABLE,
            "is not a PEM public key: it does not start with `-----BEGIN PUBLIC KEY-----`",
        ));
    }
    Ok(())
}

/// Whether `text` is `https://` and a host of lowercase letters, digits, `-` and `.`, in labels
/// that are not empty and neither start nor end with `-`, with nothing after it.
///
/// **The rule also makes the text safe in the demo page's HTML and its Content-Security-Policy**:
/// it holds no quote, angle bracket, space, semicolon or comma.
fn is_origin(text: &str) -> bool {
    let Some(host) = text.strip_prefix("https://") else {
        return false;
    };
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

/// Refuses a publishable key that is not `pk_live_` or `pk_test_` then base64 characters. **The
/// rule makes it safe in the demo page's HTML**, which carries it in an attribute.
pub(crate) fn check_publishable_key(key: &str) -> Result<(), ConfigError> {
    let rest = key
        .strip_prefix("pk_live_")
        .or_else(|| key.strip_prefix("pk_test_"));
    let base64 = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=');
    match rest {
        Some(rest) if !rest.is_empty() && rest.len() <= 512 && rest.bytes().all(base64) => Ok(()),
        _ => Err(ConfigError::new(
            PUBLISHABLE_KEY_VARIABLE,
            "is not `pk_live_` or `pk_test_` followed by base64 characters",
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A queue's URL in the stack's shape, with no real account id.
    const QUEUE_URL: &str =
        "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo";

    /// A key's shape only: config parsing checks the label, and `Verifier::new` the key itself.
    const PEM: &str = "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n";

    fn variables() -> HashMap<&'static str, String> {
        HashMap::from([
            (TABLE_VARIABLE, "itinerarywatch-data".to_owned()),
            (ISSUER_VARIABLE, "https://clerk.example.com".to_owned()),
            (PUBLIC_KEY_VARIABLE, PEM.to_owned()),
            (
                AUTHORIZED_PARTIES_VARIABLE,
                r#"["https://api.example.com", "https://example.com"]"#.to_owned(),
            ),
            (
                PUBLISHABLE_KEY_VARIABLE,
                "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k".to_owned(),
            ),
            (QUEUE_VARIABLE, QUEUE_URL.to_owned()),
        ])
    }

    fn config_of(variables: &HashMap<&'static str, String>) -> Result<Config, ConfigError> {
        config_from(|name| variables.get(name).cloned())
    }

    #[test]
    fn a_whole_configuration_is_read() {
        let config = config_of(&variables()).expect("A configuration");
        assert_eq!(config.table, "itinerarywatch-data");
        assert_eq!(config.token.issuer, "https://clerk.example.com");
        assert_eq!(config.token.public_key_pem, PEM);
        assert_eq!(
            config.token.authorized_parties,
            ["https://api.example.com", "https://example.com"]
        );
        assert_eq!(config.publishable_key, "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k");
        assert_eq!(config.queue_url, QUEUE_URL);
        assert!(!format!("{config:?}").contains("example-account"));
    }

    #[test]
    fn each_missing_variable_is_named() {
        for name in [
            TABLE_VARIABLE,
            ISSUER_VARIABLE,
            PUBLIC_KEY_VARIABLE,
            AUTHORIZED_PARTIES_VARIABLE,
            PUBLISHABLE_KEY_VARIABLE,
            QUEUE_VARIABLE,
        ] {
            let mut all = variables();
            all.remove(name);
            let error = config_of(&all).expect_err("Refused");
            assert_eq!(error.to_string(), format!("{name} is not set."));
        }
    }

    /// Refuses `value` for `name`, and checks the sentence names the variable and not the value.
    fn refused(name: &'static str, value: &str) {
        let mut all = variables();
        all.insert(name, value.to_owned());
        let error = config_of(&all).expect_err(value);
        let text = error.to_string();
        assert!(text.starts_with(name), "{text}");
        assert!(text.starts_with(char::is_uppercase), "{text}");
        // A short value MAY be a word of the rule itself, such as `https://`.
        if value.len() > 8 {
            assert!(!text.contains(value), "{text}");
        }
    }

    #[test]
    fn an_issuer_that_is_not_https_and_a_host_is_refused() {
        for value in [
            "",
            "clerk.example.com",
            "http://clerk.example.com",
            "https://",
            "https://clerk.example.com/",
            "https://clerk.example.com/path",
            "https://clerk.example.com:443",
            "https://Clerk.example.com",
            "https://clerk..example.com",
            "https://.example.com",
            "https://-clerk.example.com",
            "https://clerk.example.com\"",
            "https://clerk.example.com 'unsafe-inline'",
            "https://clerk.example.com;",
            "https://clerk.example.com?x",
        ] {
            refused(ISSUER_VARIABLE, value);
        }
    }

    #[test]
    fn the_authorized_parties_must_be_a_non_empty_list_of_origins() {
        for value in [
            "",
            "https://api.example.com",
            r#""https://api.example.com""#,
            "[]",
            "[1]",
            r#"["https://api.example.com", null]"#,
            r#"["https://api.example.com/"]"#,
            r#"["http://api.example.com"]"#,
            r#"["https://api.example.com", "*"]"#,
            r#"{"origin": "https://api.example.com"}"#,
        ] {
            refused(AUTHORIZED_PARTIES_VARIABLE, value);
        }
        let mut one = variables();
        one.insert(
            AUTHORIZED_PARTIES_VARIABLE,
            r#"["https://api.example.com"]"#.to_owned(),
        );
        assert_eq!(
            config_of(&one)
                .expect("One origin")
                .token
                .authorized_parties,
            ["https://api.example.com"]
        );
    }

    #[test]
    fn a_public_key_must_be_pem() {
        for value in [
            "",
            "AAAA",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
            "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----\n",
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n",
        ] {
            refused(PUBLIC_KEY_VARIABLE, value);
        }
    }

    #[test]
    fn a_publishable_key_is_checked_for_its_shape() {
        for value in [
            "",
            "pk_live_",
            "sk_live_abc",
            "sk_test_abc",
            "pk_prod_abc",
            "pk_live_abc\"",
            "pk_live_abc def",
            "pk_live_<script>",
            "pk_live_abc&amp;",
        ] {
            refused(PUBLISHABLE_KEY_VARIABLE, value);
        }
        for value in ["pk_live_abc+/=", "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k"] {
            assert_eq!(check_publishable_key(value), Ok(()), "{value}");
        }
    }

    #[test]
    fn a_queue_url_must_be_an_https_fifo_queue() {
        for value in [
            "",
            "itinerarywatch-checks.fifo",
            "http://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo",
            "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks",
            "https:///itinerarywatch-checks.fifo",
        ] {
            refused(QUEUE_VARIABLE, value);
        }
    }

    #[test]
    fn a_table_name_is_checked_as_the_checker_does() {
        for value in ["", "ab", "a table", "a/b", &"a".repeat(256)] {
            refused(TABLE_VARIABLE, value);
        }
    }
}
