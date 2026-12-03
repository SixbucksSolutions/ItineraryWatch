//! The users' and identities' items (E0.7-T01-S02; D66, D92, D104): the `account` crate's
//! [`AccountStore`] over the same table, in `docs/history-table.md`'s layout.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A user** is at `USER#<uuid>`, `META`; **an identity** at `IDENTITY#<provider>|<its id>`,
//!   `META`, which holds the user's id and **is the only item that holds a provider's id**.
//! - **A user is made by two conditional puts**, each on `attribute_not_exists(pk)`: the user
//!   item, then the identity item last, as the commit point (D66). A call whose identity put is
//!   refused reads the identity back: when it points at another user, the call lost the race and
//!   deletes its own user item, with one `DeleteItem`, where it can; when it points at the call's
//!   own, the put landed and the SDK's retry of it was refused, and nothing is deleted.
//! - **A write to an existing user is a put of the whole item** on the condition that it exists
//!   and still holds the address and time zone that were read, so that it makes no user without an
//!   identity and loses no other write's field. It is read again and tried again, [`ATTEMPTS`]
//!   times at most. The store makes only `GetItem`, `PutItem`, `Query` and `DeleteItem` calls, so
//!   no role needs another (D47).
//! - **Every read is strongly consistent**, through the store's one helper.
//! - **A read refuses an item whose fields do not give back its own `pk` and `sk`**, or that has a
//!   field the type does not list. **No error text holds an address** (every `@` word is hidden,
//!   as for a watch) **or a provider's id**: an identity item's error names its key as
//!   `IDENTITY#..`, never as stored.

use std::collections::HashMap;

use account::{AccountStore, Identity, IdentityRecord, MadeUser, TimeZone, User, UserId};
use aws_sdk_dynamodb::types::AttributeValue;
use serde_json::{Map, Value};
use watch::EmailAddress;

use crate::{
    Condition, DynamoStore, META, StoreError, from_attribute, from_item, take_key, to_item,
};

/// The prefix of a user's partition key.
const USER: &str = "USER#";
/// The prefix of an identity's partition key.
const IDENTITY: &str = "IDENTITY#";

/// How many times a write to a user reads it and tries again when the user changed between its
/// read and its put.
const ATTEMPTS: usize = 4;

/// A user's item's partition key.
fn user_pk(id: &UserId) -> String {
    format!("{USER}{id}")
}

/// An identity's item's partition key: `IDENTITY#<provider>|<its id>`. **The one place a
/// provider's id is written into a key** (D104).
fn identity_pk(identity: &Identity) -> String {
    format!(
        "{IDENTITY}{}|{}",
        identity.provider().as_str(),
        identity.subject().expose()
    )
}

/// The condition of a put that makes an item: no item has its key.
fn absent() -> Condition {
    Condition {
        expression: "attribute_not_exists(pk)",
        names: Vec::new(),
        values: Vec::new(),
    }
}

/// A user read back from its item, refused unless its id gives back the item's keys.
fn user_from_item(item: HashMap<String, AttributeValue>) -> Result<User, StoreError> {
    from_item(item, |user: &User| {
        Ok((user_pk(user.id()), META.to_owned()))
    })
}

/// An identity record read back from its item, refused unless its fields give back the item's
/// keys. **Its errors never hold the item's `pk`, which holds a provider's id** (D104), nor any
/// text of the refused fields.
fn identity_from_item(
    mut item: HashMap<String, AttributeValue>,
) -> Result<IdentityRecord, StoreError> {
    let pk = take_key(&mut item, "pk");
    let sk = take_key(&mut item, "sk");
    let unreadable = |why: &str| StoreError::Unreadable {
        pk: format!("{IDENTITY}.."),
        sk: watch::hide_addresses(&sk),
        why: watch::hide_addresses(why),
    };
    // Neither an attribute's name nor serde's text is put in an error: either could echo a
    // provider's id from an item typed wrong by hand, such as one in `provider` or an unknown
    // field's name (D104).
    let fields = item
        .into_iter()
        .map(|(name, attribute)| {
            from_attribute(attribute)
                .map(|value| (name, value))
                .map_err(|_| unreadable("An attribute is of a type the store never writes"))
        })
        .collect::<Result<Map<String, Value>, _>>()?;
    let record: IdentityRecord = serde_json::from_value(Value::Object(fields))
        .map_err(|_| unreadable("Its attributes are not an identity's"))?;
    if (identity_pk(record.identity()), META.to_owned()) != (pk, sk.clone()) {
        return Err(unreadable("Its attributes do not give back its keys"));
    }
    Ok(record)
}

