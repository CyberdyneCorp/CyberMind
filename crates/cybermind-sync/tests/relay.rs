//! What a server does that passes changes on.

mod common;

use std::collections::{BTreeSet, HashMap};

use common::{edit, find, has, map, people, sheet};
use cybermind_sync::{Relayed, Shared, TooLarge};

/// What one update has for the others.
fn relay(server: &mut Shared, update: &[u8]) -> Option<Vec<u8>> {
    match server.relay(&[update]).unwrap() {
        Relayed::Merged(mut news) if news.len() == 1 => news.remove(0),
        other => panic!("not merged: {other:?}"),
    }
}

fn rename(person: &mut Shared, from: &str, to: &str) -> Vec<u8> {
    let (_, update) = edit(person, |sheet| {
        let topic = find(sheet, from);
        sheet.topic_mut(topic).unwrap().content.title = to.into();
    });
    update
}

#[test]
fn only_what_is_new_is_passed_on() {
    let [mut server, mut ann, mut ben] = people(&map());
    let first = rename(&mut ann, "a", "first");
    assert!(relay(&mut server, &first).is_some());
    assert!(relay(&mut server, &first).is_none());
    edit(&mut ann, |sheet| {
        let topic = find(sheet, "b");
        sheet.remove(topic);
    });
    // Everything again, as after work without a connection.
    let passed_on = relay(&mut server, &ann.state()).unwrap();
    assert!(passed_on.len() < ann.state().len() / 2);
    assert!(relay(&mut server, &ann.state()).is_none());

    ben.receive(&first).unwrap();
    ben.receive(&passed_on).unwrap();
    assert_eq!(ben.document(), ann.document());
    assert_eq!(server.document(), ann.document());
}

/// So a server can answer at once if something is sent again.
#[test]
fn known_updates_are_recognized() {
    let [mut server, mut ann] = people(&map());
    let first = rename(&mut ann, "a", "first");
    assert!(!server.has(&first).unwrap());
    relay(&mut server, &first).unwrap();
    assert!(server.has(&first).unwrap());
    // Undo of a new topic only deletes.
    edit(&mut ann, |sheet| {
        sheet.insert(sheet.root, 0, cybermind_core::TopicTree::new("new"));
    });
    relay(&mut server, &ann.state()).unwrap();
    let before = ann.version();
    ann.undo().unwrap().unwrap();
    let deletion = ann.changes_since(&before).unwrap();
    assert!(!server.has(&deletion).unwrap());
    relay(&mut server, &deletion).unwrap();
    assert!(server.has(&deletion).unwrap() && server.has(&ann.state()).unwrap());
    assert!(server.has(b"nonsense").is_err());

    assert!(Shared::is_empty(&[0, 0]).unwrap());
    assert!(!Shared::is_empty(&first).unwrap() && !Shared::is_empty(&deletion).unwrap());
}

#[test]
fn a_change_with_a_gap_is_not_kept() {
    let [mut server, mut ann] = people(&map());
    let first = rename(&mut ann, "a", "first");
    let second = rename(&mut ann, "first", "second");
    assert_eq!(server.relay(&[&second]).unwrap(), Relayed::Missing);
    assert!(!server.is_waiting());
    relay(&mut server, &first).unwrap();
    assert!(has(sheet(&server), "first"));
    let rest = ann.changes_since(&server.version()).unwrap();
    relay(&mut server, &rest).unwrap();
    assert_eq!(server.document(), ann.document());
}

#[test]
fn authors_are_those_of_new_changes() {
    let [server, mut ann, mut ben] = people(&map());
    let of_ann = server.authors(&rename(&mut ann, "a", "ann")).unwrap();
    let of_ben = server.authors(&rename(&mut ben, "b", "ben")).unwrap();
    assert_eq!((of_ann.len(), of_ben.len()), (1, 1));
    assert_ne!(of_ann, of_ben);
    ann.receive(&ben.state()).unwrap();
    let both: BTreeSet<u64> = of_ann.union(&of_ben).copied().collect();
    assert_eq!(server.authors(&ann.state()).unwrap(), both);
    assert!(ann.authors(&ben.state()).unwrap().is_empty());
}

#[test]
fn a_log_opens_as_the_same_document() {
    let [mut ann, mut ben] = people(&map());
    let mut log = vec![ann.state()];
    log.push(rename(&mut ann, "a", "first"));
    log.push(rename(&mut ben, "a", "other"));
    ann.receive(&log[2]).unwrap();
    let opened = Shared::open_log(&log, Box::new(HashMap::new())).unwrap();
    assert_eq!(opened.document(), ann.document());
    assert!(opened.authors(&ann.state()).unwrap().is_empty());
    log.remove(0);
    assert!(Shared::open_log(&log, Box::new(HashMap::new())).is_err());
}

#[test]
fn too_large_can_be_told_from_damaged() {
    let [mut server] = people(&map());
    let large = vec![0; cybermind_sync::MAX_STATE + 1];
    assert!(server.relay(&[large]).unwrap_err().is::<TooLarge>());
    assert!(!server.relay(&[[7; 20]]).unwrap_err().is::<TooLarge>());
}

#[test]
fn several_changes_are_merged_together_or_not_at_all() {
    let [mut server, mut ann, mut ben] = people(&map());
    let before = server.document().clone();
    let first = rename(&mut ann, "a", "first");
    let second = rename(&mut ann, "first", "second");
    let other = rename(&mut ben, "b", "other");
    let missing = {
        rename(&mut ben, "c", "lost");
        rename(&mut ben, "lost", "late")
    };
    let with_gap = [&first, &other, &missing];
    assert_eq!(server.relay(&with_gap).unwrap(), Relayed::Missing);
    let broken = vec![7; 20];
    assert!(server.relay(&[&first, &broken]).is_err());
    assert_eq!(*server.document(), before);

    let Relayed::Merged(news) = server.relay(&[&first, &second, &first, &other]).unwrap() else {
        panic!("something is missing");
    };
    let is_new: Vec<bool> = news.iter().map(Option::is_some).collect();
    assert_eq!(is_new, [true, true, false, true]);
    ann.receive(news[3].as_ref().unwrap()).unwrap();
    ann.receive(&server.state()).unwrap();
    assert_eq!(server.document(), ann.document());
}
