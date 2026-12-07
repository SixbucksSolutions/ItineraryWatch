//! The instance's settings (E0.9-T01-S04; D147, 4 and 5): one item over the same table, in
//! `docs/history-table.md`'s layout, and the [`SettingsStore`] trait over it with
//! [`MemorySettingsStore`], its in-memory one.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The settings are one item**, `pk` `SETTINGS`, `sk` `META`, holding `reminderDays`, a whole
//!   number from 1 to 30 or `NULL` for never, and `pausedLines`, a list of the names of the cruise
//!   lines that are paused, each as the API writes a line's name (`celebrity`, `norwegian`). **1
//!   means every day, and 2 to 30 every N days** (D147, 4).
//! - **No item means the defaults** ([`Settings::default`]): `reminderDays` 7 and no line paused,
//!   so a fresh instance needs no setup step.
//! - **The item is read with one consistent `Query`** on `pk = SETTINGS` and `sk = META`, so that
//!   the dispatcher's role needs no new action, **and written whole by one `PutItem`** with no
//!   condition: a write replaces it, and the last write wins. The store makes no other call for it.
//! - **A [`Settings`] value is always valid.** It is made only by [`Settings::new`] and
//!   [`Settings::from_json`], which refuse a `reminderDays` that is not a whole number from 1 to
//!   30, a line that is not a supported one, a line listed twice, and a missing, mistyped or
//!   unlisted field. **A write takes a [`Settings`], so no invalid value is ever written**, and a
//!   refused one is refused before any call.
//! - **A read refuses an item that breaks the same rules**, with [`StoreError::Unreadable`]:
//!   it never falls back to the defaults, since that would hide a mistake and un-pause a line.
//! - **No error text holds the item's content beyond a field's name.** A [`SettingsError`] names
//!   a field the layout lists, or a supported line, and nothing else: never a value, never an
//!   attribute's name the layout does not list.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use sailing::CruiseLine;
use serde_json::{Map, Value, json};

use crate::{DynamoStore, Item, META, StoreError, dynamo, from_attribute, to_attribute};

/// The settings item's partition key, whose sort key is [`META`].
pub const SETTINGS: &str = "SETTINGS";

/// The attribute that holds how often the admins are reminded.
const REMINDER_DAYS: &str = "reminderDays";
/// The attribute that holds the names of the paused lines.
const PAUSED_LINES: &str = "pausedLines";

/// The fewest days between reminders: 1 is every day.
pub const MIN_REMINDER_DAYS: u8 = 1;
/// The most days between reminders.
pub const MAX_REMINDER_DAYS: u8 = 30;
/// The days between reminders when no settings item is stored (D147, 4).
pub const DEFAULT_REMINDER_DAYS: u8 = 7;

/// Why a settings value, or the item holding one, is refused. **Its text holds no value from the
/// refused input**: only a field's name from the layout, or a supported line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SettingsError {
    /// The settings are not a JSON object.
    NotAnObject,
    /// A field the layout lists is missing.
    Missing(&'static str),
    /// A field the layout does not list is present. It is not named, since its name is input.
    UnknownField,
    /// A field is of the wrong type: `reminderDays` that is not a number or `NULL`, a number that
    /// is not whole, or `pausedLines` that is not a list of strings.
    WrongType(&'static str),
    /// `reminderDays` is a whole number outside 1 to 30.
    ReminderDaysOutOfRange,
    /// A `pausedLines` entry is not a supported cruise line. It is not named, since it is input.
    UnsupportedLine,
    /// A supported line is listed twice in `pausedLines`.
    DuplicateLine(CruiseLine),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAnObject => f.write_str("The settings are not an object"),
            Self::Missing(field) => write!(f, "The field `{field}` is missing"),
            Self::UnknownField => f.write_str("The settings have a field the layout does not list"),
            Self::WrongType(field) => write!(
                f,
                "The field `{field}` is not of the type the layout gives it"
            ),
            Self::ReminderDaysOutOfRange => write!(
                f,
                "The field `{REMINDER_DAYS}` is not from {MIN_REMINDER_DAYS} to {MAX_REMINDER_DAYS}"
            ),
            Self::UnsupportedLine => write!(
                f,
                "An entry of `{PAUSED_LINES}` is not a supported cruise line"
            ),
            Self::DuplicateLine(line) => write!(
                f,
                "The line {} is listed twice in `{PAUSED_LINES}`",
                crate::cruise_line_name(*line)
            ),
        }
    }
}

