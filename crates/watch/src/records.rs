//! The watch and the owner: what Terry puts in the table (D96).

use std::fmt;

use report::CruiseLine;
use serde::{Deserialize, Serialize, Serializer};
use url::Url;
use uuid::{Uuid, Variant, Version};

use crate::{EmailAddressError, RecordError, WatchIdError};

/// The longest a [`WatchId`] MAY be, in characters.
const MAX_ID_CHARS: usize = 64;

/// The longest an [`EmailAddress`] MAY be, in bytes, as RFC 5321 limits a path.
const MAX_EMAIL_BYTES: usize = 254;

/// Whether `uuid` is a `UUIDv4`: version 4, of RFC 9562's (RFC 4122's) variant (D104).
#[must_use]
pub fn is_uuid_v4(uuid: &Uuid) -> bool {
    uuid.get_version() == Some(Version::Random) && uuid.get_variant() == Variant::RFC4122
}

/// `text` as a `UUIDv4` ([`is_uuid_v4`]) written in lowercase with hyphens, the one form a user's
/// id, a watch's id and an owner are stored in (D104), or `None` for any other text: another
/// version or variant, upper case, braces, a URN or no hyphens. **It is the one parser of these
/// ids**, which the `account` crate's `UserId` uses too.
#[must_use]
pub fn parse_uuid_v4(text: &str) -> Option<Uuid> {
    let uuid = Uuid::parse_str(text).ok()?;
    (is_uuid_v4(&uuid) && uuid.hyphenated().to_string() == text).then_some(uuid)
}

/// A watch's id: a v0.6 watch's slug Terry picked, or an owned watch's `UUIDv4` the API made. Either
/// way 1 to 64 of `a` to `z`, `0` to `9` and `-`.
///
/// It holds no `#`, so that it can sit in a table key (`docs/history-table.md`). **This is the
/// only form any code MAY assume**, and a store MUST refuse to read an item whose id breaks it.
/// A `UUIDv4` in lowercase with hyphens fits the rule; [`Watch::new`] holds an owned watch to that
/// form, and a v0.6 watch to a slug that is not one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WatchId(String);

impl WatchId {
    /// The id, checked.
    ///
    /// # Errors
    ///
    /// A [`WatchIdError`] when `text` is empty, is over 64 characters, or holds a character other
    /// than `a` to `z`, `0` to `9` and `-`.
    pub fn new(text: impl Into<String>) -> Result<Self, WatchIdError> {
        let text = text.into();
        if text.is_empty() {
            return Err(WatchIdError::Empty);
        }
        if text.len() > MAX_ID_CHARS {
            return Err(WatchIdError::TooLong);
        }
        if !text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(WatchIdError::BadCharacter);
        }
        Ok(Self(text))
    }

    /// A new id for an owned watch: a random `UUIDv4`, in lowercase with hyphens (E0.7-T01-S03).
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4().hyphenated().to_string())
    }

    /// The id's text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The id as a UUID when it is a version 4 one in lowercase with hyphens, the form of an
    /// owned watch's id; `None` for a v0.6 slug.
    #[must_use]
    pub fn uuid_v4(&self) -> Option<Uuid> {
        parse_uuid_v4(&self.0)
    }
}

impl fmt::Display for WatchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for WatchId {
    type Error = WatchIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<WatchId> for String {
    fn from(id: WatchId) -> Self {
        id.0
    }
}

/// An email address, checked lightly: one `@`, a non-empty local part, a domain with a dot that
/// neither starts nor ends with one, and no whitespace or control characters.
///
/// **No log or panic message can carry one** (D92): `Debug` prints `EmailAddress(..)`, there is
/// no `Display`, and the address is read only through [`EmailAddress::expose`]. Serde writes it
/// as a plain string, for the table and nowhere else.
#[derive(Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct EmailAddress(String);

impl EmailAddress {
    /// The address, checked.
    ///
    /// # Errors
    ///
    /// An [`EmailAddressError`], whose text never holds the address, when `text` is not one.
    pub fn new(text: impl Into<String>) -> Result<Self, EmailAddressError> {
        let text = text.into();
        let mut parts = text.split('@');
        let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(EmailAddressError);
        };
        let plain = !text
            .chars()
            .any(|character| character.is_whitespace() || character.is_control());
        if plain
            && text.len() <= MAX_EMAIL_BYTES
            && !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
        {
            Ok(Self(text))
        } else {
            Err(EmailAddressError)
        }
    }

