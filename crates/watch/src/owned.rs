//! An owned watch and the writes the API makes of it (E0.7-T01-S03, D104).

use uuid::Uuid;

use crate::{Audience, RecordError, Search, Watch, WatchId, WatchStore};

/// A watch that belongs to a user: an [`Audience::Owner`] watch, whose id is a `UUIDv4`.
///
/// **Only an owned watch is written by code** (D104): a v0.6 watch is Terry's, put by hand, so
/// the writes of [`OwnedWatchStore`] take this type, and a v0.6 watch cannot be handed to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedWatch {
    watch: Watch,
    owner: Uuid,
}

impl OwnedWatch {
    /// An owned watch, checked as [`Watch::new`] checks it.
    ///
    /// # Errors
    ///
    /// A [`RecordError`] when the title is empty, there is no search or two for one line, `owner`
    /// is not a `UUIDv4`, or `id` is not a `UUIDv4` in lowercase with hyphens, such as one from
    /// [`WatchId::random`].
    pub fn new(
        id: WatchId,
        owner: Uuid,
        title: impl Into<String>,
        searches: Vec<Search>,
    ) -> Result<Self, RecordError> {
        Watch::new(id, title, searches, Audience::Owner(owner)).map(|watch| Self { watch, owner })
    }

    /// The watch.
    #[must_use]
    pub const fn watch(&self) -> &Watch {
        &self.watch
    }

    /// The watch's owner: the user whose watch it is.
    #[must_use]
    pub const fn owner(&self) -> Uuid {
        self.owner
    }

    /// The watch's id.
    #[must_use]
    pub const fn id(&self) -> &WatchId {
        self.watch.id()
    }

    /// The watch, whole.
    #[must_use]
    pub fn into_watch(self) -> Watch {
        self.watch
    }
}

impl TryFrom<Watch> for OwnedWatch {
    type Error = Watch;

    /// The watch as an owned one, or the watch itself back when it is a v0.6 watch.
    fn try_from(watch: Watch) -> Result<Self, Watch> {
        match watch.owner() {
            Some(owner) => Ok(Self { watch, owner }),
            None => Err(watch),
        }
    }
}

/// What a conditional write of a watch did.
///
/// **It never says whether another user's watch exists**: [`WatchWrite::NotTheCallers`] is one
/// answer for a watch that is not stored, one that is another user's, and a v0.6 watch, so that
/// the API answers 404 for each, never 403 (D104).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchWrite {
    /// The watch was written, or deleted.
    Done,
    /// Nothing was written: no watch of the caller's has the id.
    NotTheCallers,
}

/// The writes of a watch for the API, and the read of one watch by its id (E0.7-T01-S03).
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **A write is conditional**, so that a caller can make a watch, or replace or delete their own,
///   and never another's: a put only makes a watch, under a key nothing holds, **and its id MUST
///   be one the API made** ([`WatchId::random`]), never one a caller chose; a replace and a delete
///   succeed only when the stored watch has the caller as its owner. So no route can make a watch
///   at an id a caller chose, or tell a free id from another's.
/// - **A failed condition is [`WatchWrite::NotTheCallers`], told apart from a store error**, and
///   writes nothing.
/// - **The read is strongly consistent**, as every read of a [`WatchStore`] is.
/// - **No method returns, and no error holds, an email address in text** (D92).
pub trait OwnedWatchStore: WatchStore {
    /// The watch with `id` when it is stored and `owner`'s; `None` when none is stored, another's
    /// is, or it is a v0.6 watch, so that a caller cannot tell which.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the owner's item cannot be read as a watch.
    fn owned_watch(&self, owner: Uuid, id: &WatchId) -> Result<Option<OwnedWatch>, Self::Error>;

    /// Makes the watch, on the condition that no item has its key. **Its id MUST be one the API
    /// made** ([`WatchId::random`]); a refusal ([`WatchWrite::NotTheCallers`]) is then a UUID
    /// collision, never another user's watch.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, Self::Error>;

    /// Replaces the stored watch, whole, on the condition that it exists and its owner is
    /// `watch`'s; [`WatchWrite::NotTheCallers`] for a key nothing holds, another user's watch and
    /// a v0.6 watch alike.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn replace_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, Self::Error>;

    /// Deletes the watch with `id`, on the condition that its owner is `owner`.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn delete_owned_watch(&mut self, owner: Uuid, id: &WatchId) -> Result<WatchWrite, Self::Error>;
}
