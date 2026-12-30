//! Threads on parts of a map.

mod common;

use common::World;
use serde_json::{Value, json};

fn error(code: &str) -> Value {
    json!({ "error": code })
}

/// Ann owns the map, Ben edits, Cat comments and Dan views.
async fn shared(world: &World) -> String {
    let map = world.share("ann").await;
    for (token, role) in [("ben", "editor"), ("cat", "commenter"), ("dan", "viewer")] {
        world.invite("ann", &map, token, role).await;
    }
    map
}

async fn start(world: &World, token: &str, map: &str, text: &str) -> Value {
    let input = json!({ "part": "topic/1/2", "text": text });
    let (status, thread) = world.post(token, &format!("{map}/threads"), input).await;
    assert_eq!(status, 201, "{thread}");
    thread
}

fn id(value: &Value) -> &str {
    value["id"].as_str().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn threads_appear_for_everyone() {
    let world = World::new().await;
    let map = shared(&world).await;
    let mut dan = world.open("dan", &map).await;
    let thread = start(&world, "cat", &map, "Is this right?").await;
    let comment = &thread["comments"][0];
    assert_eq!(comment["author"], json!({ "user": "cat", "name": "Cat" }));
    assert_eq!(comment["changed"], Value::Null);
    assert!(comment["created"].as_i64().unwrap() > 1_600_000_000_000);
    assert_eq!(dan.wait_for("thread").await["thread"], thread);

    let path = format!("{map}/threads/{}/comments", id(&thread));
    let (status, reply) = world.post("ben", &path, json!({ "text": "Yes" })).await;
    assert_eq!((status, &reply["text"]), (201, &json!("Yes")));
    // A thread can be long, so only the new comment is told.
    let heard = dan.wait_for("thread").await;
    assert_eq!(heard["thread"]["comments"], json!([reply]));
    assert_eq!(heard["gone"], json!([]));
    let (_, all) = world.get("dan", &format!("{map}/threads")).await;
    assert_eq!(all["threads"][0]["comments"], json!([comment, reply]));

    let first = format!("{map}/comments/{}", id(comment));
    assert_eq!(world.delete("cat", &first).await.0, 204);
    let heard = dan.wait_for("thread").await;
    assert_eq!(heard["thread"]["comments"], json!([]));
    assert_eq!(heard["gone"], json!([id(comment)]));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn viewers_cannot_comment() {
    let world = World::new().await;
    let map = shared(&world).await;
    let thread = start(&world, "ann", &map, "Hello").await;
    let comment = id(&thread["comments"][0]);
    let thread = id(&thread);
    let refused = (403, error("not-allowed"));
    let text = json!({ "text": "No", "part": "topic/1/2" });
    assert_eq!(
        world
            .post("dan", &format!("{map}/threads"), text.clone())
            .await,
        refused
    );
    let reply = format!("{map}/threads/{thread}/comments");
    assert_eq!(world.post("dan", &reply, text).await, refused);
    let resolve = format!("{map}/threads/{thread}/resolved");
    let answer = world
        .put("dan", &resolve, json!({ "resolved": true }))
        .await;
    assert_eq!(answer, refused);
    assert_eq!(
        world
            .delete("dan", &format!("{map}/comments/{comment}"))
            .await,
        refused
    );
    assert_eq!(world.get("dan", &format!("{map}/people")).await, refused);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn commenters_cannot_edit() {
    let world = World::new().await;
    let map = shared(&world).await;
    let mut cat = world.open("cat", &map).await;
    let change = cat.add("by cat");
    assert_eq!(cat.send(&change).await["reason"], "not-allowed");
    let upload = world
        .send(
            "cat",
            reqwest::Method::POST,
            &format!("{map}/changes"),
            change,
        )
        .await;
    assert_eq!(upload.status(), 403);
    assert_eq!(world.count("SELECT count(*) FROM changes").await, 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn comments_belong_to_their_authors() {
    let world = World::new().await;
    let map = shared(&world).await;
    let thread = start(&world, "cat", &map, "First").await;
    let path = format!("{map}/comments/{}", id(&thread["comments"][0]));
    let refused = (403, error("not-allowed"));
    let text = json!({ "text": "Changed" });
    for token in ["ben", "ann"] {
        let change = world
            .ask(token, reqwest::Method::PATCH, &path, text.clone())
            .await;
        assert_eq!(change, refused, "{token}");
    }
    assert_eq!(world.delete("ben", &path).await, refused);
    let mut ben = world.open("ben", &map).await;
    assert_eq!(
        world
            .ask("cat", reqwest::Method::PATCH, &path, text)
            .await
            .0,
        204
    );
    let heard = ben.wait_for("thread").await;
    let comment = &heard["thread"]["comments"][0];
    assert_eq!(comment["text"], "Changed");
    assert!(comment["changed"].is_i64());
    // The owner can delete all. The thread goes with its last comment.
    assert_eq!(world.delete("ann", &path).await.0, 204);
    assert_eq!(ben.wait_for("thread-deleted").await["id"], thread["id"]);
    assert_eq!(world.delete("ann", &path).await, (404, error("unknown")));
    let reply = format!("{map}/threads/{}/comments", id(&thread));
    let answer = world.post("cat", &reply, json!({ "text": "Late" })).await;
    assert_eq!(answer, (404, error("unknown")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn threads_are_resolved_and_opened_again() {
    let world = World::new().await;
    let map = shared(&world).await;
    let thread = start(&world, "ann", &map, "Done?").await;
    let path = format!("{map}/threads/{}/resolved", id(&thread));
    assert_eq!(
        world.put("cat", &path, json!({ "resolved": true })).await.0,
        204
    );
    let (_, all) = world.get("ann", &format!("{map}/threads")).await;
    let resolved = &all["threads"][0]["resolved"];
    assert_eq!(resolved["by"], json!({ "user": "cat", "name": "Cat" }));
    assert!(resolved["at"].is_i64());
    assert_eq!(
        world
            .put("ben", &path, json!({ "resolved": false }))
            .await
            .0,
        204
    );
    let (_, all) = world.get("ann", &format!("{map}/threads")).await;
    assert_eq!(all["threads"][0]["resolved"], Value::Null);
    let none = format!("{map}/threads/{}/resolved", uuid::Uuid::new_v4());
    let answer = world.put("ben", &none, json!({ "resolved": true })).await;
    assert_eq!(answer, (404, error("unknown")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn only_people_with_access_can_be_mentioned() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    let organization = format!("{map}/access/organizations/acme");
    let role = json!({ "role": "commenter" });
    assert_eq!(world.put("ann.acme", &organization, role).await.0, 204);
    // The server knows both, but only Ben has opened the map.
    world.share("cat.acme").await;
    world.share("eve.other").await;
    drop(world.open("ben.acme", &map).await);
    let (_, people) = world.get("ben.acme", &format!("{map}/people")).await;
    let expected = json!([{ "user": "ann", "name": "Ann" }, { "user": "ben", "name": "Ben" }]);
    assert_eq!(people, expected);

    let threads = format!("{map}/threads");
    let input = |user: &str| json!({ "part": "line/1/2", "text": "Look", "mentions": [user] });
    let (status, thread) = world.post("ann.acme", &threads, input("ben")).await;
    assert_eq!(status, 201);
    let mentions = json!([{ "user": "ben", "name": "Ben" }]);
    assert_eq!(thread["comments"][0]["mentions"], mentions);
    let refused = (422, error("unknown-person"));
    let reply = format!("{threads}/{}/comments", id(&thread));
    let comment = format!("{map}/comments/{}", id(&thread["comments"][0]));
    for user in ["cat", "eve", "nobody"] {
        assert_eq!(
            world.post("ann.acme", &threads, input(user)).await,
            refused,
            "{user}"
        );
        assert_eq!(
            world.post("ann.acme", &reply, input(user)).await,
            refused,
            "{user}"
        );
        let change = world
            .ask("ann.acme", reqwest::Method::PATCH, &comment, input(user))
            .await;
        assert_eq!(change, refused, "{user}");
    }
    world.relations.leave_organization("ben");
    assert_eq!(
        world.post("ann.acme", &threads, input("ben")).await,
        refused
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn the_server_remembers_what_someone_has_seen() {
    let world = World::new().await;
    let map = shared(&world).await;
    let threads = format!("{map}/threads");
    let seen = format!("{threads}/seen");
    assert_eq!(world.get("dan", &threads).await.1["seen"], Value::Null);
    let thread = start(&world, "cat", &map, "New").await;
    let time = thread["comments"][0]["created"].as_i64().unwrap();
    assert_eq!(
        world.put("dan", &seen, json!({ "until": time })).await.0,
        204
    );
    // Another of Dan's devices was slower.
    assert_eq!(
        world
            .put("dan", &seen, json!({ "until": time - 1000 }))
            .await
            .0,
        204
    );
    assert_eq!(world.get("dan", &threads).await.1["seen"], time);
    assert_eq!(world.get("cat", &threads).await.1["seen"], Value::Null);
    for wrong in [json!(-1), json!(i64::MAX)] {
        let answer = world.put("dan", &seen, json!({ "until": wrong })).await;
        assert_eq!(answer, (400, error("invalid")));
    }
}

/// They are read together, so all of them must fit into the memory.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn all_comments_of_a_map_have_a_limit() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let thread = start(&world, "ann", &map, "Hello").await;
    let own = format!("{map}/comments/{}", id(&thread["comments"][0]));
    let reply = format!("{map}/threads/{}/comments", id(&thread));
    let text = |size| json!({ "text": "a".repeat(size) });
    world
        .sql(
            "INSERT INTO comments (id, thread_id, author, body)
             SELECT gen_random_uuid(), threads.id, 'ann', repeat('a', 16384)
             FROM threads, generate_series(1, 1023)",
        )
        .await;
    let full = (429, error("too-many"));
    assert_eq!(world.post("ann", &reply, text(16_384)).await, full);
    // At the same time, although only one of them fits.
    let both = futures_util::future::join_all([12_000, 12_000].map(|size| {
        let (world, reply) = (&world, &reply);
        async move { world.post("ann", reply, text(size)).await.0 }
    }));
    let mut both = both.await;
    both.sort_unstable();
    assert_eq!(both, [201, 429]);
    let change = |size| world.ask("ann", reqwest::Method::PATCH, &own, text(size));
    assert_eq!(change(10_000).await, full);
    assert_eq!(change(100).await.0, 204);
    let (status, all) = world.get("ann", &format!("{map}/threads")).await;
    let count = all["threads"][0]["comments"].as_array().unwrap().len();
    assert_eq!((status, count), (200, 1025));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn wrong_comments_are_refused() {
    let world = World::new().await;
    let map = shared(&world).await;
    let threads = format!("{map}/threads");
    for (part, text, answer) in [
        ("sheet/1", "Hello", (400, error("invalid"))),
        ("topic/1/2", " ", (400, error("invalid"))),
        ("topic/1/2", "a\0b", (400, error("invalid"))),
        ("topic/1/2", &"a".repeat(17_000), (413, error("too-large"))),
    ] {
        let input = json!({ "part": part, "text": text });
        assert_eq!(world.post("ann", &threads, input).await, answer);
    }
    // Ids of another map lead nowhere.
    let other = world.share("cat").await;
    let thread = start(&world, "ann", &map, "Hello").await;
    let reply = format!("{other}/threads/{}/comments", id(&thread));
    let answer = world.post("cat", &reply, json!({ "text": "Hello" })).await;
    assert_eq!(answer, (404, error("unknown")));
    let comment = format!("{other}/comments/{}", id(&thread["comments"][0]));
    assert_eq!(world.delete("cat", &comment).await, (404, error("unknown")));
}