impl std::error::Error for SettingsError {}

/// The instance's settings: how often the admins are reminded while a search keeps failing, and
/// which cruise lines are paused. **Every value of this type is valid**: its fields are private,
/// and [`Settings::new`] and [`Settings::from_json`] are the only ways to make one but
/// [`Settings::default`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    reminder_days: Option<u8>,
    paused_lines: Vec<CruiseLine>,
}

impl Default for Settings {
    /// What no item means (D147, 4): a reminder every 7 days and no line paused.
    fn default() -> Self {
        Self {
            reminder_days: Some(DEFAULT_REMINDER_DAYS),
            paused_lines: Vec::new(),
        }
    }
}

impl Settings {
    /// The settings with a reminder every `reminder_days` days (`None` is never) and `paused_lines`
    /// paused. The lines are kept in [`CruiseLine`]'s own order, whatever order they come in.
    ///
    /// # Errors
    ///
    /// [`SettingsError::ReminderDaysOutOfRange`] when `reminder_days` is not from 1 to 30, and
    /// [`SettingsError::DuplicateLine`] when a line is given twice.
    pub fn new(
        reminder_days: Option<u8>,
        paused_lines: impl IntoIterator<Item = CruiseLine>,
    ) -> Result<Self, SettingsError> {
        if reminder_days
            .is_some_and(|days| !(MIN_REMINDER_DAYS..=MAX_REMINDER_DAYS).contains(&days))
        {
            return Err(SettingsError::ReminderDaysOutOfRange);
        }
        let mut lines: Vec<CruiseLine> = paused_lines.into_iter().collect();
        lines.sort();
        if let Some(pair) = lines.windows(2).find(|pair| pair[0] == pair[1]) {
            return Err(SettingsError::DuplicateLine(pair[0]));
        }
        Ok(Self {
            reminder_days,
            paused_lines: lines,
        })
    }

    /// The settings from JSON in the item's own shape, `{"reminderDays": <1 to 30 or null>,
    /// "pausedLines": ["<line>", ..]}`, which is also the API's, **checked strictly**: both fields
    /// and no other, `reminderDays` a whole number or `null`, each line a string the API names a
    /// supported line by. A number written with a fraction or an exponent, such as `7.0`, is not
    /// whole.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] for the first rule the value breaks. It holds none of the value.
    pub fn from_json(value: &Value) -> Result<Self, SettingsError> {
        let Value::Object(fields) = value else {
            return Err(SettingsError::NotAnObject);
        };
        if fields
            .keys()
            .any(|name| name != REMINDER_DAYS && name != PAUSED_LINES)
        {
            return Err(SettingsError::UnknownField);
        }
        let reminder = fields
            .get(REMINDER_DAYS)
            .ok_or(SettingsError::Missing(REMINDER_DAYS))?;
        let lines = fields
            .get(PAUSED_LINES)
            .ok_or(SettingsError::Missing(PAUSED_LINES))?;
        Self::new(reminder_days_from(reminder)?, lines_from(lines)?)
    }

    /// The settings as JSON, in the shape [`Settings::from_json`] reads.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            REMINDER_DAYS: self.reminder_days,
            PAUSED_LINES: self
                .paused_lines
                .iter()
                .map(|line| crate::cruise_line_name(*line))
                .collect::<Vec<_>>(),
        })
    }

    /// The days between reminders while a search keeps failing: 1 is every day, 2 to 30 every N
    /// days, and `None` is never.
    #[must_use]
    pub const fn reminder_days(&self) -> Option<u8> {
        self.reminder_days
    }

    /// The paused lines, in [`CruiseLine`]'s order, none twice.
    #[must_use]
    pub fn paused_lines(&self) -> &[CruiseLine] {
        &self.paused_lines
    }

    /// Whether `line` is paused.
    #[must_use]
    pub fn is_paused(&self, line: CruiseLine) -> bool {
        self.paused_lines.contains(&line)
    }
}

