//! A sailing's id (E0.8-T06-S01; D104, D108, D140, D141, D143): a random `UUIDv4`, made once, the
//! first time a search lists the sailing, and never changed after.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A sailing's id is two items** (docs/history-table.md, "A sailing's id and its lookup"): the
//!   id item, beside the sailing's versions, naming the id; and the lookup, under the id, naming
//!   the sailing's key. A store gives their reads ([`SailingIds`]) and their writes
//!   ([`SailingIdStore`]), each one call; **the protocol over them is written once, here**:
//!   [`ensure_sailing_id`] makes an id, and [`sailing_by_id`] finds a sailing by one.
//! - **Exactly one id a sailing, by D104's identity pattern, the id item the commit point**: the id
//!   item is read consistently, and used if it is there; otherwise a random `UUIDv4` is made, its
//!   lookup put on the condition that no lookup holds the id, then the id item on the condition
//!   that no id item is stored for the sailing. **A writer whose id item is refused reads it
//!   again**: its own id is a put that landed and was refused when the SDK sent it again, and is
//!   kept; another's is the race lost, and the writer deletes its own lookup, its failure
//!   ignored, and uses the winner's id.
//! - **A lookup MAY be left over**, by a writer cut off before its id item, or one whose delete
//!   failed. **It MUST NOT resolve**: [`sailing_by_id`] answers a sailing only when the id item of
//!   the key the lookup names holds the same id.
//! - **An id MUST NOT be derived from the sailing's line, ship or date** (D140, 1). It is
//!   [`Uuid::new_v4`], from the operating system's random source.
//! - **Every id a store reads back from a table MUST be checked by the one `UUIDv4` parser D108
//!   names**, `watch::parse_uuid_v4`, which the `store` crate calls; this crate, which `watch`
//!   depends on, holds only ids it made or a store checked.

use sailing::SailingKey;
use uuid::Uuid;

use crate::Store;

/// The reads of a sailing's id: [`SailingIds::sailing_id`] by the sailing's key, and
/// [`SailingIds::sailing_lookup`] by the id. **Both MUST be strongly consistent reads**, since
/// [`ensure_sailing_id`] reads back what it wrote, and the race it settles is decided by them.
pub trait SailingIds: Store {
    /// The id the sailing's id item names, if one is stored.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item is not an id item of `key`.
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, Self::Error>;

    /// The sailing key the lookup of `id` names, if one is stored. **It MAY be a leftover**, which
    /// no id item names: [`sailing_by_id`] is the read by id that a caller MUST use.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item is not a lookup of `id`.
    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, Self::Error>;
}

/// The writes of a sailing's id, each one call, which only [`ensure_sailing_id`] makes.
pub trait SailingIdStore: SailingIds {
    /// Puts the lookup of `id`, naming `key`, on the condition that no lookup is stored for `id`:
    /// `Ok(false)`, writing nothing, when one is.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, Self::Error>;

    /// Puts the id item of `key`, naming `id`, on the condition that no id item is stored for
    /// `key`: `Ok(false)`, writing nothing, when one is.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, Self::Error>;

    /// Deletes the lookup of `id`, with no condition: deleting one that is not there does nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), Self::Error>;

    /// The store's error for a sailing whose id [`ensure_sailing_id`] could not settle: a new id's
    /// lookup already held by another sailing, or an id item refused as present and then not
    /// found. Neither happens unless an item is changed by hand, or two random ids collide.
    fn unsettled_sailing_id(key: &SailingKey) -> Self::Error;
}

/// The sailing's id, and whether this call made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnsuredId {
    /// The id was stored before, or another writer made it while this call raced it.
    Found(Uuid),
    /// This call made the id.
    Made(Uuid),
}

impl EnsuredId {
    /// The id, found or made.
    #[must_use]
    pub const fn id(self) -> Uuid {
        match self {
            Self::Found(id) | Self::Made(id) => id,
        }
    }
}

