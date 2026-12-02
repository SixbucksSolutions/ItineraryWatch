//! A search's attempts (E0.7-T01-S04, D104): the `history` crate's [`AttemptStore`] over the
//! table, at `SEARCH#<id>`, `ATTEMPT#<YYYY-MM-DD>` (docs/history-table.md, "A search's attempt").
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An attempt is put on the condition `attribute_not_exists(pk)`**, before the search is read:
//!   a failed condition writes nothing and is no error, and the stored attempt is read back and
//!   given to the caller. It is never written again, and the store makes no call but the history's
//!   four (`GetItem`, `PutItem`, `Query`, `DeleteItem`).
//! - **No history read picks it up**: its sort key begins with none of `CHECK#`, `LISTED#` and
//!   `CHANGE#`, which a unit test pins, and each of the history's reads of a search is a `Query` on
//!   one of those prefixes.
//! - **A read refuses an item whose fields do not give back its `pk` and `sk`**, as every other
//!   item's does.

use history::{Attempt, AttemptClaim, AttemptStore, SearchId};
use sailing::Date;

use crate::{Condition, DynamoStore, StoreError, from_item, search_pk, to_item};

/// The prefix of an attempt's sort key. **It MUST begin with none of the prefixes the history's
/// queries use**, `CHECK#`, `LISTED#` and `CHANGE#`.
const ATTEMPT: &str = "ATTEMPT#";

/// An attempt's sort key, `ATTEMPT#<YYYY-MM-DD>`.
fn attempt_sk(day: Date) -> String {
    format!("{ATTEMPT}{day}")
}

/// An attempt read back from its item, refused unless its fields give back the item's keys.
fn attempt_from_item(item: crate::Item) -> Result<Attempt, StoreError> {
    from_item(item, |attempt: &Attempt| {
        Ok((search_pk(&attempt.search), attempt_sk(attempt.day)))
    })
}

impl AttemptStore for DynamoStore {
    fn claim_attempt(&mut self, attempt: &Attempt) -> Result<AttemptClaim, StoreError> {
        let (pk, sk) = (search_pk(&attempt.search), attempt_sk(attempt.day));
        let item = to_item(attempt, pk.clone(), sk.clone())?;
        let condition = Condition {
            expression: "attribute_not_exists(pk)",
            names: Vec::new(),
            values: Vec::new(),
        };
        if self.put_item(item, Some(condition))? {
            return Ok(AttemptClaim::Claimed);
        }
        let stored = self.get_item(&pk, &sk)?.ok_or_else(|| {
            StoreError::Dynamo("An attempted day's item is not stored".to_owned())
        })?;
        Ok(AttemptClaim::AlreadyAttempted(attempt_from_item(stored)?))
    }

    fn attempt(&self, search: &SearchId, day: Date) -> Result<Option<Attempt>, StoreError> {
        self.get_item(&search_pk(search), &attempt_sk(day))?
            .map(attempt_from_item)
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use aws_sdk_dynamodb::types::AttributeValue;
    use history::{Attempt, SearchId, UtcSeconds};
    use sailing::{CruiseLine, Date};

    use super::{ATTEMPT, attempt_from_item, attempt_sk};
    use crate::{CHANGE, CHECK, LISTED, META, StoreError, search_pk, to_item};

    fn attempt() -> Attempt {
        Attempt {
            search: SearchId::new("abc").expect("An id"),
            day: "2026-12-03".parse::<Date>().expect("A date"),
            cruise_line: CruiseLine::Norwegian,
            claimed_at: UtcSeconds(1_796_292_000),
        }
    }

    #[test]
    fn the_attempt_key_is_picked_up_by_none_of_the_historys_prefix_queries() {
        for prefix in [CHECK, LISTED, CHANGE] {
            assert!(
                !ATTEMPT.starts_with(prefix),
                "{ATTEMPT} begins with {prefix}"
            );
        }
        assert!(!ATTEMPT.starts_with(META));
    }

    #[test]
    fn an_attempt_is_stored_under_its_search_and_day_with_the_documented_attributes() {
        let attempt = attempt();
        let item = to_item(
            &attempt,
            search_pk(&attempt.search),
            attempt_sk(attempt.day),
        )
        .expect("An item");
        let text = |name: &str| match item.get(name) {
            Some(AttributeValue::S(text)) => text.clone(),
            other => panic!("{name} is {other:?}"),
        };
        assert_eq!(text("pk"), "SEARCH#abc");
        assert_eq!(text("sk"), "ATTEMPT#2026-12-03");
        assert_eq!(text("search"), "abc");
        assert_eq!(text("day"), "2026-12-03");
        assert_eq!(text("cruiseLine"), "norwegian");
        assert_eq!(
            item.get("claimedAt"),
            Some(&AttributeValue::N("1796292000".to_owned()))
        );
        assert_eq!(item.len(), 6);
        assert_eq!(attempt_from_item(item).expect("It reads back"), attempt);
    }

    #[test]
    fn an_attempt_whose_fields_disagree_with_its_keys_or_hold_another_is_unreadable() {
        let attempt = attempt();
        let moved = to_item(
            &attempt,
            search_pk(&attempt.search),
            attempt_sk("2026-12-04".parse().expect("A date")),
        )
        .expect("An item");
        assert!(matches!(
            attempt_from_item(moved),
            Err(StoreError::Unreadable { .. })
        ));
        let mut extra = to_item(
            &attempt,
            search_pk(&attempt.search),
            attempt_sk(attempt.day),
        )
        .expect("An item");
        extra.insert("finished".to_owned(), AttributeValue::Bool(true));
        assert!(matches!(
            attempt_from_item(extra),
            Err(StoreError::Unreadable { .. })
        ));
    }
}
