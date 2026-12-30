//! When something breaks in the middle: the database, another server or the
//! connection of whoever asks.

mod common;

use std::time::Duration;

use common::{World, titles};
use reqwest::Method;
use serde_json::{Value, json};

/// Rooms look by themselves every 8 seconds.
const NEXT_CHECK: Duration = Duration::from_secs(12);

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_deleted_map_closes_without_news() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ben = world.open("ben", &map).await;
    world.sql("DELETE FROM maps").await;
    let closed = ben.wait_long_for("closed", NEXT_CHECK).await;
    assert_eq!(closed["reason"], "deleted");
    // Ben's access is still there, but nothing else.
    let again = world.join("ben", &map, ben.shared, true).await;
    assert_eq!(again.err().unwrap(), "unknown");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_map_is_deleted_although_the_owner_hangs_up() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ben = world.open("ben", &map).await;
    let lock = world.lock_maps().await;
    let soon = Duration::from_millis(500);
    world.hang_up("ann", Method::DELETE, &map, "", soon).await;
    drop(lock);
    assert_eq!(ben.wait_for("closed").await["reason"], "deleted");
    let grants = "SELECT count(*) FROM grants";
    world.wait_until(grants, 0, Duration::from_secs(5)).await;
}

/// Another server has locked the map, and does nothing any more.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_map_that_stays_locked_does_not_hold_people_up() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "viewer").await;
    let mut ann = world.open("ann", &map).await;
    let mut ben = world.open("ben", &map).await;
    let known = ann.add("stored");
    assert_eq!(ann.send(&known).await["type"], "confirmed");
    let lock = world.lock_maps().await;
    // Nobody has to wait for what is stored already.
    assert_eq!(ann.send(&known).await["type"], "confirmed");
    let change = ann.add("later");
    ann.send_without_waiting(&change).await;
    let ben_out = format!("{map}/access/people/ben");
    assert_eq!(world.delete("ann", &ben_out).await.0, 204);
    let time = Duration::from_secs(10);
    let closed = ann.wait_long_for("closed", time).await;
    assert_eq!(closed["reason"], "unavailable");
    ben.wait_long_for("closed", time).await;
    drop(lock);
    let mut ann = world.join("ann", &map, ann.shared, true).await.unwrap();
    assert_eq!(ann.send(&change).await["type"], "confirmed");
}

/// Another server has removed them, because this one was late.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn people_who_were_taken_for_gone_come_back() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    let parts = json!(["topic/1/1", "topic/1/2"]);
    ann.say(json!({ "type": "select", "parts": parts })).await;
    let selected = "SELECT count(*) FROM presence WHERE cardinality(selection) = 2";
    world.wait_until(selected, 1, NEXT_CHECK).await;
    world.sql("DELETE FROM presence").await;
    world.wait_until(selected, 1, NEXT_CHECK).await;
    let again = world.open("ann", &map).await;
    let people = again.welcome["people"].as_array().unwrap();
    assert_eq!(people.len(), 2);
    assert!(people.iter().any(|person| person["selection"] == parts));
}

/// For example after a failover to a copy that was late. The server must not
/// store changes that build on ones that are gone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_database_that_has_gone_back_does_not_break_the_map() {
    let mut world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    for index in 0..5 {
        ann.write(&format!("topic {index}")).await;
    }
    world.sql("DELETE FROM changes WHERE number > 2").await;
    world.sql("UPDATE maps SET number = 2").await;
    let change = ann.add("one more");
    assert_eq!(ann.send(&change).await["type"], "closed");
    // The app sends again what the database has lost.
    let mut ann = world.join("ann", &map, ann.shared, true).await.unwrap();
    let all = ann.shared.state();
    assert_eq!(ann.send(&all).await["type"], "confirmed");
    world.start().await;
    let other = world.open("ann", &map).await;
    assert_eq!(titles(&other.shared), titles(&ann.shared));

    // Without a change, the server notices by itself.
    world.sql("DELETE FROM changes WHERE number > 2").await;
    world.sql("UPDATE maps SET number = 2").await;
    let closed = ann.wait_long_for("closed", NEXT_CHECK).await;
    assert_eq!(closed["reason"], "reconnect");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_map_without_an_owner_is_not_kept() {
    let world = World::new().await;
    let state = common::shared().state();
    world.relations.go_silent();
    let client = reqwest::Client::new();
    let request = client.post(format!("http://{}/v1/maps", world.address()));
    let request = request.bearer_auth("ann").body(state);
    let hurried = request.timeout(Duration::from_secs(1)).send().await;
    assert!(hurried.unwrap_err().is_timeout());
    let maps = "SELECT count(*) FROM maps";
    assert_eq!(world.count(maps).await, 1);
    world.wait_until(maps, 0, Duration::from_secs(15)).await;

    // A server that crashes leaves such a map. The next one to share removes it.
    world.relations.recover();
    world.share("ann").await;
    let old = "UPDATE maps SET created_at = now() - interval '1 hour'";
    world.sql(old).await;
    world.share("ben").await;
    assert_eq!(world.count(maps).await, 2);
    world
        .sql("UPDATE maps SET is_ready = false WHERE created_by = 'ann'")
        .await;
    world.share("ben").await;
    assert_eq!(
        world
            .count("SELECT count(*) FROM maps WHERE created_by = 'ann'")
            .await,
        0
    );
}

/// The server must not wait until they have read what came before.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn whoever_reads_slowly_is_out_at_once_too() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "viewer").await;
    let mut ann = world.open("ann", &map).await;
    let _ben = world.open("ben", &map).await;
    let here = "SELECT count(*) FROM presence";
    assert_eq!(world.count(here).await, 2);
    // More than fits between server and client, less than ends the connection.
    for index in 0..9 {
        let title = format!("{index}{}", "a".repeat(400_000));
        ann.write(&title).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(world.count(here).await, 2);
    let ben = format!("{map}/access/people/ben");
    let answer = world.ask("ann", Method::DELETE, &ben, Value::Null).await;
    assert_eq!(answer.0, 204);
    world.wait_until(here, 1, Duration::from_secs(3)).await;
}
