//! The user (D104): its id, its address, its time zone and whether it is an admin (D147).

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

/// A user (D104): its id, the address from a claim in the identity provider's session token, the
/// time zone the user sets, or none, and whether the user is an admin (D147, 1 and 3).
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **`Debug` hides the address**, as [`EmailAddress`]'s does (D92). The user item holds no
///   provider's id: the identity item points at the user, and the user does not point back.
/// - **The admin flag is the attribute `admin`, a boolean, written only while it is `true`**
///   (E0.9-T01-S03): a user who is not an admin is written with no `admin`, exactly as every user
///   item before v0.9 was, so that no function built before it is handed an attribute it refuses.
///   **A user read with no `admin`, or with `admin` `false`, is not an admin**; any other value of
///   it is refused, as an unknown field is. `POST /login` copies it from the session token's claim
///   on every login; **the API decides who is an admin from the token alone**, and the flag is for
///   the notifier, which has no token (the v0.9 epic's design calls).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "UserWire", rename_all = "camelCase")]
pub struct User {
    id: UserId,
    email: EmailAddress,
    time_zone: Option<TimeZone>,
    #[serde(skip_serializing_if = "is_false")]
    admin: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct UserWire {
    id: UserId,
    email: EmailAddress,
    time_zone: Option<TimeZone>,
    #[serde(default)]
    admin: bool,
}

/// Whether `flag` is `false`, so that serde leaves out a user's `admin` unless it is `true`.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
const fn is_false(flag: &bool) -> bool {
    !*flag
}

impl User {
    /// A user who is not an admin.
    #[must_use]
    pub const fn new(id: UserId, email: EmailAddress, time_zone: Option<TimeZone>) -> Self {
        Self {
            id,
            email,
            time_zone,
            admin: false,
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
        Self {
            email,
            ..self.clone()
        }
    }

    /// Whether the user item marks the user an admin (D147, 3): the flag `POST /login` copies from
    /// the session token's `admin` claim. **The API MUST NOT decide an admin route's caller by
    /// it**, but by the caller's token.
    #[must_use]
    pub const fn is_admin(&self) -> bool {
        self.admin
    }

    /// This user with another time zone, or with none.
    #[must_use]
    pub fn with_time_zone(&self, time_zone: Option<TimeZone>) -> Self {
        Self {
            time_zone,
            ..self.clone()
        }
    }

    /// This user, marked an admin or not.
    #[must_use]
    pub fn with_admin(&self, admin: bool) -> Self {
        Self {
            admin,
            ..self.clone()
        }
    }
}

impl From<UserWire> for User {
    fn from(wire: UserWire) -> Self {
        Self {
            id: wire.id,
            email: wire.email,
            time_zone: wire.time_zone,
            admin: wire.admin,
        }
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
    fn the_admin_flag_is_written_only_while_true_and_read_as_false_when_absent() {
        let id = UserId::random();
        let user = User::new(id, email("one@example.com"), None);
        assert!(!user.is_admin(), "A new user is not an admin");
        // Not an admin: no `admin` at all, exactly as every user item before v0.9.
        let json = serde_json::to_value(&user).expect("Written");
        assert_eq!(
            json,
            json!({"id": id.to_string(), "email": "one@example.com", "timeZone": null})
        );
        // An admin: `admin` is the boolean `true`.
        let admin = user.with_admin(true);
        assert!(admin.is_admin());
        let json_admin = serde_json::to_value(&admin).expect("Written");
        assert_eq!(json_admin["admin"], json!(true));
        assert_eq!(
            serde_json::from_value::<User>(json_admin).expect("Read"),
            admin
        );
        assert_eq!(admin.with_admin(false), user);
        // An item written before v0.9, with no `admin`, and one with `admin` false, are not an
        // admin's.
        let before = json!({"id": id.to_string(), "email": "one@example.com"});
        assert_eq!(serde_json::from_value::<User>(before).expect("Read"), user);
        let mut written_false = json.clone();
        written_false["admin"] = json!(false);
        assert_eq!(
            serde_json::from_value::<User>(written_false).expect("Read"),
            user
        );
        // Any value but a boolean is refused, as an unknown field is.
        for value in [
            json!(null),
            json!("true"),
            json!(1),
            json!([true]),
            json!({}),
        ] {
            let mut item = json.clone();
            item["admin"] = value.clone();
            assert!(serde_json::from_value::<User>(item).is_err(), "{value}");
        }
    }

    #[test]
    fn changing_a_field_keeps_the_admin_flag() {
        let admin = User::new(UserId::random(), email("one@example.com"), None).with_admin(true);
        assert!(admin.with_email(email("two@example.com")).is_admin());
        assert!(
            admin
                .with_time_zone(Some(TimeZone::new("Asia/Tokyo").expect("A zone")))
                .is_admin()
        );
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
