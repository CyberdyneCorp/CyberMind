//! How much one person can use up.

mod common;

use std::time::Duration;

use common::World;
use cybermind_server::domain::limits::{Capacity, LEAST_ROOM, MB, PERSON_SHARE};
use cybermind_sync::Digest;
use reqwest::Method;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// Uploads a file of random bytes, and returns its address.
async fn upload(world: &World, map: &str, size: usize) -> (String, Vec<u8>) {
    let mut data = vec![0; size];
    getrandom::fill(&mut data).unwrap();
    let path = format!("{map}/files/{}", Digest::of(&data));
    let answer = world.send("ann", Method::PUT, &path, data.clone()).await;
    assert_eq!(answer.status(), 204);
    (path, data)
}

/// Asks for a file, and reads only how the answer begins.
async fn begin(world: &World, path: &str) -> (TcpStream, String) {
    let mut socket = world.request("ann", Method::GET, path, "").await;
    let mut start = [0; 12];
    socket.read_exact(&mut start).await.unwrap();
    (socket, String::from_utf8(start.to_vec()).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn answers_that_nobody_reads_are_limited() {
    let world = World::new().await;
    let map = world.share("ann").await;
    // More than one piece, and more than the system takes.
    let (path, data) = upload(&world, &map, 24 * MB + 5).await;
    let whole = world.send("ann", Method::GET, &path, "").await;
    assert_eq!(whole.content_length(), Some(data.len() as u64));
    assert_eq!(whole.bytes().await.unwrap(), data);

    let mut unread = Vec::new();
    for _ in 0..4 {
        let (socket, status) = begin(&world, &path).await;
        assert_eq!(status, "HTTP/1.1 200");
        unread.push(socket);
    }
    let too_many = (429, json!({ "error": "too-many" }));
    let threads = format!("{map}/threads");
    assert_eq!(world.get("ann", &path).await, too_many);
    assert_eq!(world.get("ann", &threads).await, too_many);
    // Whoever hangs up can ask again.
    unread.pop();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(world.get("ann", &threads).await.0, 200);
    // The others are ended half a minute after the system has taken the last
    // bytes, which can go on for a few seconds.
    unread.push(begin(&world, &path).await.0);
    let ended = async {
        while begin(&world, &path).await.1 != "HTTP/1.1 200" {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    };
    let ended = tokio::time::timeout(Duration::from_secs(50), ended).await;
    assert!(ended.is_ok());
}

/// So one person cannot fill the memory with copies of a large map.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn opening_a_large_map_counts_as_a_download() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    for index in 0..3 {
        ann.write(&format!("{index}{}", "a".repeat(400_000))).await;
    }
    let (path, _) = upload(&world, &map, 24 * MB).await;
    let mut unread = Vec::new();
    for _ in 0..4 {
        unread.push(begin(&world, &path).await);
    }
    let mut late = world.connect("ann", &map).await;
    let hello = json!({ "type": "hello" }).to_string();
    let hello = tokio_tungstenite::tungstenite::Message::text(hello);
    futures_util::SinkExt::send(&mut late, hello).await.unwrap();
    let mut heard = String::new();
    while let Some(Ok(message)) = futures_util::StreamExt::next(&mut late).await {
        if message.is_close() {
            break;
        }
        assert!(!message.is_binary());
        heard.push_str(message.to_text().unwrap());
    }
    assert!(heard.contains("too-many"), "{heard}");
    unread.clear();
    tokio::time::sleep(Duration::from_millis(300)).await;
    world.open("ann", &map).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn one_person_can_store_a_limited_amount() {
    let world = World::with(Capacity {
        storage_per_person: 10 * MB,
        ..Capacity::default()
    })
    .await;
    let maps = [world.share("ann").await, world.share("ann").await];
    // At the same time, in two maps.
    let uploads = (0..4).map(|index| {
        let data = vec![index as u8; 4 * MB];
        let path = format!("{}/files/{}", maps[index % 2], Digest::of(&data));
        let world = &world;
        async move { world.send("ann", Method::PUT, &path, data).await.status() }
    });
    let mut answers = futures_util::future::join_all(uploads).await;
    answers.sort();
    assert_eq!(answers, [204, 204, 413, 413]);
    let stored = world
        .count("SELECT sum(files_size)::bigint FROM maps")
        .await;
    assert_eq!(stored as usize, 8 * MB);

    world
        .sql("UPDATE maps SET files_size = 10 * 1024 * 1024")
        .await;
    let state = common::shared().state();
    let share = |token| world.send(token, Method::POST, "/v1/maps", state.clone());
    assert_eq!(share("ann").await.status(), 413);
    assert_eq!(share("ben").await.status(), 201);
    let mut ann = world.open("ann", &maps[0]).await;
    let change = ann.add("too much");
    assert_eq!(ann.send(&change).await["reason"], "too-large");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn one_person_can_open_a_limited_amount() {
    let world = World::with(Capacity {
        open_maps: 2 * PERSON_SHARE * LEAST_ROOM,
        ..Capacity::default()
    })
    .await;
    let maps = [
        world.share("ann").await,
        world.share("ann").await,
        world.share("ann").await,
    ];
    let mut first = world.open("ann", &maps[0]).await;
    let _second = world.open("ann", &maps[1]).await;
    let third = world.join("ann", &maps[2], common::shared(), false).await;
    assert_eq!(third.err().unwrap(), "too-many");
    let change = first.add("something");
    let path = format!("{}/changes", maps[2]);
    let post = |change| world.send("ann", Method::POST, &path, change);
    assert_eq!(post(change).await.status(), 429);
    // A change with nothing in it does not open the map.
    assert_eq!(post(vec![0, 0]).await.status(), 204);
    let own = world.share("ben").await;
    world.open("ben", &own).await;
}

/// People work on the same map on another server.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_map_that_nobody_has_open_here_is_closed() {
    let mut world = World::with(Capacity {
        open_maps: PERSON_SHARE * LEAST_ROOM,
        ..Capacity::default()
    })
    .await;
    let maps = [world.share("ann").await, world.share("ann").await];
    let mut busy = world.open("ann", &maps[0]).await;
    world.start().await;
    drop(world.open("ann", &maps[0]).await);
    for index in 0..11 {
        busy.write(&format!("topic {index}")).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    // There is room for one map only.
    world.open("ann", &maps[1]).await;
}