    /// The address itself. **Its caller MUST NOT write it to a log, an answer or a job summary**
    /// (D92); it is for the mail service's `To` only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for EmailAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EmailAddress(..)")
    }
}

impl TryFrom<String> for EmailAddress {
    type Error = EmailAddressError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl Serialize for EmailAddress {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// A time zone's text: an IANA name, which this crate does not look inside beyond non-empty.
fn checked_zone(zone: Option<String>) -> Result<Option<String>, RecordError> {
    match zone {
        Some(zone) if zone.trim().is_empty() => Err(RecordError::EmptyTimeZone),
        other => Ok(other),
    }
}

/// The host a cruise line's search URL MUST be on.
fn site_of(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "www.celebritycruises.com",
        CruiseLine::Norwegian => "www.ncl.com",
    }
}

/// One of a watch's searches: a cruise line and the search URL a user would use on its site (D2).
///
/// The URL MUST be `https`, on that line's site, `www.celebritycruises.com` or `www.ncl.com`, with
/// no user name, password or port. Whether the line's adapter accepts it is the checker's to say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SearchWire", rename_all = "camelCase")]
pub struct Search {
    cruise_line: CruiseLine,
    url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SearchWire {
    cruise_line: CruiseLine,
    url: String,
}

impl Search {
    /// The search, checked.
    ///
    /// # Errors
    ///
    /// [`RecordError::BadSearchUrl`] when `url` is not an `https` URL on the line's site.
    pub fn new(cruise_line: CruiseLine, url: impl Into<String>) -> Result<Self, RecordError> {
        let url = url.into();
        let ok = Url::parse(&url).is_ok_and(|parsed| {
            parsed.scheme() == "https"
                && parsed.host_str() == Some(site_of(cruise_line))
                && parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.port().is_none()
        });
        if ok {
            Ok(Self { cruise_line, url })
        } else {
            Err(RecordError::BadSearchUrl(cruise_line))
        }
    }

    /// The cruise line.
    #[must_use]
    pub const fn cruise_line(&self) -> CruiseLine {
        self.cruise_line
    }

    /// The search URL, as it was written.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl TryFrom<SearchWire> for Search {
    type Error = RecordError;

    fn try_from(wire: SearchWire) -> Result<Self, Self::Error> {
        Self::new(wire.cruise_line, wire.url)
    }
}

/// One of a watch's recipients: an email address and, optionally, an IANA time zone, in which the
/// emails show a check's time (D96). Without one they show UTC, labelled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RecipientWire", rename_all = "camelCase")]
pub struct Recipient {
    email: EmailAddress,
    time_zone: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RecipientWire {
    email: EmailAddress,
    time_zone: Option<String>,
}

impl Recipient {
    /// The recipient, checked.
    ///
    /// # Errors
    ///
    /// [`RecordError::EmptyTimeZone`] when a time zone is given and is empty. Its name is not
    /// otherwise checked here.
    pub fn new(email: EmailAddress, time_zone: Option<String>) -> Result<Self, RecordError> {
        Ok(Self {
            email,
            time_zone: checked_zone(time_zone)?,
        })
    }

    /// The address.
    #[must_use]
    pub const fn email(&self) -> &EmailAddress {
        &self.email
    }

    /// The IANA time zone's name, if one is stored.
    #[must_use]
    pub fn time_zone(&self) -> Option<&str> {
        self.time_zone.as_deref()
    }
}

impl TryFrom<RecipientWire> for Recipient {
    type Error = RecordError;

