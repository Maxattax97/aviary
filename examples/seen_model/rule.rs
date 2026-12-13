//! Rust model of the guarded UPDATE in Storage::mark_operator_seen.
//! Zero represents SQL NULL for a record that has never been marked.
pub(crate) const LIMIT: u8 = 4;

pub(crate) fn mark<T: Copy + Ord + From<u8>>(current: T, seen: T, incoming: T) -> Option<T> {
    (T::from(1)..=current)
        .contains(&incoming)
        .then_some(seen.max(incoming))
}