/// `reminderDays` from its JSON: `null` is never, and a whole number is checked for its range
/// by [`Settings::new`] after it is found to fit.
fn reminder_days_from(value: &Value) -> Result<Option<u8>, SettingsError> {
    match value {
        Value::Null => Ok(None),
        Value::Number(number) => {
            // A number that is not an integer, such as `7.0` or `1e1`, is not whole; one that is
            // but does not fit a `u8` is out of range.
            let whole = number
                .as_i64()
                .map(i128::from)
                .or_else(|| number.as_u64().map(i128::from))
                .ok_or(SettingsError::WrongType(REMINDER_DAYS))?;
            u8::try_from(whole)
                .map(Some)
                .map_err(|_| SettingsError::ReminderDaysOutOfRange)
        }
        _ => Err(SettingsError::WrongType(REMINDER_DAYS)),
    }
}

/// `pausedLines` from its JSON: a list of strings, each the name of a supported line.
fn lines_from(value: &Value) -> Result<Vec<CruiseLine>, SettingsError> {
    let Value::Array(entries) = value else {
        return Err(SettingsError::WrongType(PAUSED_LINES));
    };
    entries
        .iter()
        .map(|entry| match entry {
            Value::String(_) => serde_json::from_value::<CruiseLine>(entry.clone())
                .map_err(|_| SettingsError::UnsupportedLine),
            _ => Err(SettingsError::WrongType(PAUSED_LINES)),
        })
        .collect()
}

/// The settings item: its keys, `reminderDays` as `N` or `NULL`, and `pausedLines` as a list `L`
/// of strings `S`, always written, empty when no line is paused.
fn settings_item(settings: &Settings) -> Item {
    let mut item = HashMap::from([
        ("pk".to_owned(), AttributeValue::S(SETTINGS.to_owned())),
        ("sk".to_owned(), AttributeValue::S(META.to_owned())),
    ]);
    if let Value::Object(fields) = settings.to_json() {
        item.extend(
            fields
                .into_iter()
                .map(|(name, value)| (name, to_attribute(value))),
        );
    }
    item
}

/// The settings read back from the item, refused unless it is exactly the layout's. **No text of
/// the item reaches the error**, which names `SETTINGS`, `META` and the [`SettingsError`]'s
/// sentence only.
fn settings_from_item(mut item: Item) -> Result<Settings, StoreError> {
    let unreadable = |why: SettingsError| StoreError::Unreadable {
        pk: SETTINGS.to_owned(),
        sk: META.to_owned(),
        why: why.to_string(),
    };
    // The keys are what the read asked for, so a mismatch is an item of another kind.
    for (name, expected) in [("pk", SETTINGS), ("sk", META)] {
        match item.remove(name) {
            Some(AttributeValue::S(text)) if text == expected => {}
            _ => return Err(unreadable(SettingsError::WrongType("pk and sk"))),
        }
    }
    let mut fields = Map::new();
    for name in [REMINDER_DAYS, PAUSED_LINES] {
        let attribute = item
            .remove(name)
            .ok_or_else(|| unreadable(SettingsError::Missing(name)))?;
        // `from_attribute`'s own text is not used: it quotes a number.
        let value =
            from_attribute(attribute).map_err(|_| unreadable(SettingsError::WrongType(name)))?;
        fields.insert(name.to_owned(), value);
    }
    if !item.is_empty() {
        return Err(unreadable(SettingsError::UnknownField));
    }
    Settings::from_json(&Value::Object(fields)).map_err(unreadable)
}

/// The settings a store keeps: one item, read whole and replaced whole.
pub trait SettingsStore {
    /// Why a call failed.
    type Error;