    fn try_from(wire: RecipientWire) -> Result<Self, Self::Error> {
        Self::new(wire.email, wire.time_zone)
    }
}

/// Whom a watch emails, and so which of the two forms it is (D104).
///
/// **A watch is exactly one of the two, and a read refuses any mix**: an owned watch has a `UUIDv4`
/// id and an `owner`, and no `recipients`; a v0.6 watch has a slug id and `recipients`, and no
/// `owner`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Audience {
    /// An owned watch emails its owner, a user, at the address in the user's own item (E0.7). The
    /// UUID is a version 4 one.
    Owner(Uuid),
    /// A v0.6 watch Terry put by hand emails these recipients, in order. At least one.
    Recipients(Vec<Recipient>),
}

/// A watch (D2, D96, D104): a title, at most one search for each cruise line, and whom it emails.
///
/// A v0.6 watch is one Terry puts into the table himself. An owned watch is one the API makes
/// for a user (E0.7); it is written only through [`OwnedWatchStore`](crate::OwnedWatchStore).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "WatchWire", rename_all = "camelCase")]
pub struct Watch {
    id: WatchId,
    title: String,
    searches: Vec<Search>,
    audience: Audience,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct WatchWire {
    id: WatchId,
    title: String,
    searches: Vec<Search>,
    owner: Option<String>,
    recipients: Option<Vec<Recipient>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WatchOut<'a> {
    id: &'a WatchId,
    title: &'a str,
    searches: &'a [Search],
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recipients: Option<&'a [Recipient]>,
}

impl Watch {
    /// The watch, checked.
    ///
    /// # Errors
    ///
    /// A [`RecordError`] when the title is empty, there is no search or two for one cruise line,
    /// a v0.6 watch has no recipient, an owner is not a `UUIDv4`, an owned watch's id is not a
    /// `UUIDv4` in lowercase with hyphens, or a v0.6 watch's id is.
    pub fn new(
        id: WatchId,
        title: impl Into<String>,
        searches: Vec<Search>,
        audience: Audience,
    ) -> Result<Self, RecordError> {
        let title = title.into();
        if title.trim().is_empty() {
            return Err(RecordError::EmptyTitle);
        }
        if searches.is_empty() {
            return Err(RecordError::NoSearches);
        }
        for (at, search) in searches.iter().enumerate() {
            if searches[..at]
                .iter()
                .any(|other| other.cruise_line == search.cruise_line)
            {
                return Err(RecordError::TwoSearchesForOneLine(search.cruise_line));
            }
        }
        match &audience {
            Audience::Owner(owner) => {
                if !is_uuid_v4(owner) {
                    return Err(RecordError::NotUuidV4);
                }
                if id.uuid_v4().is_none() {
                    return Err(RecordError::OwnedIdNotUuidV4);
                }
            }
            Audience::Recipients(recipients) => {
                if recipients.is_empty() {
                    return Err(RecordError::NoRecipients);
                }
                if id.uuid_v4().is_some() {
                    return Err(RecordError::RecipientsIdIsUuidV4);
                }
            }
        }
        Ok(Self {
            id,
            title,
            searches,
            audience,
        })
    }

    /// The watch's id.
    #[must_use]
    pub const fn id(&self) -> &WatchId {
        &self.id
    }

    /// The watch's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The searches, in the order stored: at least one, and one for each cruise line at most.
    #[must_use]
    pub fn searches(&self) -> &[Search] {
        &self.searches
    }

    /// Whom the watch emails: its owner, or the recipients of a v0.6 watch. A recipient's
    /// position in the list, counted from 1, is how a result and a log name it.
    #[must_use]
    pub const fn audience(&self) -> &Audience {
        &self.audience
    }

    /// The owner's UUID, for an owned watch; `None` for a v0.6 watch.
    #[must_use]
    pub const fn owner(&self) -> Option<Uuid> {
        match &self.audience {
            Audience::Owner(owner) => Some(*owner),
            Audience::Recipients(_) => None,
        }
    }
}

impl Serialize for Watch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        WatchOut {
            id: &self.id,
            title: &self.title,
            searches: &self.searches,
            owner: self.owner().map(|owner| owner.hyphenated().to_string()),
            recipients: match &self.audience {
                Audience::Recipients(recipients) => Some(recipients),
                Audience::Owner(_) => None,
            },
        }
        .serialize(serializer)
    }
}

impl TryFrom<WatchWire> for Watch {
    type Error = RecordError;

