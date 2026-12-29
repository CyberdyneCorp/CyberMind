//! Keys that sort items. There is always room for another one between two, so
//! putting an item somewhere changes only that item.

use cybermind_core::ids::Random;

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = DIGITS.len();
/// Longer keys are replaced by shorter ones the next time.
const LONG: usize = 100;
const MAX: usize = 200;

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

/// `count` keys in order between two others. Keys that two people make for the
/// same place at once differ, and those of one person stay together.
fn between(low: &str, high: Option<&str>, count: usize, random: &mut Random) -> Vec<String> {
    if count == 0 {
        return Vec::new();
    }
    let mut start = room(low, high);
    let mut digit = |from: usize| {
        let chosen = from + (random.number() % (BASE - from) as u64) as usize;
        DIGITS[chosen] as char
    };
    start.push(digit(0));
    // Not a zero, or nothing would fit before it.
    let end = digit(1);
    let mut width = 0;
    while BASE.pow(width) < count {
        width += 1;
    }
    let number = |index: usize| {
        let digits = (0..width).rev();
        digits.map(move |place| DIGITS[index / BASE.pow(place) % BASE] as char)
    };
    (0..count)
        .map(|index| start.chars().chain(number(index)).chain([end]).collect())
        .collect()
}

/// Finds keys for items in a new order. `known` holds the key and id of those
/// that have one; equal keys are sorted by id. Returns the keys to change,
/// which are as few as possible.
pub fn arrange(known: &[Option<(&str, u64)>], random: &mut Random) -> Vec<Option<String>> {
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
                let keys = between(low, Some(key), waiting, random);
                changed.extend(keys.into_iter().map(Some));
                changed.push(None);
                (low, waiting) = (key, 0);
            }
            _ => waiting += 1,
        }
    }
    let keys = between(low, None, waiting, random);
    changed.extend(keys.into_iter().map(Some));
    let is_long = |key: &Option<String>| key.as_ref().is_some_and(|key| key.len() > LONG);
    if changed.iter().any(is_long) {
        let all = between("", None, known.len(), random);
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
    use super::*;

    /// Applies `arrange` to a list of ids that have keys or not.
    fn put(list: &mut [(Option<String>, u64)], random: &mut Random) -> usize {
        let known: Vec<_> = list
            .iter()
            .map(|(key, id)| Some((key.as_deref()?, *id)))
            .collect();
        let changed = arrange(&known, random);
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
        assert_eq!(put(&mut list, &mut random), 500);
        assert_eq!(put(&mut list, &mut random), 0);
        for id in 500..1000 {
            let from = random.number() as usize % list.len();
            let item = list.remove(from);
            list.insert(random.number() as usize % (list.len() + 1), item);
            list.insert(random.number() as usize % (list.len() + 1), (None, id));
            assert!(put(&mut list, &mut random) <= 2);
        }
        list.reverse();
        put(&mut list, &mut random);
    }

    #[test]
    fn there_is_always_room_in_the_same_place() {
        for place in [0, 1, 2] {
            let mut random = Random::new(2);
            let mut list = vec![(None, 0), (None, 1)];
            put(&mut list, &mut random);
            for id in 2..800 {
                list.insert(place.min(list.len()), (None, id));
                put(&mut list, &mut random);
            }
        }
    }

    #[test]
    fn equal_keys_make_room_when_needed() {
        let mut random = Random::new(3);
        let key = |key: &str| Some(key.to_owned());
        let mut list = vec![(key("V"), 1), (key("V"), 2), (key("V"), 3), (key("W"), 4)];
        assert_eq!(put(&mut list, &mut random), 0);
        list.insert(1, (None, 9));
        assert_eq!(put(&mut list, &mut random), 3);
    }

    #[test]
    fn refuses_keys_without_room_around_them() {
        for bad in ["", "0", "V0", "a b", "ä", &"1".repeat(MAX + 1)] {
            assert!(!is_valid(bad), "{bad}");
        }
    }
}