    /// The settings: the stored ones, or [`Settings::default`] when no item is stored. **A stored
    /// item that breaks the layout is an error, never the defaults.** The read MUST be strongly
    /// consistent.
    ///
    /// # Errors
    ///
    /// When the store fails, or the stored item is not a valid one.
    fn settings(&self) -> Result<Settings, Self::Error>;

    /// Replaces the settings whole: the last write wins.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn put_settings(&mut self, settings: &Settings) -> Result<(), Self::Error>;
}

impl SettingsStore for DynamoStore {
    type Error = StoreError;

    fn settings(&self) -> Result<Settings, StoreError> {
        // One `Query`, on the item's own keys: no other item is under `SETTINGS`, and the sort
        // key's equality leaves no prefix to match one that is not `META`.
        let output = self
            .block_on(
                self.client
                    .query()
                    .table_name(&self.table)
                    .key_condition_expression("pk = :pk AND sk = :sk")
                    .expression_attribute_values(":pk", AttributeValue::S(SETTINGS.to_owned()))
                    .expression_attribute_values(":sk", AttributeValue::S(META.to_owned()))
                    .consistent_read(true)
                    .send(),
            )
            .map_err(|error| dynamo(&error))?;
        match output.items.unwrap_or_default().into_iter().next() {
            None => Ok(Settings::default()),
            Some(item) => settings_from_item(item),
        }
    }

    fn put_settings(&mut self, settings: &Settings) -> Result<(), StoreError> {
        self.put_item(settings_item(settings), None).map(drop)
    }
}

/// The in-memory [`SettingsStore`], for tests. **It keeps the item the table would hold**, written
/// and read by the same functions as [`DynamoStore`]'s, so that the item's shape and its checks are
/// tested through it too.
#[derive(Clone, Debug, Default)]
pub struct MemorySettingsStore {
    item: Option<Item>,
}

impl MemorySettingsStore {
    /// A store with no item, which reads as the defaults.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A store holding `item` as it stands, as a hand-made item in the table would, whether or not
    /// it is valid.
    #[must_use]
    pub const fn with_item(item: Item) -> Self {
        Self { item: Some(item) }
    }

    /// The item held, if any.
    #[must_use]
    pub const fn item(&self) -> Option<&Item> {
        self.item.as_ref()
    }
}

impl SettingsStore for MemorySettingsStore {
    type Error = StoreError;

    fn settings(&self) -> Result<Settings, StoreError> {
        self.item
            .clone()
            .map_or_else(|| Ok(Settings::default()), settings_from_item)
    }

