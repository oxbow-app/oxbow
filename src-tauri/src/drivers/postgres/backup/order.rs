use std::collections::{HashMap, HashSet};

/// Puts `items` (each with its id) in an order where every item comes after the ones it reads.
/// `reads` holds `(item, the item it reads)` pairs; pairs that name an id outside `items` are ignored.
/// Items keep their given order wherever the dependencies allow, and items caught in a cycle (which the
/// server does not let views form) come last, in their given order.
pub(super) fn after_dependencies<T>(items: Vec<(u32, T)>, reads: &[(u32, u32)]) -> Vec<T> {
    let known: HashSet<u32> = items.iter().map(|(id, _)| *id).collect();
    let mut waiting_on: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (item, read) in reads {
        if known.contains(item) && known.contains(read) && item != read {
            waiting_on.entry(*item).or_default().insert(*read);
        }
    }

    let mut ordered = Vec::with_capacity(items.len());
    let mut placed: HashSet<u32> = HashSet::new();
    let mut pending = items;
    while !pending.is_empty() {
        let (ready, blocked): (Vec<_>, Vec<_>) = pending.into_iter().partition(|(id, _)| {
            waiting_on
                .get(id)
                .is_none_or(|reads| reads.iter().all(|read| placed.contains(read)))
        });
        if ready.is_empty() {
            ordered.extend(blocked.into_iter().map(|(_, item)| item));
            break;
        }
        for (id, item) in ready {
            placed.insert(id);
            ordered.push(item);
        }
        pending = blocked;
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_comes_after_the_views_it_reads() {
        let views = vec![(1, "top"), (2, "middle"), (3, "base")];

        let ordered = after_dependencies(views, &[(1, 2), (2, 3)]);

        assert_eq!(ordered, ["base", "middle", "top"]);
    }

    #[test]
    fn independent_views_keep_their_order() {
        let views = vec![(1, "a"), (2, "b"), (3, "c")];

        let ordered = after_dependencies(views, &[(1, 99)]);

        assert_eq!(ordered, ["a", "b", "c"]);
    }

    #[test]
    fn views_in_a_cycle_are_still_all_there() {
        let views = vec![(1, "a"), (2, "b"), (3, "c")];

        let ordered = after_dependencies(views, &[(1, 2), (2, 1)]);

        assert_eq!(ordered, ["c", "a", "b"]);
    }
}