/// What a call that made `own` learns from the identity read back after its identity put was
/// refused. **Its own user**, when its put landed and was refused when the SDK sent it again, so
/// that its user item, which the identity points at, MUST NOT be deleted; **another call's**, which
/// won the race; or an error, when no identity is stored, as after one is deleted by hand.
fn after_refused_identity(own: User, stored: Option<UserId>) -> Result<MadeUser, StoreError> {
    match stored {
        Some(id) if id == *own.id() => Ok(MadeUser::Made(own)),
        Some(id) => Ok(MadeUser::Existing(id)),
        None => Err(StoreError::Dynamo(
            "An identity item was refused as present and is not stored".to_owned(),
        )),
    }
}

impl DynamoStore {
    /// The user an identity item points at, if the item exists: one `GetItem`.
    fn identity_user(&self, identity: &Identity) -> Result<Option<UserId>, StoreError> {
        self.get_item(&identity_pk(identity), META)?
            .map(|item| identity_from_item(item).map(|record| record.user_id()))
            .transpose()
    }

    /// The user `id`, if stored: one `GetItem`.
    fn read_user(&self, id: &UserId) -> Result<Option<User>, StoreError> {
        self.get_item(&user_pk(id), META)?
            .map(user_from_item)
            .transpose()
    }

    /// Reads the user `id`, makes `change` of it, and puts the whole item over the one read on the
    /// condition that it still holds the address and time zone that were read: `None` when no user
    /// is stored, and no put when `change` changes nothing. A condition that fails is a user
    /// changed since the read, so it is read again, up to [`ATTEMPTS`] times.
    fn update_user(
        &self,
        id: &UserId,
        change: impl Fn(&User) -> User,
    ) -> Result<Option<User>, StoreError> {
        for _ in 0..ATTEMPTS {
            let Some(read) = self.read_user(id)? else {
                return Ok(None);
            };
            let changed = change(&read);
            if changed == read {
                return Ok(Some(read));
            }
            let item = to_item(&changed, user_pk(id), META.to_owned())?;
            let email = AttributeValue::S(read.email().expose().to_owned());
            let condition = match read.time_zone() {
                Some(zone) => Condition {
                    expression: "attribute_exists(pk) AND #email = :email AND #timeZone = :timeZone",
                    names: vec![("#email", "email"), ("#timeZone", "timeZone")],
                    values: vec![
                        (":email", email),
                        (":timeZone", AttributeValue::S(zone.as_str().to_owned())),
                    ],
                },
                None => Condition {
                    expression: "attribute_exists(pk) AND #email = :email AND \
                                 (attribute_not_exists(#timeZone) OR attribute_type(#timeZone, :null))",
                    names: vec![("#email", "email"), ("#timeZone", "timeZone")],
                    values: vec![
                        (":email", email),
                        (":null", AttributeValue::S("NULL".to_owned())),
                    ],
                },
            };
            if self.put_item(item, Some(condition))? {
                return Ok(Some(changed));
            }
        }
        Err(StoreError::Dynamo(
            "A user changed again and again while it was written, and nothing was written"
                .to_owned(),
        ))
    }
}

impl AccountStore for DynamoStore {
    type Error = StoreError;