/// The sailing's one id: read, or made by D104's identity pattern (the module's rustdoc). Every
/// step is safe to repeat, and the id, once its id item is stored, never changes.
///
/// # Errors
///
/// When the store fails, and [`SailingIdStore::unsettled_sailing_id`] when the id cannot be
/// settled. Either way the id item is either stored, whole, or not at all, and the next call
/// settles it.
pub fn ensure_sailing_id<S: SailingIdStore + ?Sized>(
    store: &mut S,
    key: &SailingKey,
) -> Result<EnsuredId, S::Error> {
    if let Some(id) = store.sailing_id(key)? {
        return Ok(EnsuredId::Found(id));
    }
    let own = Uuid::new_v4();
    // A refused lookup of a new random id is this call's own put, landed and refused when the SDK
    // sent it again, unless it names another sailing.
    if !store.put_sailing_lookup(own, key)? && store.sailing_lookup(own)?.as_ref() != Some(key) {
        return Err(S::unsettled_sailing_id(key));
    }
    // The id item last: it is the commit point, and a lookup without one never resolves.
    if store.put_sailing_id(key, own)? {
        return Ok(EnsuredId::Made(own));
    }
    match store.sailing_id(key)? {
        // This call's put landed, and the SDK's retry of it was refused: nothing is deleted.
        Some(stored) if stored == own => Ok(EnsuredId::Made(own)),
        Some(winner) => {
            // The race lost: this call's lookup names an id no id item names, and is deleted where
            // it can be, and left, harmless, where it cannot.
            let _ = store.delete_sailing_lookup(own);
            Ok(EnsuredId::Found(winner))
        }
        None => Err(S::unsettled_sailing_id(key)),
    }
}

/// The sailing whose id is `id`, or `None`: **only when the lookup of `id` names a sailing whose id
/// item names `id` too**, so that a lookup left over by a writer that lost, or was cut off, never
/// resolves.
///
/// # Errors
///
/// When the store cannot be read, or an item is not what its key says.
pub fn sailing_by_id<S: SailingIds + ?Sized>(
    store: &S,
    id: Uuid,
) -> Result<Option<SailingKey>, S::Error> {
    let Some(key) = store.sailing_lookup(id)? else {
        return Ok(None);
    };
    Ok((store.sailing_id(&key)? == Some(id)).then_some(key))
}

#[cfg(test)]
mod tests {
    use sailing::{CruiseLine, Date, SailingKey};
    use uuid::Uuid;

    use super::{EnsuredId, SailingIdStore, SailingIds, ensure_sailing_id, sailing_by_id};
    use crate::{IdRace, MemoryError, MemoryStore};

