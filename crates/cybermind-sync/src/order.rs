//! Keys that sort items. There is always room for another one between two, so
//! putting an item somewhere changes only that item.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = DIGITS.len();
/// Longer keys are replaced by shorter ones the next time.
const LONG: usize = 100;
const MAX: usize = 200;
/// Digits of a tag.
const TAG: usize = 3;

/// Whether something can be put before and after the key.
pub fn is_valid(key: &str) -> bool {
    let digits = key.bytes().all(|byte| DIGITS.contains(&byte));
    digits && !key.is_empty() && key.len() <= MAX && !key.ends_with('0')
}

fn value(digit: u8) -> usize {
    DIGITS.iter().position(|d| *d == digit).unwrap_or(0)
}

/// A beginning for keys between `low` and `high`: whatever follows it, the key
/// stays between them.
fn room(low: &str, high: Option<&str>) -> String {
    let mut found = String::new();
    // Until it differs from `high`.
    let mut limit = high.map(str::as_bytes);
    for index in 0.. {
        let digit = |key: &[u8]| key.get(index).map_or(0, |digit| value(*digit));
        let least = digit(low.as_bytes());
        let most = limit.map_or(BASE, digit);
        if most > least + 1 {
            let middle = match (low.is_empty(), high) {
                (_, None) => least + 1,
                (true, Some(_)) => most - 1,
                (false, Some(_)) => (least + most) / 2,
            };
            found.push(DIGITS[middle] as char);
            break;
        }
        found.push(DIGITS[least] as char);
        limit = limit.filter(|_| most == least);
    }
    found
}

/// Marks the keys that one copy makes.
pub fn tag(client: u64) -> String {
    let places = (0..TAG as u32).map(|place| BASE.pow(place) as u64);
    let digits = places.map(|place| DIGITS[(client / place % BASE as u64) as usize]);
    digits.map(char::from).collect()
}

/// The part of a key up to its last tag, if it is ours. Something must follow
/// the tag, or nothing would fit between it and the key.
fn run<'a>(key: &'a str, tag: &str) -> Option<&'a str> {
    let at = key.get(..key.len().checked_sub(1)?)?.rfind(tag)?;
    Some(&key[..at + tag.len()])
}

/// A beginning for new keys between `low` and `high`.
///
/// Whoever begins somewhere puts their tag into the key, and what they insert
/// right after or before it keeps the part up to the tag. So it stays together
/// when someone else inserts at the same point.
fn start(low: &str, high: Option<&str>, tag: &str) -> String {
    let high_run = high.and_then(|high| run(high, tag));
    match (run(low, tag), high_run, high) {
        (Some(run), ..) if high.is_none_or(|high| !high.starts_with(run)) => {
            format!("{run}{}", room(&low[run.len()..], None))
        }
        (_, Some(run), Some(high)) if !low.starts_with(run) => {
            format!("{run}{}", room("", Some(&high[run.len()..])))
        }
        _ => format!("{}{tag}{}", room(low, high), room("", None)),
    }
}

/// `count` keys in order between two others.
fn between(low: &str, high: Option<&str>, count: usize, tag: &str) -> Vec<String> {
    if count == 0 {
        return Vec::new();
    }
    let start = start(low, high, tag);
    let mut width = 0;
    while BASE.pow(width) < count {
        width += 1;
    }
    let number = |index: usize| {
        let digits = (0..width).rev();
        digits.map(move |place| DIGITS[index / BASE.pow(place) % BASE] as char)
    };
    // Not a zero, or nothing would fit before it.
    let end = (width > 0).then_some('1');
    (0..count)
        .map(|index| start.chars().chain(number(index)).chain(end).collect())
        .collect()
}

/// Finds keys for items in a new order. `known` holds the key and id of those
/// that have one; equal keys are sorted by id. Returns the keys to change,
/// which are as few as possible. `tag` is that of this copy.
pub fn arrange(known: &[Option<(&str, u64)>], tag: &str) -> Vec<Option<String>> {
    let stays = longest_rising(known);
    let mut changed = Vec::with_capacity(known.len());
    let mut low = "";
    // How many before the next one that stays need a key.
    let mut waiting = 0;
    for (item, stays) in known.iter().zip(stays) {
        let kept = item.filter(|_| stays).map(|(key, _)| key);
        match kept {
            // Nothing fits between equal keys, so the second one changes too.
            Some(key) if waiting == 0 || key > low => {
                let keys = between(low, Some(key), waiting, tag);
                changed.extend(keys.into_iter().map(Some));
                changed.push(None);
                (low, waiting) = (key, 0);
            }
            _ => waiting += 1,
        }
    }
    let keys = between(low, None, waiting, tag);
    changed.extend(keys.into_iter().map(Some));
    let is_long = |key: &Option<String>| key.as_ref().is_some_and(|key| key.len() > LONG);
    if changed.iter().any(is_long) {
        let all = between("", None, known.len(), tag);
        return all.into_iter().map(Some).collect();
    }
    changed
}

