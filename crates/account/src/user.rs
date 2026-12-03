//! The user (D104): its id, its address and its time zone.

use std::fmt;

use serde::{Deserialize, Serialize};
use watch::EmailAddress;

use crate::{TimeZoneError, UserId};

/// The longest a [`TimeZone`] MAY be, in bytes.
const MAX_ZONE_BYTES: usize = 64;

/// A user's time zone: an IANA name such as `Europe/Lisbon`, checked for its shape only.
///
/// **A name is 1 to 64 bytes of `A` to `Z`, `a` to `z`, `0` to `9`, `/`, `_`, `-` and `+`**,
/// which every name in the IANA database fits (`America/Argentina/Buenos_Aires`, `Etc/GMT+5`).
/// **Whether the database holds it is not checked here**: this crate has no time zone database,
/// and the API checks a name against the one compiled into it (`jiff`, D99) before it makes a
/// [`TimeZone`], on `PATCH /users/{id}`. A user with no time zone is shown a time in UTC,
/// labelled (D96).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TimeZone(String);

impl TimeZone {
    /// The time zone, checked for its shape.
    ///
    /// # Errors
    ///
    /// A [`TimeZoneError`] when `name` is empty, is over 64 bytes or holds a character the rule
    /// above refuses.
    pub fn new(name: impl Into<String>) -> Result<Self, TimeZoneError> {
        let name = name.into();
        if name.is_empty() {
            return Err(TimeZoneError::Empty);
        }
        if name.len() > MAX_ZONE_BYTES {
            return Err(TimeZoneError::TooLong);
        }
        if !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-' | b'+'))
        {
            return Err(TimeZoneError::BadCharacter);
        }
        Ok(Self(name))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TimeZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for TimeZone {
    type Error = TimeZoneError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::new(name)
    }
}

impl From<TimeZone> for String {
    fn from(zone: TimeZone) -> Self {
        zone.0
    }
}

/// A user (D104): its id, the address from a claim in the identity provider's session token, and
/// the time zone the user sets, or none.
///
/// **`Debug` hides the address**, as [`EmailAddress`]'s does (D92). The user item holds no
/// provider's id: the identity item points at the user, and the user does not point back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "UserWire", rename_all = "camelCase")]
pub struct User {
    id: UserId,
    email: EmailAddress,
    time_zone: Option<TimeZone>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct UserWire {
    id: UserId,
    email: EmailAddress,
    time_zone: Option<TimeZone>,
}

impl User {
    /// A user.
    #[must_use]
    pub const fn new(id: UserId, email: EmailAddress, time_zone: Option<TimeZone>) -> Self {
        Self {
            id,
            email,
            time_zone,
        }
    }

    /// The user's id.
    #[must_use]
    pub const fn id(&self) -> &UserId {
        &self.id
    }

    /// The user's address. **Only the user's own response and the notifier's `To` MAY carry it**
    /// (D92).
    #[must_use]
    pub const fn email(&self) -> &EmailAddress {
        &self.email
    }

    /// The user's time zone, or none: a time is then shown in UTC, labelled (D96).
    #[must_use]
    pub const fn time_zone(&self) -> Option<&TimeZone> {
        self.time_zone.as_ref()
    }

    /// This user with another address.
    #[must_use]
    pub fn with_email(&self, email: EmailAddress) -> Self {
        Self::new(self.id, email, self.time_zone.clone())
    }

    /// This user with another time zone, or with none.
    #[must_use]
    pub fn with_time_zone(&self, time_zone: Option<TimeZone>) -> Self {
        Self::new(self.id, self.email.clone(), time_zone)
    }
}

impl From<UserWire> for User {
    fn from(wire: UserWire) -> Self {
        Self::new(wire.id, wire.email, wire.time_zone)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn email(text: &str) -> EmailAddress {
        EmailAddress::new(text).expect("A real address")
    }

    #[test]
    fn a_time_zone_is_checked_for_its_shape_only() {
        for name in [
            "Europe/Lisbon",
            "Asia/Tokyo",
            "UTC",
            "Etc/GMT+5",
            "America/Argentina/Buenos_Aires",
            "America/Port-au-Prince",
        ] {
            assert_eq!(TimeZone::new(name).expect("A name").as_str(), name);
        }
        assert_eq!(TimeZone::new(""), Err(TimeZoneError::Empty));
        assert_eq!(TimeZone::new("a".repeat(65)), Err(TimeZoneError::TooLong));
        for name in [
            " ",
            "Europe/Lisbon ",
            "Europe Lisbon",
            "Europe\n",
            "Zürich",
            "a#b",
            "a|b",
        ] {
            assert_eq!(
                TimeZone::new(name),
                Err(TimeZoneError::BadCharacter),
                "{name:?}"
            );
        }
        // A well-formed name the database does not hold is the API's to refuse, not this crate's.
        assert!(TimeZone::new("Mars/Olympus_Mons").is_ok());
    }

    #[test]
    fn a_user_is_written_and_read_as_its_camel_case_fields_and_no_others() {
        let id = UserId::random();
        let user = User::new(
            id,
            email("one@example.com"),
            Some(TimeZone::new("Europe/Lisbon").expect("A zone")),
        );
        let json = serde_json::to_value(&user).expect("Written");
        assert_eq!(
            json,
            json!({"id": id.to_string(), "email": "one@example.com", "timeZone": "Europe/Lisbon"})
        );
        assert_eq!(
            serde_json::from_value::<User>(json.clone()).expect("Read"),
            user
        );
        let none = user.with_time_zone(None);
        let json_none = serde_json::to_value(&none).expect("Written");
        assert_eq!(json_none["timeZone"], json!(null));
        assert_eq!(
            serde_json::from_value::<User>(json_none).expect("Read"),
            none
        );
        // An absent time zone reads as none; an unknown field and an empty zone are refused.
        let absent = json!({"id": id.to_string(), "email": "one@example.com"});
        assert_eq!(serde_json::from_value::<User>(absent).expect("Read"), none);
        let mut extra = json.clone();
        extra["clerkId"] = json!("user_2example");
        assert!(serde_json::from_value::<User>(extra).is_err());
        let mut empty = json;
        empty["timeZone"] = json!("");
        assert!(serde_json::from_value::<User>(empty).is_err());
    }

    #[test]
    fn debug_hides_the_address() {
        let user = User::new(UserId::random(), email("one@example.com"), None);
        let text = format!("{user:?} {:#?}", Some(&user));
        assert!(!text.contains("example.com"), "{text}");
        assert!(!text.contains("one@"), "{text}");
    }

    #[test]
    fn changing_one_field_keeps_the_others() {
        let id = UserId::random();
        let zone = TimeZone::new("Asia/Tokyo").expect("A zone");
        let user = User::new(id, email("one@example.com"), Some(zone.clone()));
        let moved = user.with_email(email("two@example.com"));
        assert_eq!(moved.id(), &id);
        assert_eq!(moved.email().expose(), "two@example.com");
        assert_eq!(moved.time_zone(), Some(&zone));
        let cleared = user.with_time_zone(None);
        assert_eq!(cleared.email().expose(), "one@example.com");
        assert_eq!(cleared.time_zone(), None);
    }
}