    fn try_from(wire: WatchWire) -> Result<Self, Self::Error> {
        let audience = match (wire.owner, wire.recipients) {
            (Some(_), Some(_)) => return Err(RecordError::OwnerAndRecipients),
            (None, None) => return Err(RecordError::NoOwnerNoRecipients),
            (Some(owner), None) => {
                Audience::Owner(parse_uuid_v4(&owner).ok_or(RecordError::NotUuidV4)?)
            }
            (None, Some(recipients)) => Audience::Recipients(recipients),
        };
        Self::new(wire.id, wire.title, wire.searches, audience)
    }
}

/// The instance's owner (D9, D96): the one who is emailed when a search fails.
///
/// Terry puts the item himself. **Its `userId` is the owner's user's UUID** (E0.7-T01-S03,
/// D104), which he puts by hand once the user exists. **It is optional on read**: his item has
/// none until E0.7's deploy, and the notifier reads the item every day, so a missing one MUST NOT
/// break it. A `userId` that is there MUST be a `UUIDv4` in lowercase with hyphens.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "OwnerWire", rename_all = "camelCase")]
pub struct Owner {
    email: EmailAddress,
    time_zone: Option<String>,
    user_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct OwnerWire {
    email: EmailAddress,
    time_zone: Option<String>,
    user_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OwnerOut<'a> {
    email: &'a EmailAddress,
    time_zone: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<String>,
}

impl Serialize for Owner {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        OwnerOut {
            email: &self.email,
            time_zone: self.time_zone.as_deref(),
            user_id: self.user_id.map(|user_id| user_id.hyphenated().to_string()),
        }
        .serialize(serializer)
    }
}

impl Owner {
    /// The owner, checked, with no `userId`.
    ///
    /// # Errors
    ///
    /// [`RecordError::EmptyTimeZone`] when a time zone is given and is empty.
    pub fn new(email: EmailAddress, time_zone: Option<String>) -> Result<Self, RecordError> {
        Ok(Self {
            email,
            time_zone: checked_zone(time_zone)?,
            user_id: None,
        })
    }

    /// The owner with its user's UUID, which MUST be a version 4 one.
    ///
    /// # Errors
    ///
    /// [`RecordError::NotUuidV4`] when `user_id` is not a `UUIDv4` ([`is_uuid_v4`]).
    pub fn with_user_id(mut self, user_id: Uuid) -> Result<Self, RecordError> {
        if !is_uuid_v4(&user_id) {
            return Err(RecordError::NotUuidV4);
        }
        self.user_id = Some(user_id);
        Ok(self)
    }

    /// The owner's address.
    #[must_use]
    pub const fn email(&self) -> &EmailAddress {
        &self.email
    }

    /// The owner's IANA time zone, if one is stored.
    #[must_use]
    pub fn time_zone(&self) -> Option<&str> {
        self.time_zone.as_deref()
    }

    /// The owner's user's UUID, if Terry has put one.
    #[must_use]
    pub const fn user_id(&self) -> Option<Uuid> {
        self.user_id
    }
}

impl TryFrom<OwnerWire> for Owner {
    type Error = RecordError;

    fn try_from(wire: OwnerWire) -> Result<Self, Self::Error> {
        let owner = Self::new(wire.email, wire.time_zone)?;
        match wire.user_id {
            None => Ok(owner),
            Some(text) => owner.with_user_id(parse_uuid_v4(&text).ok_or(RecordError::NotUuidV4)?),
        }
    }
}

/// A watch's item that could not be read as a [`Watch`]: its id as stored and why, as a sentence.
///
/// [`WatchStore::watches`](crate::WatchStore::watches) gives one in a watch's place, so that one
/// malformed item never hides the others (D99). **Both texts have every word that holds an `@`
/// replaced by `<address>`** ([`hide_addresses`](crate::hide_addresses)) when made with
/// [`UnreadableWatch::new`], since Terry types the item by hand (D92).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableWatch {
    /// The item's id as stored, which MAY break [`WatchId`]'s rule.
    pub id: String,
    /// Why the item is not a watch, as a sentence.
    pub why: String,
}

impl UnreadableWatch {
    /// The unreadable item `id`, refused for `why`, each with its `@` words hidden.
    #[must_use]
    pub fn new(id: &str, why: &str) -> Self {
        Self {
            id: crate::hide_addresses(id),
            why: crate::hide_addresses(why),
        }
    }
}

impl fmt::Display for UnreadableWatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The watch {:?} cannot be read: {}", self.id, self.why)
    }
}

impl std::error::Error for UnreadableWatch {}
