//! Working on one map together.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::{App, Heard, World, document, titles};
use cybermind_sync::{Digest, Shared};
use futures_util::SinkExt;
use reqwest::Method;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

fn copy() -> Shared {
    Shared::new(&document(), Box::new(HashMap::new())).unwrap()
}

async fn two_editors(world: &World) -> (String, App, App) {
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let ann = world.open("ann", &map).await;
    let ben = world.open("ben", &map).await;
    (map, ann, ben)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn changes_appear_for_the_others() {
    let world = World::new().await;
    let (map, mut ann, mut ben) = two_editors(&world).await;
    let (first, second) = (ann.add("by ann"), ben.add("by ben"));
    assert_eq!(ann.send(&first).await["type"], "confirmed");
    assert_eq!(ben.send(&second).await["type"], "confirmed");
    ann.see("by ben").await;
    ben.see("by ann").await;
    assert_eq!(ann.shared.document(), ben.shared.document());
    // Sent again, for example because the answer was lost.
    assert_eq!(ann.send(&first).await["type"], "confirmed");
    ben.see_nothing().await;
    assert_eq!(world.count("SELECT count(*) FROM changes").await, 2);
    let late = world.open("ann", &map).await;
    assert_eq!(late.shared.document(), ann.shared.document());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn broken_changes_reach_nobody() {
    let world = World::new().await;
    let (map, mut ann, mut ben) = two_editors(&world).await;
    let good = ann.add("good");
    let mut cut = good.clone();
    cut.truncate(good.len() - 3);
    for bad in [&b"nonsense"[..], &cut, &[], &[255; 64]] {
        let answer = ann.send(bad).await;
        assert_eq!(
            (&answer["type"], &answer["reason"]),
            (&json!("refused"), &json!("invalid"))
        );
        let path = format!("{map}/changes");
        let upload = world.send("ann", Method::POST, &path, bad.to_vec()).await;
        assert_eq!(upload.status(), 400);
    }
    ben.see_nothing().await;
    assert_eq!(world.count("SELECT count(*) FROM changes").await, 0);
    assert_eq!(ann.send(&good).await["type"], "confirmed");
    ben.see("good").await;
}

/// Changes that arrive together are merged together. A broken one among them
/// must not harm the others.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn good_and_broken_changes_can_arrive_together() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut people = Vec::new();
    for _ in 0..12 {
        people.push(world.open("ann", &map).await);
    }
    for round in 0..5 {
        let work = people.iter_mut().enumerate().map(async |(index, app)| {
            if index % 5 == round {
                let answer = app.send(&[7; 30]).await;
                assert_eq!(answer["reason"], "invalid");
            } else {
                app.write(&format!("topic {round} {index}")).await;
            }
        });
        futures_util::future::join_all(work).await;
    }
    let all = world.open("ann", &map).await;
    // Three people are broken in the first two rounds, two in the others.
    assert_eq!(titles(&all.shared).len(), 2 + 9 + 9 + 10 + 10 + 10);
}

/// Ben's changes in the name of Ann would be hers for everyone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn nobody_can_use_the_client_id_of_someone_else() {
    let world = World::new().await;
    let (map, mut ann, mut ben) = two_editors(&world).await;
    ann.write("first").await;
    let stolen = ann.add("second");
    let answer = ben.send(&stolen).await;
    assert_eq!(answer["reason"], "invalid");
    assert_eq!(ann.send(&stolen).await["type"], "confirmed");
    // Another connection of the same person may, for example after a restart.
    let next = ann.add("third");
    let mut again = world.open("ann", &map).await;
    assert_eq!(again.send(&next).await["type"], "confirmed");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn the_server_asks_for_what_is_missing() {
    let world = World::new().await;
    let (_, mut ann, mut ben) = two_editors(&world).await;
    ann.add("lost on the way");
    let second = ann.add("second");
    let answer = ann.send(&second).await;
    assert_eq!(answer["type"], "missing");
    ben.see_nothing().await;
    let version = decode(&answer["version"]);
    let rest = ann.shared.changes_since(&version).unwrap();
    assert_eq!(ann.send(&rest).await["type"], "confirmed");
    ben.see("second").await;
    assert_eq!(ann.shared.document(), ben.shared.document());
}

fn decode(value: &Value) -> Vec<u8> {
    use base64::Engine;
    let text = value.as_str().unwrap();
    base64::prelude::BASE64_STANDARD.decode(text).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn work_without_a_connection_is_merged() {
    let world = World::new().await;
    let (map, ann, mut ben) = two_editors(&world).await;
    let mut shared = ann.shared;
    drop(ann.socket);
    ben.write("meanwhile").await;
    shared
        .change(|document| {
            let sheet = &mut document.sheets[0];
            sheet.insert(sheet.root, 0, cybermind_core::TopicTree::new("offline"));
        })
        .unwrap();
    let mut ann = world.join("ann", &map, shared, true).await.unwrap();
    assert!(titles(&ann.shared).contains("meanwhile"));
    let version = decode(&ann.welcome["version"]);
    let rest = ann.shared.changes_since(&version).unwrap();
    // What is too large for a message is uploaded.
    let upload = world
        .send("ann", Method::POST, &format!("{map}/changes"), rest.clone())
        .await;
    assert_eq!(upload.status(), 204);
    assert_eq!(ann.send(&rest).await["type"], "confirmed");
    ben.see("offline").await;
    assert_eq!(ann.shared.document(), ben.shared.document());
    // An upload with a gap says what is there.
    ann.add("gap");
    let next = ann.add("next");
    let upload = world
        .send("ann", Method::POST, &format!("{map}/changes"), next)
        .await;
    assert_eq!(upload.status(), 409);
    let answer: Value = serde_json::from_str(&upload.text().await.unwrap()).unwrap();
    let rest = ann
        .shared
        .changes_since(&decode(&answer["version"]))
        .unwrap();
    assert_eq!(ann.send(&rest).await["type"], "confirmed");
}

/// The server is ended without warning right after it has confirmed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn confirmed_changes_survive_a_crash() {
    let mut world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    for index in 0..20 {
        ann.write(&format!("topic {index}")).await;
    }
    world.kill();
    world.start().await;
    let again = world.open("ann", &map).await;
    assert_eq!(again.shared.document(), ann.shared.document());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn servers_with_one_database_work_together() {
    let mut world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ann = world.open("ann", &map).await;
    world.start().await;
    let mut ben = world.open("ben", &map).await;
    // Each hears of the other.
    let here = ann.wait_for("people").await;
    assert_eq!(here["here"][0]["user"], "ben");
    assert_eq!(ben.welcome["people"].as_array().unwrap().len(), 2);
    for index in 0..30 {
        // At the same time, so that both servers want to write.
        let (left, right) = (ann.add(&format!("a{index}")), ben.add(&format!("b{index}")));
        let (left, right) = tokio::join!(ann.send(&left), ben.send(&right));
        assert_eq!(
            (&left["type"], &right["type"]),
            (&json!("confirmed"), &json!("confirmed"))
        );
    }
    ann.see("b29").await;
    ben.see("a29").await;
    assert_eq!(ann.shared.document(), ben.shared.document());
    let topic = json!(["topic/1/1"]);
    ben.say(json!({ "type": "select", "parts": topic })).await;
    let mut people = ann.wait_for("people").await;
    if people["here"][0]["selection"] != topic {
        people = ann.wait_for("people").await;
    }
    assert_eq!(people["here"][0]["selection"], topic);
    // Withdrawn at the second server, for a connection to the first.
    world.invite("ann", &map, "cat", "viewer").await;
    let mut cat = world.open("cat", &map).await;
    world.start().await;
    assert_eq!(
        world
            .delete("ann", &format!("{map}/access/people/cat"))
            .await
            .0,
        204
    );
    assert_eq!(cat.wait_for("closed").await["reason"], "no-access");
}

/// One server writes a snapshot while another is behind.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn compacting_changes_nothing() {
    let mut world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    world.start().await;
    let mut watcher = world.open("ann", &map).await;
    for index in 0..1005 {
        let title = format!("topic {index}");
        ann.write(&title).await;
        // Whoever does not read cannot answer pings either.
        if index % 10 == 0 {
            watcher.see(&title).await;
        }
    }
    let left = world.count("SELECT count(*) FROM changes").await;
    assert_eq!(left, 5);
    assert_eq!(world.count("SELECT snapshot_number FROM maps").await, 1000);
    watcher.see("topic 1004").await;
    assert_eq!(watcher.shared.document(), ann.shared.document());
    world.kill();
    world.start().await;
    let again = world.open("ann", &map).await;
    assert_eq!(again.shared.document(), ann.shared.document());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn people_come_and_go() {
    let world = World::new().await;
    let (_, mut ann, mut ben) = two_editors(&world).await;
    let connection = ben.welcome["connection"].clone();
    let people = ann.wait_for("people").await;
    assert_eq!(people["here"][0]["name"], "Ben");
    assert_eq!(people["here"][0]["connection"], connection);
    ben.say(json!({ "type": "select", "parts": ["topic/1/2", "line/1/3"] }))
        .await;
    let people = ann.wait_for("people").await;
    assert_eq!(
        people["here"][0]["selection"],
        json!(["topic/1/2", "line/1/3"])
    );
    ben.socket.close(None).await.unwrap();
    assert_eq!(ann.wait_for("people").await["gone"], json!([connection]));
}

/// A computer that was switched off says nothing. Nobody reads here, so not
/// even pings are answered.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn whoever_is_silent_disappears_within_30_seconds() {
    let world = World::new().await;
    let (_, mut ann, ben) = two_editors(&world).await;
    ann.wait_for("people").await;
    let start = std::time::Instant::now();
    let people = ann.wait_long_for("people", Duration::from_secs(30)).await;
    assert_eq!(people["gone"][0], ben.welcome["connection"]);
    assert!(start.elapsed() > Duration::from_secs(15));
}

/// The same for all people of a server that has crashed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn people_of_a_dead_server_disappear() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world
        .sql(
            "INSERT INTO presence (connection, map_id, user_id, name)
         SELECT gen_random_uuid(), id, 'ghost', 'Ghost' FROM maps",
        )
        .await;
    let mut ann = world.open("ann", &map).await;
    assert_eq!(ann.welcome["people"].as_array().unwrap().len(), 2);
    let people = ann.wait_long_for("people", Duration::from_secs(30)).await;
    assert_eq!(people["gone"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_connection_ends_with_its_token_unless_there_is_a_new_one() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut short = world.open("ann..short", &map).await;
    let mut renewed = world.open("ann..short", &map).await;
    renewed
        .say(json!({ "type": "token", "token": "ann" }))
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    renewed.write("still here").await;
    let change = short.add("too late");
    assert_eq!(short.send(&change).await["reason"], "signed-out");
    // Without a change, the server notices by itself.
    let mut quiet = world.open("ann..short", &map).await;
    let closed = quiet.wait_long_for("closed", Duration::from_secs(20)).await;
    assert_eq!(closed["reason"], "signed-out");
    renewed.write("and here").await;
    renewed
        .say(json!({ "type": "token", "token": "eve" }))
        .await;
    assert_eq!(renewed.wait_for("closed").await["reason"], "not-allowed");
}

/// The reason must arrive although the client goes on sending.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn whoever_is_still_sending_hears_why_it_ended() {
    let world = World::new().await;
    let map = world.share("ann").await;
    for _ in 0..20 {
        let mut ann = world.open("ann", &map).await;
        ann.socket.send(Message::text("nonsense")).await.unwrap();
        for _ in 0..20 {
            // The server may have ended the conversation already.
            let _ = ann.socket.send(Message::binary(vec![0; 50_000])).await;
        }
        assert_eq!(ann.wait_for("closed").await["reason"], "invalid");
        assert!(matches!(ann.hear().await, Heard::Closed(reason) if reason == "invalid"));
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn wrong_messages_end_the_connection() {
    let world = World::new().await;
    let map = world.share("ann").await;
    for message in [
        Message::text("nonsense"),
        Message::text(json!({ "type": "hello" }).to_string()),
        Message::text(json!({ "type": "select", "parts": ["A secret title"] }).to_string()),
        Message::text(json!({ "type": "select", "parts": vec!["topic/1/1"; 51] }).to_string()),
        Message::binary(vec![1, 2]),
    ] {
        let mut ann = world.open("ann", &map).await;
        ann.socket.send(message).await.unwrap();
        assert_eq!(ann.wait_for("closed").await["reason"], "invalid");
        assert!(matches!(ann.hear().await, Heard::Closed(reason) if reason == "invalid"));
    }
    // Before the first message.
    let mut socket = world.connect("ann", &map).await;
    socket.send(Message::binary(vec![0; 8])).await.unwrap();
    let answer = futures_util::StreamExt::next(&mut socket)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        answer.to_text().unwrap(),
        r#"{"reason":"invalid","type":"closed"}"#
    );
    // A message that is too large.
    let mut ann = world.open("ann", &map).await;
    let large = Message::binary(vec![0; 1024 * 1024 + 1]);
    // The server may hang up before all of it is sent.
    let _ = ann.socket.send(large).await;
    assert!(matches!(ann.hear().await, Heard::Gone | Heard::Closed(_)));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn one_person_has_a_limited_number_of_connections() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut open = Vec::new();
    for _ in 0..20 {
        open.push(world.open("ann", &map).await);
    }
    assert_eq!(
        world.join("ann", &map, copy(), false).await.err().unwrap(),
        "too-many"
    );
    open.pop();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(world.join("ann", &map, copy(), false).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn only_whole_maps_can_be_shared() {
    let world = World::new().await;
    let mut shared = copy();
    let (_, change) = shared
        .change(|document| document.sheets[0].title = "New".into())
        .unwrap();
    for bad in [Vec::new(), b"nonsense".to_vec(), change.unwrap()] {
        let answer = world.send("ann", Method::POST, "/v1/maps", bad).await;
        assert_eq!(answer.status(), 400);
    }
    assert_eq!(world.count("SELECT count(*) FROM maps").await, 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn files_are_kept_by_their_digest() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let other = world.share("ben").await;
    world.invite("ann", &map, "ben", "viewer").await;
    let contents = vec![7_u8; 100_000];
    let digest = Digest::of(&contents);
    let path = format!("{map}/files/{digest}");
    let put = |token: &'static str, body: Vec<u8>| world.send(token, Method::PUT, &path, body);
    assert_eq!(put("ben", contents.clone()).await.status(), 403);
    assert_eq!(put("ann", b"something else".to_vec()).await.status(), 400);
    assert_eq!(world.get("ben", &path).await.0, 404);
    assert_eq!(put("ann", contents.clone()).await.status(), 204);
    assert_eq!(put("ann", contents.clone()).await.status(), 204);
    let file = world.send("ben", Method::GET, &path, "").await;
    assert_eq!(file.headers()["content-disposition"], "attachment");
    assert_eq!(file.headers()["x-content-type-options"], "nosniff");
    assert_eq!(file.bytes().await.unwrap(), contents);
    // The same file in another map is not found through this one.
    assert_eq!(
        world.get("ben", &format!("{other}/files/{digest}")).await.0,
        404
    );
    assert_eq!(world.get("eve", &path).await.0, 404);
}

/// The server hangs up as soon as it is too much, so not everyone who still
/// sends hears the answer.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn uploads_that_are_too_large_are_not_kept() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let client = reqwest::Client::new();
    let mb = 1024 * 1024;
    let file = format!("{map}/files/{}", Digest::of(&vec![0; 33 * mb]));
    for (method, path, size) in [
        (Method::PUT, file, 33 * mb),
        (Method::POST, "/v1/maps".to_owned(), 64 * mb + 1),
        (Method::POST, format!("{map}/changes"), 64 * mb + 1),
    ] {
        let url = format!("http://{}{path}", world.address());
        let request = client.request(method, url).bearer_auth("ann");
        if let Ok(answer) = request.body(vec![0; size]).send().await {
            assert_eq!(answer.status(), 413, "{path}");
        }
    }
    assert_eq!(world.count("SELECT count(*) FROM maps").await, 1);
    assert_eq!(world.count("SELECT count(*) FROM files").await, 0);
    assert_eq!(world.count("SELECT count(*) FROM changes").await, 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn the_files_of_a_map_have_a_limit() {
    let world = World::new().await;
    let map = world.share("ann").await;
    // PostgreSQL makes the large file, so that nobody has to send it.
    world.sql(
        "INSERT INTO files (map_id, digest, data)
         SELECT id, sha256('large'), convert_to(repeat('a', 512 * 1024 * 1024 - 10), 'UTF8') FROM maps",
    )
    .await;
    for (contents, status) in [("tiny", 204), ("too much for it", 413)] {
        let path = format!("{map}/files/{}", Digest::of(contents.as_bytes()));
        let answer = world.send("ann", Method::PUT, &path, contents).await;
        assert_eq!(answer.status(), status);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn health_says_whether_the_database_answers() {
    let world = World::new().await;
    let url = format!("http://{}/health", world.address());
    assert_eq!(reqwest::get(&url).await.unwrap().status(), 200);
    // It is closed at once, but ends only when the server is gone.
    let pool = world.database.pool().clone();
    let _closing = tokio::spawn(async move { pool.close().await });
    assert_eq!(reqwest::get(&url).await.unwrap().status(), 503);
}
