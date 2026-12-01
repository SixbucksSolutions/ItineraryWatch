//! The real [`Mailer`]: SES v2's `SendEmail`, plain text only, through the AWS SDK for Rust.

use aws_sdk_sesv2::Client;
use aws_sdk_sesv2::config::retry::RetryConfig;
use aws_sdk_sesv2::config::timeout::TimeoutConfig;
use aws_sdk_sesv2::config::{BehaviorVersion, Credentials, Region};
use aws_sdk_sesv2::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_sesv2::types::{Body, Content, Destination, EmailContent, Message};
use checker_lambda::{
    DYNAMODB_ATTEMPT_TIMEOUT, DYNAMODB_CALL_TIMEOUT, DYNAMODB_CONNECT_TIMEOUT,
    DYNAMODB_MAX_ATTEMPTS,
};
use watch::EmailAddress;

use crate::{Mailer, Refused};

/// The environment variables Lambda sets for the function's region and its role's credentials,
/// the ones `checker_lambda::dynamodb_config` reads.
const REGION_VARIABLE: &str = "AWS_REGION";
const ACCESS_KEY_VARIABLE: &str = "AWS_ACCESS_KEY_ID";
const SECRET_KEY_VARIABLE: &str = "AWS_SECRET_ACCESS_KEY";
const SESSION_TOKEN_VARIABLE: &str = "AWS_SESSION_TOKEN";

/// Every email's character set, for its subject and its text.
const CHARSET: &str = "UTF-8";

/// The SES v2 client's configuration, from Lambda's variables through `lookup`, exactly as
/// `checker_lambda::dynamodb_config` reads them: the region Lambda gives (`AWS_REGION`) and the
/// function's role's credentials, read once for this invocation. **Every call is bounded by the
/// checker's constants**: a connection within `DYNAMODB_CONNECT_TIMEOUT`, an attempt within
/// `DYNAMODB_ATTEMPT_TIMEOUT`, a call within `DYNAMODB_CALL_TIMEOUT`, and at most
/// `DYNAMODB_MAX_ATTEMPTS` attempts, the SDK's standard retry.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set. A value is never put in an error.
pub fn ses_config(
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<aws_sdk_sesv2::Config, Refused> {
    let region = lookup(REGION_VARIABLE).ok_or(Refused::Missing(REGION_VARIABLE))?;
    let access_key = lookup(ACCESS_KEY_VARIABLE).ok_or(Refused::Missing(ACCESS_KEY_VARIABLE))?;
    let secret_key = lookup(SECRET_KEY_VARIABLE).ok_or(Refused::Missing(SECRET_KEY_VARIABLE))?;
    let credentials = Credentials::new(
        access_key,
        secret_key,
        lookup(SESSION_TOKEN_VARIABLE),
        None,
        "lambda-environment",
    );
    Ok(aws_sdk_sesv2::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(region))
        .credentials_provider(credentials)
        .timeout_config(
            TimeoutConfig::builder()
                .connect_timeout(DYNAMODB_CONNECT_TIMEOUT)
                .operation_attempt_timeout(DYNAMODB_ATTEMPT_TIMEOUT)
                .operation_timeout(DYNAMODB_CALL_TIMEOUT)
                .build(),
        )
        .retry_config(RetryConfig::standard().with_max_attempts(DYNAMODB_MAX_ATTEMPTS))
        .build())
}

/// The sender in `text`, the value of [`SENDER_VARIABLE`](crate::SENDER_VARIABLE), checked as an
/// [`EmailAddress`].
///
/// # Errors
///
/// [`Refused::Missing`] when it is not set, and [`Refused::Malformed`] when it is not an address;
/// **neither holds the value**.
pub fn sender_from(text: Option<String>) -> Result<EmailAddress, Refused> {
    let text = text.ok_or(Refused::Missing(crate::SENDER_VARIABLE))?;
    EmailAddress::new(text).map_err(|_| Refused::Malformed {
        variable: crate::SENDER_VARIABLE,
        why: "It is not an email address.".to_owned(),
    })
}

/// The [`Mailer`] that sends through SES v2's `SendEmail`: one plain-text email (`Simple` content,
/// a `Text` body, both UTF-8) to one address, from the sender.
///
/// **The sender and every address are read only to make the request**, and no error this type
/// gives holds the request: a refusal by SES is its error code and message, and any other failure
/// a sentence of its own (`SesMailer::send`'s rustdoc).
///
/// Like `store::DynamoStore`, it runs the SDK's future on `runtime`, so **[`Mailer::send`] MUST be
/// called from outside that runtime's async context**, such as from `spawn_blocking`, and the
/// runtime MUST be a multi-thread one with its I/O and time drivers enabled.
pub struct SesMailer {
    client: Client,
    sender: EmailAddress,
    runtime: tokio::runtime::Handle,
}

impl SesMailer {
    /// The mailer through `client`, from `sender`, on `runtime`.
    #[must_use]
    pub const fn new(
        client: Client,
        sender: EmailAddress,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            client,
            sender,
            runtime,
        }
    }
}

