//! The notifier Lambda function (E0.6-T02-S01), for the `provided.al2023` runtime on arm64.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each invocation MUST run what its payload, exactly `{}` or `{"rehearsal": n}`, asks for**,
//!   and return [`notifier_lambda::NotifierResponse`]. **The configuration (the data
//!   table and the sender), the payload and Lambda's region and credentials are
//!   checked before anything is read or sent**, and any of them missing or malformed refuses the
//!   invocation ([`notifier_lambda::Refused`]).
//! - **The run MUST be inside `tokio::task::spawn_blocking`** (D50): `store::DynamoStore` and
//!   [`notifier_lambda::SesMailer`] run the SDKs' futures on the runtime's handle, and MUST be
//!   called from outside its async context. Every `DynamoDB` and SES call is bounded by the
//!   checker's constants (`checker_lambda::dynamodb_config`, [`notifier_lambda::ses_config`]).
//! - **The users are the data table's** (`store::DynamoStore` as `account::AccountStore`), read
//!   with `GetItem` only, for an owned watch (E0.7-T03-S02, D104) and for each admin, **and so are
//!   the admins**, read with one `Query` on `ADMINS` (E0.9-T02-S02, D147 3), whichever table the
//!   run's claims are in, a rehearsal's too. **The owner's item, `OWNER`, `META`, is no longer
//!   read.** **So are the sailings' ids** each link names (E0.8-T06-S01, D141, D143),
//!   read with `GetItem` only, and only with a web origin, in a rehearsal too.
//! - **The settings are read once a run, from the data table, with one `Query`** (E0.9-T02-S03,
//!   D152), in a day's run; **a rehearsal uses the defaults.** A search with no check whose line
//!   is paused is noted in its watch's summary as not checked because the line is paused. **When
//!   the settings cannot be read, the run logs a warning that holds no content**, and decides and
//!   sends the users' summaries as it always has.
//! - **A summary sailing with no id is logged as a warning, by its watch and a count**, never by
//!   its line, ship or date (D141, 4).
//! - **A log line MUST NOT hold an email address, an email's body, a failure's detail, an error's
//!   sentence, a subject, a secret or the payload**: it names a watch by its position and id and
//!   gives its outcome and its counts of sends, and a search by its index and id with its decision,
//!   state, reason and alert kind, and the admins' emails by their outcome, counts of alerts,
//!   admins and skipped entries, and **the position of each admin whose send failed** (D153). The
//!   sentences are in the answer only, with their `@` words hidden.
//! - **A run that holds the admins' alert warns**: with no admin, with the settings unreadable, or
//!   with the admins unreadable, as does one in which any admin's send failed.

use checker::{Clock, SystemClock};
use checker_lambda::{dynamodb_config, table_config, utc_day};
use lambda_runtime::{Error, LambdaEvent, service_fn, tracing};
use notifier_lambda::{
    AdminsOutcome, Mode, NotifierResponse, Refused, Run, SENDER_VARIABLE, SesMailer,
    WEB_ORIGIN_VARIABLE, WatchOutcome, days_run, mode, notify, rehearsal_searches, sender_from,
    ses_config, web_origin_from,
};
use rehearsal_lambda::REHEARSAL_TABLE;
use serde_json::Value;
use store::{DynamoStore, Settings, SettingsStore};

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing::init_default_subscriber();
    lambda_runtime::run(service_fn(handle)).await
}

/// One environment variable's value, if it is set and is Unicode.
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Handles one invocation: the configuration, the payload and the clients are checked first.
async fn handle(event: LambdaEvent<Value>) -> Result<NotifierResponse, Error> {
    let refused = |refusal: Refused| {
        tracing::error!("{refusal}");
        Error::from(refusal)
    };
    let table = table_config(variable)
        .map_err(Refused::from)
        .map_err(refused)?;
    let mode = mode(&event.payload).map_err(refused)?;
    let sender = sender_from(variable(SENDER_VARIABLE)).map_err(refused)?;
    let web_origin = web_origin_from(variable(WEB_ORIGIN_VARIABLE)).map_err(refused)?;
    let dynamodb = aws_sdk_dynamodb::Client::from_conf(
        dynamodb_config(variable)
            .map_err(Refused::from)
            .map_err(refused)?,
    );
    let ses = aws_sdk_sesv2::Client::from_conf(ses_config(variable).map_err(refused)?);
    let now = SystemClock.now();
    let runtime = tokio::runtime::Handle::current();
    // The table the run's history, claims and alert states are kept in: the data table, or the
    // rehearsal's. The admins, the users and the day's watches are always the data table's.
    let run_table = match mode {
        Mode::Day => table.clone(),
        Mode::Rehearsal(_) => REHEARSAL_TABLE.to_owned(),
    };
    let data = DynamoStore::new(dynamodb.clone(), table, runtime.clone());
    // The day's run reads its searches from the data table's watches inside the blocking task;
    // a rehearsal's are fixed in code.
    let (day, rehearsal) = match mode {
        Mode::Day => (utc_day(now).ok_or(Refused::Clock).map_err(refused)?, None),
        Mode::Rehearsal(step) => {
            let searches = rehearsal_searches()
                .map_err(|why| Refused::Malformed {
                    variable: "the rehearsal's searches",
                    why,
                })
                .map_err(refused)?;
            (step.day(), Some(searches))
        }
    };
    let history = DynamoStore::new(dynamodb.clone(), run_table.clone(), runtime.clone());
    let mut store = DynamoStore::new(dynamodb, run_table, runtime.clone());
    let mut mailer = SesMailer::new(ses, sender, runtime);
    let response = tokio::task::spawn_blocking(move || {
        let mut run = match rehearsal {
            Some(searches) => Run {
                day,
                mode,
                searches,
                now,
                web_origin: None,
            },
            None => days_run(&data, day, now)?,
        };
        run.web_origin = web_origin;
        // The instance's settings, once a run (E0.9-T02-S03, D152): a rehearsal uses the defaults.
        // The error is a fixed sentence, since the store's text MAY hold the item.
        let settings = match mode {
            Mode::Day => data
                .settings()
                .map_err(|_| "The settings could not be read".to_owned()),
            Mode::Rehearsal(_) => Ok(Settings::default()),
        };
        if let Err(why) = &settings {
            // A warning with no content: the users' summaries are still decided, a search with no
            // check noted as having none, and the admins' alert is held (E0.9-T02-S02, D152).
            tracing::warn!(
                "{why}, so no search is noted as paused in a summary and the admins' alert is held"
            );
        }
        // The data table's users and admins, as `api-lambda` reads them: an owned watch's one
        // `GetItem` each, none for a v0.6 watch (D104, D110), and the admins' `Query` and one
        // `GetItem` an admin (E0.9-T02-S02).
        // The data table's sailings' ids, which every link names, in a rehearsal too (D141, 3).
        Ok(notify(
            &run,
            &settings,
            &history,
            &mut store,
            &data,
            &data,
            &mut mailer,
        ))
    })
    .await
    .map_err(|_| {
        tracing::error!("The run stopped before it returned");
        Error::from("The notifier's run stopped before it returned")
    })?
    .map_err(refused)?;
    log(&response);
    Ok(response)
}