    fn user_for_identity(&self, identity: &Identity) -> Result<Option<User>, StoreError> {
        let Some(id) = self.identity_user(identity)? else {
            return Ok(None);
        };
        // The identity is written last, so an identity that exists has its user: a user missing
        // here is an item deleted by hand, which is told, never answered with no user.
        self.read_user(&id)?
            .map(Some)
            .ok_or(StoreError::Unreadable {
                pk: user_pk(&id),
                sk: META.to_owned(),
                why: "The user an identity points at is not stored".to_owned(),
            })
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, StoreError> {
        self.read_user(id)
    }

    fn make_user(
        &mut self,
        identity: &Identity,
        email: &EmailAddress,
    ) -> Result<MadeUser, StoreError> {
        if let Some(existing) = self.identity_user(identity)? {
            return Ok(MadeUser::Existing(existing));
        }
        let user = User::new(UserId::random(), email.clone(), None);
        let user_item = to_item(&user, user_pk(user.id()), META.to_owned())?;
        // A refused put of a new random id is this call's own put, landed and then refused when
        // the SDK sent it again, unless the item read back is another.
        if !self.put_item(user_item, Some(absent()))?
            && self.read_user(user.id())?.as_ref() != Some(&user)
        {
            return Err(StoreError::Dynamo(
                "A new user's id is already stored, and nothing was written".to_owned(),
            ));
        }
        // The identity item last: it is the commit point, and a user without one is never read.
        let record = IdentityRecord::new(identity.clone(), *user.id());
        let identity_item = to_item(&record, identity_pk(identity), META.to_owned())?;
        if self.put_item(identity_item, Some(absent()))? {
            return Ok(MadeUser::Made(user));
        }
        let own = *user.id();
        let made = after_refused_identity(user, self.identity_user(identity)?);
        if !matches!(made, Ok(MadeUser::Made(_))) {
            // This call's user item has no identity and nothing reads it; it is deleted where it
            // can be, and left, harmless, where it cannot.
            let _ = self.delete_item(user_pk(&own), META.to_owned());
        }
        made
    }

    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &EmailAddress,
    ) -> Result<Option<User>, StoreError> {
        self.update_user(id, |user| user.with_email(email.clone()))
    }

    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, StoreError> {
        self.update_user(id, |user| user.with_time_zone(time_zone.cloned()))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use account::{Identity, IdentityRecord, MadeUser, TimeZone, User, UserId};
    use aws_sdk_dynamodb::types::AttributeValue;
    use watch::EmailAddress;

    use super::{after_refused_identity, identity_from_item, identity_pk, user_from_item, user_pk};
    use crate::{META, StoreError, to_item};

    const CLERK_ID: &str = "user_2exampleAbC123xYz";

    fn identity() -> Identity {
        Identity::clerk(CLERK_ID).expect("An identity")
    }

    fn s(text: &str) -> AttributeValue {
        AttributeValue::S(text.to_owned())
    }

    fn user(zone: Option<&str>) -> User {
        User::new(
            UserId::random(),
            EmailAddress::new("one@example.com").expect("An address"),
            zone.map(|name| TimeZone::new(name).expect("A zone")),
        )
    }

    fn identity_item(user: UserId) -> HashMap<String, AttributeValue> {
        to_item(
            &IdentityRecord::new(identity(), user),
            identity_pk(&identity()),
            META.to_owned(),
        )
        .expect("An item")
    }

    #[test]
    fn the_keys_are_the_documented_ones() {
        let id = UserId::parse("3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13").expect("An id");
        assert_eq!(user_pk(&id), "USER#3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13");
        assert_eq!(
            identity_pk(&identity()),
            format!("IDENTITY#clerk|{CLERK_ID}")
        );
    }

    #[test]
    fn a_users_item_holds_its_fields_at_the_top_level_and_no_provider_id() {
        let zoned = user(Some("Europe/Lisbon"));
        let item = to_item(&zoned, user_pk(zoned.id()), META.to_owned()).expect("An item");
        assert_eq!(item.len(), 5);
        assert_eq!(item.get("pk"), Some(&s(&user_pk(zoned.id()))));
        assert_eq!(item.get("sk"), Some(&s("META")));
        assert_eq!(item.get("id"), Some(&s(&zoned.id().to_string())));
        assert_eq!(item.get("email"), Some(&s("one@example.com")));
        assert_eq!(item.get("timeZone"), Some(&s("Europe/Lisbon")));
        assert_eq!(user_from_item(item).expect("Read"), zoned);

        let plain = user(None);
        let item = to_item(&plain, user_pk(plain.id()), META.to_owned()).expect("An item");
        assert_eq!(item.get("timeZone"), Some(&AttributeValue::Null(true)));
        assert_eq!(user_from_item(item).expect("Read"), plain);
        // An absent time zone reads as none, as the table's other optional fields do.
        let mut item = to_item(&plain, user_pk(plain.id()), META.to_owned()).expect("An item");
        item.remove("timeZone");
        assert_eq!(user_from_item(item).expect("Read"), plain);
    }

    #[test]
    fn an_identitys_item_holds_the_users_id_and_is_read_back() {
        let id = UserId::random();
        let item = identity_item(id);
        assert_eq!(item.len(), 5);
        assert_eq!(
            item.get("pk"),
            Some(&s(&format!("IDENTITY#clerk|{CLERK_ID}")))
        );
        assert_eq!(item.get("sk"), Some(&s("META")));
        assert_eq!(item.get("provider"), Some(&s("clerk")));
        assert_eq!(item.get("subject"), Some(&s(CLERK_ID)));
        assert_eq!(item.get("userId"), Some(&s(&id.to_string())));
        let record = identity_from_item(item).expect("Read");
        assert_eq!(record.user_id(), id);
        assert_eq!(record.identity(), &identity());
    }

    #[test]
    fn a_user_item_that_breaks_a_rule_is_refused_and_its_error_holds_no_address() {
        let one = user(None);
        let two = user(None);
        // Its keys are another user's.
        let item = to_item(&one, user_pk(two.id()), META.to_owned()).expect("An item");
        let error = user_from_item(item).expect_err("Refused");
        assert!(error.to_string().contains("give the keys"), "{error}");
        assert!(!error.to_string().contains("example.com"), "{error}");
        // A field the type does not list.
        let mut item = to_item(&one, user_pk(one.id()), META.to_owned()).expect("An item");
        item.insert("clerkId".to_owned(), s("someone@example.com"));
        let error = user_from_item(item).expect_err("Refused");
        assert!(!error.to_string().contains("example.com"), "{error}");
        // An id that is not a version 4 UUID, and an address that is not one.
        for (name, value) in [
            ("id", "00000000-0000-0000-0000-000000000000"),
            ("email", "not an address@example.com"),
            ("timeZone", ""),
        ] {
            let mut item = to_item(&one, user_pk(one.id()), META.to_owned()).expect("An item");
            item.insert(name.to_owned(), s(value));
            let error = user_from_item(item).expect_err("Refused");
            assert!(!error.to_string().contains("example.com"), "{error}");
        }
    }

    #[test]
    fn an_identity_item_that_breaks_a_rule_is_refused_and_its_error_holds_no_provider_id() {
        let id = UserId::random();
        let mut refused: Vec<HashMap<String, AttributeValue>> = Vec::new();
        // Its subject is another's, so its fields do not give back its keys.
        let mut item = identity_item(id);
        item.insert("subject".to_owned(), s("user_2exampleOther"));
        refused.push(item);
        // Its provider is not one.
        let mut item = identity_item(id);
        item.insert("provider".to_owned(), s("other"));
        refused.push(item);
        // Its subject breaks the rule.
        let mut item = identity_item(id);
        item.insert("subject".to_owned(), s("user_2example#bad"));
        refused.push(item);
        // Its user's id is not a version 4 UUID, and a field is not one it lists.
        let mut item = identity_item(id);
        item.insert(
            "userId".to_owned(),
            s("00000000-0000-0000-0000-000000000000"),
        );
        refused.push(item);
        let mut item = identity_item(id);
        item.insert("extra".to_owned(), s(CLERK_ID));
        refused.push(item);
        // Its sort key is not META.
        let mut item = identity_item(id);
        item.insert("sk".to_owned(), s("OTHER"));
        refused.push(item);
        // A provider's id where the provider goes, and as an unknown field's name: serde's text
        // would echo either.
        let mut item = identity_item(id);
        item.insert("provider".to_owned(), s(CLERK_ID));
        refused.push(item);
        let mut item = identity_item(id);
        item.insert(CLERK_ID.to_owned(), s("x"));
        refused.push(item);
        // A field of a type the store never writes.
        let mut item = identity_item(id);
        item.insert(
            "subject".to_owned(),
            AttributeValue::Ss(vec![CLERK_ID.to_owned()]),
        );
        refused.push(item);
        for item in refused {
            let error = identity_from_item(item).expect_err("Refused");
            let text = format!("{error} {error:?}");
            assert!(!text.contains("2example"), "{text}");
            assert!(matches!(error, StoreError::Unreadable { .. }));
        }
    }

    #[test]
    fn a_refused_identity_put_deletes_nothing_the_identity_points_at() {
        let own = user(None);
        // The call's own put landed, and the SDK's retry of it was refused: the user is made.
        assert_eq!(
            after_refused_identity(own.clone(), Some(*own.id())).expect("Made"),
            MadeUser::Made(own.clone())
        );
        // Another call won the race: its user is given.
        let winner = UserId::random();
        assert_eq!(
            after_refused_identity(own.clone(), Some(winner)).expect("Found"),
            MadeUser::Existing(winner)
        );
        // No identity is stored after all: an error that holds no provider's id.
        let error = after_refused_identity(own, None).expect_err("Refused");
        assert!(!error.to_string().contains("2example"), "{error}");
    }
}