/// Marks the most items that are in order already.
fn longest_rising(known: &[Option<(&str, u64)>]) -> Vec<bool> {
    // The last item of the best row of each length, and what came before it.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; known.len()];
    for (index, item) in known.iter().enumerate() {
        if item.is_none() {
            continue;
        }
        let length = ends.partition_point(|end| known[*end] < *item);
        before[index] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length < ends.len() {
            ends[length] = index;
        } else {
            ends.push(index);
        }
    }
    let mut marked = vec![false; known.len()];
    let mut next = ends.last().copied();
    while let Some(index) = next {
        marked[index] = true;
        next = before[index];
    }
    marked
}

#[cfg(test)]
mod tests {
    use cybermind_core::ids::Random;

    use super::*;

    const MINE: &str = "abc";

    /// Applies `arrange` to a list of ids that have keys or not.
    fn put(list: &mut [(Option<String>, u64)], tag: &str) -> usize {
        let known: Vec<_> = list
            .iter()
            .map(|(key, id)| Some((key.as_deref()?, *id)))
            .collect();
        let changed = arrange(&known, tag);
        let count = changed.iter().flatten().count();
        for (item, key) in list.iter_mut().zip(changed) {
            item.0 = key.or(item.0.take());
        }
        assert!(list.is_sorted(), "{list:?}");
        assert!(
            list.iter()
                .flat_map(|(key, _)| key)
                .all(|key| is_valid(key))
        );
        count
    }

    #[test]
    fn keys_follow_any_order_and_few_change() {
        let mut random = Random::new(1);
        let mut list: Vec<_> = (0..500).map(|id| (None, id)).collect();
        assert_eq!(put(&mut list, MINE), 500);
        assert_eq!(put(&mut list, MINE), 0);
        for id in 500..1000 {
            let from = random.number() as usize % list.len();
            let item = list.remove(from);
            list.insert(random.number() as usize % (list.len() + 1), item);
            list.insert(random.number() as usize % (list.len() + 1), (None, id));
            assert!(put(&mut list, MINE) <= 2);
        }
        list.reverse();
        put(&mut list, MINE);
    }

    #[test]
    fn there_is_always_room_in_the_same_place() {
        for place in [0, 1, 2] {
            let mut list = vec![(None, 0), (None, 1)];
            put(&mut list, MINE);
            for id in 2..800 {
                list.insert(place.min(list.len()), (None, id));
                put(&mut list, MINE);
            }
        }
    }

    /// A key can end with a tag by chance, for example `z0z` and then `0z`.
    #[test]
    fn a_tag_at_the_end_of_a_key_leaves_room() {
        for tag in ["111", "z0z", "y0y", "010"] {
            for place in [0, 1, 2] {
                let mut list = vec![(None, 0), (None, 1)];
                for id in 2..100 {
                    list.insert(place, (None, id));
                    put(&mut list, tag);
                }
            }
        }
    }

    #[test]
    fn equal_keys_make_room_when_needed() {
        let key = |key: &str| Some(key.to_owned());
        let mut list = vec![(key("V"), 1), (key("V"), 2), (key("V"), 3), (key("W"), 4)];
        assert_eq!(put(&mut list, MINE), 0);
        list.insert(1, (None, 9));
        assert_eq!(put(&mut list, MINE), 3);
    }

    /// Inserts ten items one by one, and returns them.
    fn insert_all(
        start: &[(Option<String>, u64)],
        at: usize,
        step: usize,
        first_id: u64,
        tag: &str,
    ) -> Vec<(Option<String>, u64)> {
        let mut list = start.to_vec();
        for number in 0..10 {
            list.insert(at + step * number, (None, first_id + number as u64));
            put(&mut list, tag);
        }
        list.retain(|(_, id)| *id >= first_id);
        list
    }

    #[test]
    fn runs_of_two_people_do_not_mix() {
        let mut start = vec![(None, 0), (None, 1), (None, 2)];
        put(&mut start, MINE);
        // One of them made the items that are there, or someone else did.
        let people = [(1, ["xyz", "yyy"]), (3, ["xyz", MINE]), (0, [MINE, "xyz"])];
        for (at, [ann, bob]) in people {
            // Forwards, and always at the same place.
            for step in [1, 0] {
                let mut all = start.clone();
                all.extend(insert_all(&start, at, step, 100, ann));
                all.extend(insert_all(&start, at, step, 200, bob));
                all.sort();
                let mut order: Vec<u64> = all.iter().map(|(_, id)| id / 100).collect();
                order.retain(|person| *person > 0);
                order.dedup();
                assert_eq!(order.len(), 2, "{all:?}");
            }
        }
    }

    #[test]
    fn refuses_keys_without_room_around_them() {
        for bad in ["", "0", "V0", "a b", "ä", &"1".repeat(MAX + 1)] {
            assert!(!is_valid(bad), "{bad}");
        }
    }
}