/// Writes one log line for each watch, each search and the admins' emails, which hold no address,
/// user id, body, subject, detail or sentence.
fn log(response: &NotifierResponse) {
    let day = response.day;
    let step = response
        .step
        .map_or_else(|| "none".to_owned(), |step| step.to_string());
    for watch in &response.watches {
        let id = watch.id.as_deref().unwrap_or("none");
        let failed = watch.sends.iter().filter(|send| !send.ok()).count();
        let line = format!(
            "Day {day}, step {step}, watch {} {id}: outcome {}, already claimed {}, sends {}, \
             failed {failed}",
            watch.position,
            name(&watch.outcome),
            watch.already_claimed,
            watch.sends.len(),
        );
        if watch.unlinked > 0 {
            // A count only: no sailing's line, ship or date, and no address (D141, 4).
            tracing::warn!(
                "Day {day}, step {step}, watch {} {id}: {} of its summary's sailings have no id in \
                 the data table, and were sent without a link",
                watch.position,
                watch.unlinked,
            );
        }
        if watch.unread_ids > 0 {
            // A read failure, told apart from a missing id; a count only, as above.
            tracing::warn!(
                "Day {day}, step {step}, watch {} {id}: {} of its summary's sailings' ids could \
                 not be read from the data table, and were sent without a link",
                watch.position,
                watch.unread_ids,
            );
        }
        if watch.error.is_some() {
            tracing::warn!("{line}, error in the answer");
        } else if matches!(watch.outcome, WatchOutcome::SendFailed) {
            tracing::warn!("{line}, no send succeeded");
        } else {
            tracing::info!("{line}");
        }
    }
    for search in &response.searches {
        let line = format!(
            "Day {day}, step {step}, search {} {}: decision {}, state {}, reason {}, alert {}",
            search.index,
            search.id,
            name(&search.decision),
            search.state.as_deref().unwrap_or("none"),
            search.reason.as_deref().unwrap_or("none"),
            search.alert.as_deref().unwrap_or("none"),
        );
        if search.error.is_some() {
            tracing::warn!("{line}, error in the answer");
        } else {
            tracing::info!("{line}");
        }
    }
    let admins = &response.admins;
    let failed: Vec<String> = admins
        .sends
        .iter()
        .filter(|send| !send.ok())
        .map(|send| send.recipient().to_string())
        .collect();
    let line = format!(
        "Day {day}, step {step}, admins: outcome {}, already claimed {}, alerts {}, admins {}, \
         skipped {}, sends {}, failed {}",
        name(&admins.outcome),
        admins.already_claimed,
        admins.alerts,
        admins.admins,
        admins.skipped,
        admins.sends.len(),
        failed.len(),
    );
    if !failed.is_empty() {
        // Positions only: never an address or a user id (D92, D153).
        tracing::warn!(
            "{line}, the send to admin position {} failed",
            failed.join(", ")
        );
    } else if admins.error.is_some() {
        tracing::warn!("{line}, error in the answer");
    } else if matches!(
        admins.outcome,
        AdminsOutcome::NoAdmin | AdminsOutcome::NoSettings | AdminsOutcome::Error
    ) {
        tracing::warn!("{line}, the admins' alert was held");
    } else {
        tracing::info!("{line}");
    }
}

/// A unit variant's name as the answer writes it, such as `failures_only`.
fn name(value: &impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => name,
        _ => "unknown".to_owned(),
    }
}