impl Mailer for SesMailer {
    /// Sends one email. `Err` is SES's error code and message where SES refused it, or a sentence
    /// naming the kind of failure where no answer came, **with every run of 12 digits, an
    /// account id's length, hidden**; the notifier hides each `@` word of it before it is stored
    /// or answered.
    fn send(&mut self, to: &EmailAddress, subject: &str, text: &str) -> Result<(), String> {
        let content = |data: &str| {
            Content::builder()
                .data(data)
                .charset(CHARSET)
                .build()
                .map_err(|_| "The email could not be built".to_owned())
        };
        let message = Message::builder()
            .subject(content(subject)?)
            .body(Body::builder().text(content(text)?).build())
            .build();
        let request = self
            .client
            .send_email()
            .from_email_address(self.sender.expose())
            .destination(Destination::builder().to_addresses(to.expose()).build())
            .content(EmailContent::builder().simple(message).build())
            .send();
        self.runtime
            .block_on(request)
            .map(drop)
            .map_err(|error| store::hide_account_ids(&error_text(&error)))
    }
}

/// SES's failure as text that holds no part of the request: the service's code and message, or
/// the kind of failure where SES gave no answer.
fn error_text<E, R>(error: &SdkError<E, R>) -> String
where
    E: ProvideErrorMetadata,
{
    match error {
        SdkError::ServiceError(service) => {
            let error = service.err();
            match (error.code(), error.message()) {
                (Some(code), Some(message)) => format!("SES refused the email: {code}: {message}"),
                (Some(code), None) => format!("SES refused the email: {code}"),
                (None, Some(message)) => format!("SES refused the email: {message}"),
                (None, None) => "SES refused the email, and said no more".to_owned(),
            }
        }
        SdkError::TimeoutError(_) => "The call to SES timed out".to_owned(),
        SdkError::DispatchFailure(_) => "The call to SES could not be sent".to_owned(),
        SdkError::ResponseError(_) => "SES's answer could not be read".to_owned(),
        SdkError::ConstructionFailure(_) => "The call to SES could not be built".to_owned(),
        _ => "The call to SES failed".to_owned(),
    }
}

#[cfg(test)]
mod ses_tests {
    use std::time::Duration;

    use super::{SesMailer, sender_from, ses_config};
    use crate::{Mailer, Refused};

    fn lambda_variables(name: &str) -> Option<String> {
        match name {
            "AWS_REGION" => Some("eu-central-1".to_owned()),
            "AWS_ACCESS_KEY_ID" => Some("AKIDEXAMPLE".to_owned()),
            "AWS_SECRET_ACCESS_KEY" => Some("not-a-real-secret".to_owned()),
            _ => None,
        }
    }

    #[test]
    fn the_sender_is_checked_and_never_named_in_a_refusal() {
        assert_eq!(
            sender_from(None),
            Err(Refused::Missing("ITINERARYWATCH_SENDER"))
        );
        let refused = sender_from(Some("no address here".to_owned())).expect_err("Refused");
        assert!(
            !refused.to_string().contains("no address here"),
            "{refused}"
        );
        let sender = sender_from(Some("summaries@example.com".to_owned())).expect("An address");
        assert_eq!(sender.expose(), "summaries@example.com");
    }

    #[test]
    fn the_client_is_bounded_by_the_checkers_constants_and_needs_lambdas_variables() {
        let config = ses_config(lambda_variables).expect("A configuration");
        let timeouts = config.timeout_config().expect("Timeouts");
        assert_eq!(timeouts.connect_timeout(), Some(Duration::from_secs(3)));
        assert_eq!(
            timeouts.operation_attempt_timeout(),
            Some(Duration::from_secs(5))
        );
        assert_eq!(timeouts.operation_timeout(), Some(Duration::from_secs(15)));
        assert_eq!(
            config
                .retry_config()
                .map(aws_sdk_sesv2::config::retry::RetryConfig::max_attempts),
            Some(3)
        );
        assert_eq!(
            config.region().map(ToString::to_string),
            Some("eu-central-1".to_owned())
        );
        for missing in ["AWS_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"] {
            let refused = ses_config(|name| {
                if name == missing {
                    None
                } else {
                    lambda_variables(name)
                }
            })
            .map(drop)
            .expect_err("Refused");
            assert_eq!(refused, Refused::Missing(missing));
        }
    }

    #[test]
    fn a_send_that_cannot_reach_ses_fails_with_a_sentence_that_holds_no_address() {
        // An endpoint nothing listens on, so that the call fails at once and reaches no AWS.
        let config = ses_config(lambda_variables)
            .expect("A configuration")
            .to_builder()
            .endpoint_url("http://127.0.0.1:9")
            .build();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("A runtime");
        let sender = sender_from(Some("summaries@example.com".to_owned())).expect("An address");
        let mut mailer = SesMailer::new(
            aws_sdk_sesv2::Client::from_conf(config),
            sender,
            runtime.handle().clone(),
        );
        let to = watch::EmailAddress::new("someone@example.com").expect("An address");
        let error = mailer
            .send(&to, "Subject", "Text")
            .expect_err("Nothing listens there");
        assert_eq!(error, "The call to SES could not be sent");
    }
}
