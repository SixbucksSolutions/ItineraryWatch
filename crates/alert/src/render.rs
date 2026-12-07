//! The admins' email of a day's alerts, one for each admin's zone: plain text (D96, D67, D147).

use std::fmt;

use sailing::{CruiseLine, Date};

use crate::decide::{Alert, AlertKind};
use crate::state::AlertReason;
use crate::zone::{Zone, format_time};

/// The email of a day's alerts: a subject, and a plain-text body whose lines end in `\n`.
///
/// **Its body holds the failures' details and the searches' URLs, and MUST NOT reach a log, a
/// function's answer or a job summary (D92).** `Debug` shows the subject only.
#[derive(Clone, PartialEq, Eq)]
pub struct Email {
    /// The subject: `ItineraryWatch: 2 search alerts on 2026-12-03`.
    pub subject: String,
    /// The body.
    pub text: String,
}

impl fmt::Debug for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Email")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

/// A cruise line's name as a person reads it: `Celebrity`, `Norwegian`.
#[must_use]
pub const fn line_name(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "Celebrity",
        CruiseLine::Norwegian => "Norwegian",
    }
}

/// The admins' email of `day`'s alerts, in one admin's `zone`, or `None` when there is no alert.
///
/// The notifier renders it once for each admin, in that admin's own zone (D96 5, D147 3); every
/// rendering of one day's alerts has the same subject.
///
/// The subject is `ItineraryWatch: <n> search alerts on <YYYY-MM-DD>`, `alert` for 1. The body is a
/// heading line, then each alert as its own block, with one blank line between blocks. A block is:
///
/// 1. The cruise line's name and what happened, such as `Celebrity: started failing.`
/// 2. The search's URL, whole, alone on its line.
/// 3. For a search that is failing, its reason in a few lowercase words and its snake-case name
///    (`Reason: the site refused the request (refused).`), and for a reason that changed, the
///    reason before.
/// 4. For a failed check, its `detail` as the line wrote it, on one line (`Detail: ...`), unless
///    it is empty or only white space.
/// 5. When the check ran, its time (`Checked: 2026-12-03 11:00am CET`, D67), in `zone`, or in UTC,
///    labelled, where `zone` is `None`; and when no check ran, a line that says so.
///
/// The alerts are shown in the order given. **The email holds details and URLs, and MUST NOT reach
/// a log, a function's answer or a job summary (D92).**
#[must_use]
pub fn render(day: Date, alerts: &[Alert], zone: Option<&Zone>) -> Option<Email> {
    if alerts.is_empty() {
        return None;
    }
    let count = alerts.len();
    let subject = format!(
        "ItineraryWatch: {count} search {} on {day}",
        if count == 1 { "alert" } else { "alerts" }
    );
    let mut blocks = vec![format!("Search alerts for the UTC day {day}.\n")];
    blocks.extend(alerts.iter().map(|alert| block(day, alert, zone)));
    Some(Email {
        subject,
        text: blocks.join("\n"),
    })
}

/// One alert's lines, each ended by `\n`.
fn block(day: Date, alert: &Alert, zone: Option<&Zone>) -> String {
    let name = line_name(alert.line);
    let mut lines: Vec<String> = Vec::new();
    match alert.kind {
        AlertKind::StartedFailing { reason } => {
            lines.push(format!("{name}: started failing."));
            lines.push(alert.url.clone());
            lines.push(reason_line("Reason", reason));
        }
        AlertKind::ReasonChanged { from, to } => {
            lines.push(format!("{name}: still failing, for a different reason."));
            lines.push(alert.url.clone());
            lines.push(reason_line("Reason now", to));
            lines.push(reason_line("Reason before", from));
        }
        AlertKind::Reminder {
            reason,
            since,
            days,
        } => {
            lines.push(format!("{name}: still failing, for {}.", day_count(days)));
            lines.push(alert.url.clone());
            lines.push(format!("Failing since {since}."));
            lines.push(reason_line("Reason", reason));
        }
        AlertKind::Recovered { since, days } => {
            lines.push(format!("{name}: recovered."));
            lines.push(alert.url.clone());
            lines.push(format!(
                "It had failed for {}, since {since}.",
                day_count(days)
            ));
        }
    }
    if let Some(detail) = &alert.detail {
        let one_line = detail.split_whitespace().collect::<Vec<_>>().join(" ");
        if !one_line.is_empty() {
            lines.push(format!("Detail: {one_line}"));
        }
    }
    lines.push(match alert.checked_at {
        Some(at) => format!("Checked: {}", format_time(at, zone)),
        None => format!("No check ran on {day}."),
    });
    lines.push(String::new());
    lines.join("\n")
}