    fn key(ship: &str) -> SailingKey {
        SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure: Date::new(2028, 1, 17).expect("A real date"),
        }
    }

    fn is_v4(id: Uuid) -> bool {
        id.get_version() == Some(uuid::Version::Random)
            && id.get_variant() == uuid::Variant::RFC4122
    }

    #[test]
    fn a_first_writer_makes_a_random_uuidv4_and_the_next_finds_it() {
        let mut store = MemoryStore::new();
        let made = ensure_sailing_id(&mut store, &key("Celebrity Eclipse")).expect("Made");
        let EnsuredId::Made(id) = made else {
            panic!("The first writer makes the id: {made:?}");
        };
        assert!(is_v4(id), "{id}");
        assert_eq!(
            ensure_sailing_id(&mut store, &key("Celebrity Eclipse")).expect("Found"),
            EnsuredId::Found(id)
        );
        assert_eq!(
            sailing_by_id(&store, id).expect("Readable"),
            Some(key("Celebrity Eclipse"))
        );
        let other = ensure_sailing_id(&mut store, &key("Celebrity Beyond")).expect("Made");
        assert_ne!(other.id(), id, "Each sailing has its own id");
    }

    #[test]
    fn two_first_writers_racing_on_one_sailing_end_with_one_id() {
        let mut store = MemoryStore::new();
        // The rival runs the whole protocol between this writer's lookup and its id item.
        store.race_next_sailing_id(IdRace::Rival);
        let ours = ensure_sailing_id(&mut store, &key("Celebrity Eclipse")).expect("Settled");
        let EnsuredId::Found(winner) = ours else {
            panic!("The writer that lost uses the winner's id: {ours:?}");
        };
        assert_eq!(
            store
                .sailing_id(&key("Celebrity Eclipse"))
                .expect("Readable"),
            Some(winner)
        );
        // The loser's lookup is deleted: the one lookup left is the winner's.
        let lookups = store.sailing_lookups();
        assert_eq!(lookups.len(), 1, "{lookups:?}");
        assert_eq!(lookups.get(&winner), Some(&key("Celebrity Eclipse")));
        assert_eq!(
            ensure_sailing_id(&mut store, &key("Celebrity Eclipse")).expect("Found"),
            EnsuredId::Found(winner)
        );
    }

    #[test]
    fn a_landed_id_item_refused_on_its_retry_is_kept_and_its_lookup_too() {
        let mut store = MemoryStore::new();
        store.race_next_sailing_id(IdRace::Echo);
        let made = ensure_sailing_id(&mut store, &key("Celebrity Eclipse")).expect("Settled");
        let EnsuredId::Made(id) = made else {
            panic!("A retry refused is this writer's own id: {made:?}");
        };
        assert_eq!(
            sailing_by_id(&store, id).expect("Readable"),
            Some(key("Celebrity Eclipse"))
        );
        assert_eq!(store.sailing_lookups().len(), 1);
    }

    #[test]
    fn a_leftover_lookup_never_resolves() {
        let mut store = MemoryStore::new();
        let id = ensure_sailing_id(&mut store, &key("Celebrity Eclipse"))
            .expect("Made")
            .id();
        // A writer cut off after its lookup, before its id item.
        let leftover = Uuid::new_v4();
        assert!(
            store
                .put_sailing_lookup(leftover, &key("Celebrity Eclipse"))
                .expect("Put")
        );
        assert_eq!(sailing_by_id(&store, leftover).expect("Readable"), None);
        assert_eq!(
            sailing_by_id(&store, id).expect("Readable"),
            Some(key("Celebrity Eclipse"))
        );
        // A lookup of a sailing with no id item, and an id no lookup holds.
        let orphan = Uuid::new_v4();
        assert!(
            store
                .put_sailing_lookup(orphan, &key("Celebrity Beyond"))
                .expect("Put")
        );
        assert_eq!(sailing_by_id(&store, orphan).expect("Readable"), None);
        assert_eq!(
            sailing_by_id(&store, Uuid::new_v4()).expect("Readable"),
            None
        );
    }

    #[test]
    fn a_writer_cut_off_before_its_id_item_is_finished_by_the_next() {
        let mut store = MemoryStore::new();
        store.cut_off_after(1);
        assert_eq!(
            ensure_sailing_id(&mut store, &key("Celebrity Eclipse")),
            Err(MemoryError::CutOff)
        );
        store.reconnect();
        let id = ensure_sailing_id(&mut store, &key("Celebrity Eclipse"))
            .expect("Made")
            .id();
        let lookups = store.sailing_lookups();
        assert_eq!(lookups.len(), 2, "The cut-off writer's lookup is left over");
        for (lookup, named) in lookups {
            assert_eq!(named, key("Celebrity Eclipse"));
            let resolves = sailing_by_id(&store, lookup).expect("Readable").is_some();
            assert_eq!(resolves, lookup == id, "{lookup}");
        }
    }

    #[test]
    fn an_id_that_cannot_be_settled_is_the_stores_error() {
        let mut store = MemoryStore::new();
        // Another sailing's lookup under the id this writer makes cannot be arranged with a
        // random id, so the refused-then-missing id item stands in: the id item is deleted
        // between the put refused and the read again.
        store.race_next_sailing_id(IdRace::Vanish);
        assert_eq!(
            ensure_sailing_id(&mut store, &key("Celebrity Eclipse")),
            Err(MemoryError::SailingIdUnsettled)
        );
        assert_eq!(
            MemoryStore::unsettled_sailing_id(&key("Celebrity Eclipse")),
            MemoryError::SailingIdUnsettled
        );
    }
}