    fn put_settings(&mut self, settings: &Settings) -> Result<(), StoreError> {
        self.item = Some(settings_item(settings));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use aws_sdk_dynamodb::types::AttributeValue;
    use sailing::CruiseLine;
    use serde_json::{Value, json};

    use super::{
        DEFAULT_REMINDER_DAYS, MemorySettingsStore, SETTINGS, Settings, SettingsError,
        SettingsStore, settings_from_item, settings_item,
    };
    use crate::{Item, META, StoreError};

    fn n(text: &str) -> AttributeValue {
        AttributeValue::N(text.to_owned())
    }

    fn s(text: &str) -> AttributeValue {
        AttributeValue::S(text.to_owned())
    }

    fn lines(names: &[&str]) -> AttributeValue {
        AttributeValue::L(names.iter().map(|name| s(name)).collect())
    }

    /// A stored item as the layout gives it, with `reminder` and `paused` as its two attributes.
    fn item(reminder: AttributeValue, paused: AttributeValue) -> Item {
        Item::from([
            ("pk".to_owned(), s("SETTINGS")),
            ("sk".to_owned(), s("META")),
            ("reminderDays".to_owned(), reminder),
            ("pausedLines".to_owned(), paused),
        ])
    }

    fn settings(days: Option<u8>, paused: &[CruiseLine]) -> Settings {
        Settings::new(days, paused.iter().copied()).expect("Valid settings")
    }

    /// The text of the error a stored item is refused with.
    fn refusal(item: Item) -> String {
        match MemorySettingsStore::with_item(item).settings() {
            Err(error @ StoreError::Unreadable { .. }) => error.to_string(),
            other => panic!("The item was not refused as unreadable: {other:?}"),
        }
    }

    #[test]
    fn no_item_means_every_7_days_and_no_line_paused() {
        let store = MemorySettingsStore::new();
        let defaults = store.settings().expect("The defaults");
        assert_eq!(defaults, Settings::default());
        assert_eq!(defaults.reminder_days(), Some(7));
        assert_eq!(DEFAULT_REMINDER_DAYS, 7);
        assert_eq!(defaults.paused_lines(), []);
        assert!(store.item().is_none());
    }

    #[test]
    fn the_item_has_the_documented_keys_and_attributes() {
        let mut store = MemorySettingsStore::new();
        store
            .put_settings(&settings(Some(3), &[CruiseLine::Norwegian]))
            .expect("Stored");
        let stored = store.item().expect("An item");
        assert_eq!(stored.len(), 4);
        assert_eq!(stored.get("pk"), Some(&s(SETTINGS)));
        assert_eq!(stored.get("sk"), Some(&s(META)));
        assert_eq!(stored.get("reminderDays"), Some(&n("3")));
        assert_eq!(stored.get("pausedLines"), Some(&lines(&["norwegian"])));
        // Never, and no line paused: a NULL and an empty list, both always written.
        store.put_settings(&settings(None, &[])).expect("Stored");
        let stored = store.item().expect("An item");
        assert_eq!(
            stored.get("reminderDays"),
            Some(&AttributeValue::Null(true))
        );
        assert_eq!(stored.get("pausedLines"), Some(&lines(&[])));
    }

    #[test]
    fn what_is_put_is_read_back() {
        let mut store = MemorySettingsStore::new();
        for written in [
            Settings::default(),
            settings(Some(1), &[]),
            settings(Some(30), &[CruiseLine::Celebrity]),
            settings(None, &[CruiseLine::Celebrity, CruiseLine::Norwegian]),
            settings(Some(2), &[CruiseLine::Norwegian]),
        ] {
            store.put_settings(&written).expect("Stored");
            assert_eq!(store.settings().expect("Read"), written);
        }
    }

    #[test]
    fn a_reminder_of_never_1_and_30_are_valid_and_0_and_31_are_not() {
        assert_eq!(settings(None, &[]).reminder_days(), None);
        assert_eq!(settings(Some(1), &[]).reminder_days(), Some(1));
        assert_eq!(settings(Some(30), &[]).reminder_days(), Some(30));
        for days in [0, 31, 255] {
            assert_eq!(
                Settings::new(Some(days), []),
                Err(SettingsError::ReminderDaysOutOfRange)
            );
        }
        // In the item: the same bounds, a NULL for never.
        for (stored, expected) in [
            (AttributeValue::Null(true), None),
            (n("1"), Some(1)),
            (n("30"), Some(30)),
        ] {
            let read = settings_from_item(item(stored, lines(&[]))).expect("Valid");
            assert_eq!(read.reminder_days(), expected);
        }
        for text in ["0", "31", "-1", "256", "100000", "18446744073709551616"] {
            let why = refusal(item(n(text), lines(&[])));
            assert!(
                why.contains("not from 1 to 30") || why.contains("type"),
                "{why}"
            );
            // The sentence quotes no value; the digits of "1 to 30" are its own.
            assert!(text == "0" || !why.contains(text), "{why}");
        }
    }

    #[test]
    fn a_reminder_that_is_not_a_whole_number_is_refused() {
        for stored in [
            n("7.5"),
            n("7.0"),
            n("1e1"),
            s("7"),
            AttributeValue::Bool(true),
        ] {
            let why = refusal(item(stored, lines(&[])));
            assert!(why.contains("`reminderDays`"), "{why}");
            assert!(!why.contains("7."), "{why}");
        }
        for value in [json!(7.5), json!(7.0), json!("7"), json!(true), json!([7])] {
            assert_eq!(
                Settings::from_json(&json!({"reminderDays": value, "pausedLines": []})),
                Err(SettingsError::WrongType("reminderDays"))
            );
        }
    }

    #[test]
    fn a_line_that_is_not_supported_is_refused_and_not_echoed() {
        for name in ["royal", "Celebrity", "", "celebrity ", "secret-line-name"] {
            let why = refusal(item(n("7"), lines(&[name])));
            assert!(why.contains("not a supported cruise line"), "{why}");
            assert!(!why.contains("secret-line-name"), "{why}");
            assert_eq!(
                Settings::from_json(&json!({"reminderDays": 7, "pausedLines": [name]})),
                Err(SettingsError::UnsupportedLine)
            );
        }
        // An entry that is not a string at all.
        let why = refusal(item(n("7"), AttributeValue::L(vec![n("1")])));
        assert!(why.contains("`pausedLines`"), "{why}");
    }

    #[test]
    fn a_line_listed_twice_is_refused() {
        assert_eq!(
            Settings::new(Some(7), [CruiseLine::Celebrity, CruiseLine::Celebrity]),
            Err(SettingsError::DuplicateLine(CruiseLine::Celebrity))
        );
        assert_eq!(
            Settings::from_json(&json!({
                "reminderDays": 7,
                "pausedLines": ["norwegian", "celebrity", "norwegian"],
            })),
            Err(SettingsError::DuplicateLine(CruiseLine::Norwegian))
        );
        let why = refusal(item(n("7"), lines(&["celebrity", "celebrity"])));
        assert!(why.contains("celebrity is listed twice"), "{why}");
    }

    #[test]
    fn lines_come_in_any_order_and_are_kept_in_the_lines_own() {
        let one =
            Settings::new(Some(7), [CruiseLine::Norwegian, CruiseLine::Celebrity]).expect("Valid");
        let two =
            Settings::new(Some(7), [CruiseLine::Celebrity, CruiseLine::Norwegian]).expect("Valid");
        assert_eq!(one, two);
        assert_eq!(
            one.paused_lines(),
            [CruiseLine::Celebrity, CruiseLine::Norwegian]
        );
        assert!(one.is_paused(CruiseLine::Norwegian));
        assert!(!Settings::default().is_paused(CruiseLine::Norwegian));
        let read = settings_from_item(item(n("7"), lines(&["norwegian", "celebrity"])))
            .expect("Any order reads");
        assert_eq!(read, one);
    }

    #[test]
    fn a_stored_item_that_breaks_the_layout_is_an_error_and_never_the_defaults() {
        // Each: no attribute, a missing one, an unlisted one, a mistyped one, other keys.
        let mut no_reminder = item(n("7"), lines(&[]));
        no_reminder.remove("reminderDays");
        let mut no_lines = item(n("7"), lines(&[]));
        no_lines.remove("pausedLines");
        let mut extra = item(n("7"), lines(&[]));
        extra.insert("unlisted-field-name".to_owned(), s("unlisted-value"));
        let mut wrong_sort = item(n("7"), lines(&[]));
        wrong_sort.insert("sk".to_owned(), s("OTHER"));
        let mut wrong_part = item(n("7"), lines(&[]));
        wrong_part.insert("pk".to_owned(), s("USER#x"));
        let bad = [
            no_reminder,
            no_lines,
            extra,
            wrong_sort,
            wrong_part,
            item(s("secret-text"), lines(&[])),
            item(n("7"), s("secret-text")),
            item(n("7"), AttributeValue::Ss(vec!["secret-text".to_owned()])),
            item(AttributeValue::Ns(vec!["7".to_owned()]), lines(&[])),
            item(n("7"), AttributeValue::Null(true)),
            item(n("7"), AttributeValue::M(Item::new())),
        ];
        for stored in bad {
            let store = MemorySettingsStore::with_item(stored);
            let error = store.settings().expect_err("Refused");
            let text = format!("{error} {error:?}");
            assert!(matches!(error, StoreError::Unreadable { .. }), "{text}");
            assert!(!text.contains("secret-text"), "{text}");
            assert!(!text.contains("unlisted-field-name"), "{text}");
            assert!(!text.contains("unlisted-value"), "{text}");
        }
    }

    #[test]
    fn a_whole_replace_drops_a_line_that_was_paused() {
        let mut store = MemorySettingsStore::new();
        store
            .put_settings(&settings(
                Some(2),
                &[CruiseLine::Celebrity, CruiseLine::Norwegian],
            ))
            .expect("Stored");
        store
            .put_settings(&settings(Some(9), &[CruiseLine::Norwegian]))
            .expect("Replaced");
        let read = store.settings().expect("Read");
        assert_eq!(read.reminder_days(), Some(9));
        assert_eq!(read.paused_lines(), [CruiseLine::Norwegian]);
        // Resuming every line leaves an item with an empty list, not the old one.
        store
            .put_settings(&settings(Some(9), &[]))
            .expect("Replaced");
        assert_eq!(store.settings().expect("Read").paused_lines(), []);
        assert_eq!(store.item().expect("An item").len(), 4);
    }

    #[test]
    fn a_refused_value_is_made_by_no_constructor_and_nothing_is_written() {
        let mut store = MemorySettingsStore::new();
        store
            .put_settings(&settings(Some(5), &[CruiseLine::Celebrity]))
            .expect("Stored");
        let before = store.item().cloned();
        // A value that is refused cannot be handed to `put_settings`: it never exists.
        let refused = [
            Settings::from_json(&json!({"reminderDays": 0, "pausedLines": []})),
            Settings::from_json(&json!({"reminderDays": 31, "pausedLines": []})),
            Settings::from_json(&json!({"reminderDays": 7.5, "pausedLines": []})),
            Settings::from_json(&json!({"reminderDays": 7, "pausedLines": ["royal"]})),
            Settings::from_json(
                &json!({"reminderDays": 7, "pausedLines": ["celebrity", "celebrity"]}),
            ),
            Settings::from_json(&json!({"reminderDays": 7})),
            Settings::from_json(&json!({"pausedLines": []})),
            Settings::from_json(&json!({"reminderDays": 7, "pausedLines": "celebrity"})),
            Settings::from_json(&json!({"reminderDays": 7, "pausedLines": [], "extra": 1})),
            Settings::from_json(&json!(7)),
        ];
        assert!(refused.iter().all(Result::is_err), "{refused:?}");
        assert_eq!(store.item().cloned(), before);
    }

    #[test]
    fn the_json_shape_round_trips() {
        let value = json!({"reminderDays": null, "pausedLines": ["celebrity", "norwegian"]});
        let read = Settings::from_json(&value).expect("Valid");
        assert_eq!(
            read,
            settings(None, &[CruiseLine::Celebrity, CruiseLine::Norwegian])
        );
        assert_eq!(read.to_json(), value);
        assert_eq!(
            Settings::default().to_json(),
            json!({"reminderDays": 7, "pausedLines": []})
        );
    }

    #[test]
    fn every_error_has_a_sentence_that_starts_with_a_capital_and_holds_no_input() {
        let errors = [
            SettingsError::NotAnObject,
            SettingsError::Missing("reminderDays"),
            SettingsError::UnknownField,
            SettingsError::WrongType("pausedLines"),
            SettingsError::ReminderDaysOutOfRange,
            SettingsError::UnsupportedLine,
            SettingsError::DuplicateLine(CruiseLine::Celebrity),
        ];
        for error in errors {
            let text = error.to_string();
            assert!(text.starts_with(char::is_uppercase), "{text}");
        }
        // The item written is the one read: the same functions in both directions.
        let written = settings(Some(4), &[CruiseLine::Celebrity]);
        assert_eq!(
            settings_from_item(settings_item(&written)).expect("Read"),
            written
        );
        let _: Value = written.to_json();
    }
}