/// `Reason: the site refused the request (refused).`, under `label`.
fn reason_line(label: &str, reason: AlertReason) -> String {
    format!("{label}: {} ({}).", reason.words(), reason.as_str())
}

/// `1 day`, `8 days`.
fn day_count(days: u32) -> String {
    if days == 1 {
        "1 day".to_owned()
    } else {
        format!("{days} days")
    }
}

#[cfg(test)]
mod tests {
    use history::UtcSeconds;
    use jiff::Timestamp;
    use sailing::{CruiseLine, Date, FailureReason};

    use super::{Email, line_name, render};
    use crate::decide::{Alert, AlertKind};
    use crate::state::AlertReason;
    use crate::zone::Zone;

    const CELEBRITY_URL: &str = "https://www.example.com/cruises?country=USA&search=aruba";
    const NORWEGIAN_URL: &str =
        "https://www.example.com/vacations?destination=caribbean&sort=price";

    fn date(text: &str) -> Date {
        text.parse().expect("A test date")
    }

    fn at(text: &str) -> UtcSeconds {
        UtcSeconds(text.parse::<Timestamp>().expect("An instant").as_second())
    }

    fn alert(line: CruiseLine, url: &str, kind: AlertKind, detail: Option<&str>) -> Alert {
        Alert {
            line,
            url: url.to_owned(),
            kind,
            detail: detail.map(str::to_owned),
            checked_at: Some(at("2026-12-03T10:00:00Z")),
        }
    }

    fn started(why: FailureReason, detail: &str) -> Alert {
        alert(
            CruiseLine::Celebrity,
            CELEBRITY_URL,
            AlertKind::StartedFailing {
                reason: AlertReason::Failure(why),
            },
            Some(detail),
        )
    }

    fn berlin() -> Zone {
        Zone::from_iana("Europe/Berlin").expect("A zone")
    }

    #[test]
    fn no_alert_gives_no_email() {
        assert_eq!(render(date("2026-12-03"), &[], None), None);
        assert_eq!(render(date("2026-12-03"), &[], Some(&berlin())), None);
    }

    #[test]
    fn one_started_failing_alert_in_an_admins_zone() {
        let alerts = [started(
            FailureReason::OtherMarket,
            "The site answered for Canada.",
        )];
        let email = render(date("2026-12-03"), &alerts, Some(&berlin())).expect("An email");
        assert_eq!(
            email.subject,
            "ItineraryWatch: 1 search alert on 2026-12-03"
        );
        assert_eq!(
            email.text,
            "Search alerts for the UTC day 2026-12-03.\n\
             \n\
             Celebrity: started failing.\n\
             https://www.example.com/cruises?country=USA&search=aruba\n\
             Reason: the site answered for another market, or did not say which (other_market).\n\
             Detail: The site answered for Canada.\n\
             Checked: 2026-12-03 11:00am CET\n"
        );
    }

    #[test]
    fn the_same_alert_in_utc_is_labelled_utc() {
        let alerts = [started(
            FailureReason::Refused,
            "The site refused with a 403.",
        )];
        let email = render(date("2026-12-03"), &alerts, None).expect("An email");
        assert!(
            email.text.contains("Checked: 2026-12-03 10:00am UTC\n"),
            "{}",
            email.text
        );
        assert!(!email.text.contains("03T"), "{}", email.text);
    }

    #[test]
    fn a_detail_of_only_white_space_gives_no_detail_line() {
        let alerts = [started(FailureReason::Refused, " \n\t")];
        let email = render(date("2026-12-03"), &alerts, None).expect("An email");
        assert!(!email.text.contains("Detail:"), "{}", email.text);
    }

