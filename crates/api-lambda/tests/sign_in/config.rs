//! What `config_from` reads from the environment's six variables, and refuses: a missing one,
//! and a list of origins that is not a JSON list of texts.

use api_lambda::{
    AUTHORIZED_PARTIES_VARIABLE, ISSUER_VARIABLE, PUBLIC_KEY_VARIABLE, PUBLISHABLE_KEY_VARIABLE,
    QUEUE_VARIABLE, TABLE_VARIABLE, config_from,
};

use crate::common::{ISSUER, ORIGIN, PUBLISHABLE_KEY, key};

const VARIABLES: [&str; 6] = [
    TABLE_VARIABLE,
    ISSUER_VARIABLE,
    PUBLIC_KEY_VARIABLE,
    AUTHORIZED_PARTIES_VARIABLE,
    PUBLISHABLE_KEY_VARIABLE,
    QUEUE_VARIABLE,
];

fn value_of(name: &str, origins: &str) -> Option<String> {
    match name {
        TABLE_VARIABLE => Some("itinerarywatch-test".to_owned()),
        ISSUER_VARIABLE => Some(ISSUER.to_owned()),
        PUBLIC_KEY_VARIABLE => Some(key().public_pem.clone()),
        AUTHORIZED_PARTIES_VARIABLE => Some(origins.to_owned()),
        PUBLISHABLE_KEY_VARIABLE => Some(PUBLISHABLE_KEY.to_owned()),
        QUEUE_VARIABLE => Some(
            "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo"
                .to_owned(),
        ),
        _ => None,
    }
}

#[test]
fn the_six_variables_make_the_configuration() {
    let origins = format!("[\"{ORIGIN}\"]");
    let config = config_from(|name| value_of(name, &origins)).expect("The variables are good");
    assert_eq!(config.table, "itinerarywatch-test");
    assert_eq!(config.token.issuer, ISSUER);
    assert_eq!(config.token.public_key_pem, key().public_pem);
    assert_eq!(config.token.authorized_parties, [ORIGIN]);
    assert_eq!(config.publishable_key, PUBLISHABLE_KEY);
}

#[test]
fn a_list_of_two_origins_gives_both() {
    let origins = r#"["https://api.example.com", "https://www.example.com"]"#;
    let config = config_from(|name| value_of(name, origins)).expect("The variables are good");
    assert_eq!(
        config.token.authorized_parties,
        ["https://api.example.com", "https://www.example.com"]
    );
}

#[test]
fn each_missing_variable_is_refused() {
    for missing in VARIABLES {
        let result = config_from(|name| {
            if name == missing {
                None
            } else {
                value_of(name, r#"["https://api.example.com"]"#)
            }
        });
        assert!(result.is_err(), "{missing} is required");
    }
}

#[test]
fn origins_that_are_not_a_json_list_are_refused() {
    for origins in [
        "https://api.example.com",
        r#"{"origin": "https://api.example.com"}"#,
        "[1, 2]",
        "[",
    ] {
        assert!(
            config_from(|name| value_of(name, origins)).is_err(),
            "{origins} is not a list of origins"
        );
    }
}

#[test]
fn a_configuration_error_does_not_repeat_the_public_key() {
    let Err(error) = config_from(|name| {
        if name == ISSUER_VARIABLE {
            None
        } else {
            value_of(name, r#"["https://api.example.com"]"#)
        }
    }) else {
        panic!("A missing issuer was accepted");
    };
    assert!(!error.to_string().contains("BEGIN PUBLIC KEY"));
}