    #[test]
    fn several_alerts_of_every_kind_are_blocks_with_one_blank_line_between() {
        let alerts = [
            started(FailureReason::Refused, "The site refused with a 403."),
            alert(
                CruiseLine::Norwegian,
                NORWEGIAN_URL,
                AlertKind::ReasonChanged {
                    from: AlertReason::Failure(FailureReason::Refused),
                    to: AlertReason::Failure(FailureReason::NotJson),
                },
                Some("The body was\nnot JSON."),
            ),
            alert(
                CruiseLine::Celebrity,
                CELEBRITY_URL,
                AlertKind::Reminder {
                    reason: AlertReason::Failure(FailureReason::Incomplete),
                    since: date("2026-12-03"),
                    days: 8,
                },
                Some("The search held more than 120 cruises."),
            ),
            alert(
                CruiseLine::Norwegian,
                NORWEGIAN_URL,
                AlertKind::Recovered {
                    since: date("2026-12-03"),
                    days: 1,
                },
                None,
            ),
            Alert {
                checked_at: None,
                ..alert(
                    CruiseLine::Norwegian,
                    NORWEGIAN_URL,
                    AlertKind::StartedFailing {
                        reason: AlertReason::NoCheck,
                    },
                    None,
                )
            },
        ];
        let email = render(date("2026-12-10"), &alerts, Some(&berlin())).expect("An email");
        assert_eq!(
            email.subject,
            "ItineraryWatch: 5 search alerts on 2026-12-10"
        );
        assert_eq!(
            email.text,
            "Search alerts for the UTC day 2026-12-10.\n\
             \n\
             Celebrity: started failing.\n\
             https://www.example.com/cruises?country=USA&search=aruba\n\
             Reason: the site refused the request (refused).\n\
             Detail: The site refused with a 403.\n\
             Checked: 2026-12-03 11:00am CET\n\
             \n\
             Norwegian: still failing, for a different reason.\n\
             https://www.example.com/vacations?destination=caribbean&sort=price\n\
             Reason now: the answer was not JSON (not_json).\n\
             Reason before: the site refused the request (refused).\n\
             Detail: The body was not JSON.\n\
             Checked: 2026-12-03 11:00am CET\n\
             \n\
             Celebrity: still failing, for 8 days.\n\
             https://www.example.com/cruises?country=USA&search=aruba\n\
             Failing since 2026-12-03.\n\
             Reason: the answer held only part of the results (incomplete).\n\
             Detail: The search held more than 120 cruises.\n\
             Checked: 2026-12-03 11:00am CET\n\
             \n\
             Norwegian: recovered.\n\
             https://www.example.com/vacations?destination=caribbean&sort=price\n\
             It had failed for 1 day, since 2026-12-03.\n\
             Checked: 2026-12-03 11:00am CET\n\
             \n\
             Norwegian: started failing.\n\
             https://www.example.com/vacations?destination=caribbean&sort=price\n\
             Reason: no check ran that day (no_check).\n\
             No check ran on 2026-12-10.\n"
        );
    }

    #[test]
    fn every_line_starts_with_a_capital_or_is_a_url_and_ends_with_a_newline() {
        let alerts = [
            started(FailureReason::Unreachable, "The connection timed out."),
            alert(
                CruiseLine::Norwegian,
                NORWEGIAN_URL,
                AlertKind::Recovered {
                    since: date("2026-12-03"),
                    days: 8,
                },
                None,
            ),
        ];
        let email: Email = render(date("2026-12-10"), &alerts, None).expect("An email");
        assert!(email.text.ends_with('\n') && !email.text.ends_with("\n\n"));
        assert!(!email.text.contains('\r'));
        for line in email.text.lines().filter(|line| !line.is_empty()) {
            assert!(
                line.starts_with(|c: char| c.is_ascii_uppercase()) || line.starts_with("https://"),
                "{line}"
            );
        }
        // A URL is alone on its line, whole.
        for url in [CELEBRITY_URL, NORWEGIAN_URL] {
            assert!(email.text.lines().any(|line| line == url), "{url}");
        }
    }

    #[test]
    fn the_time_follows_the_zone_across_a_daylight_change() {
        let mut winter = started(FailureReason::Refused, "The site refused.");
        winter.checked_at = Some(at("2027-03-28T00:59:59Z"));
        let mut summer = winter.clone();
        summer.checked_at = Some(at("2027-03-28T01:00:00Z"));
        let email =
            render(date("2027-03-28"), &[winter, summer], Some(&berlin())).expect("An email");
        assert!(
            email.text.contains("Checked: 2027-03-28 1:59am CET\n"),
            "{}",
            email.text
        );
        assert!(
            email.text.contains("Checked: 2027-03-28 3:00am CEST\n"),
            "{}",
            email.text
        );
    }

    #[test]
    fn names_the_lines_and_hides_the_body_from_debug() {
        assert_eq!(line_name(CruiseLine::Celebrity), "Celebrity");
        assert_eq!(line_name(CruiseLine::Norwegian), "Norwegian");
        let email = render(
            date("2026-12-03"),
            &[started(FailureReason::Refused, "The site refused.")],
            None,
        )
        .expect("An email");
        let shown = format!("{email:?}");
        assert!(shown.contains("ItineraryWatch: 1 search alert"), "{shown}");
        assert!(
            !shown.contains("example.com") && !shown.contains("refused."),
            "{shown}"
        );
    }
}
