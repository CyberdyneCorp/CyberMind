//! Sharing, inviting, changing and withdrawing access, and all that is refused.

mod common;

use std::time::{Duration, Instant};

use common::{World, shared};
use reqwest::Method;
use serde_json::{Value, json};

fn error(code: &str) -> Value {
    json!({ "error": code })
}

/// The people in the owner's list, with their roles.
async fn people(world: &World, owner: &str, map: &str) -> Vec<(String, String)> {
    let (status, access) = world.get(owner, &format!("{map}/access")).await;
    assert_eq!(status, 200);
    let people = access["people"].as_array().unwrap().iter();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    people
        .map(|person| (text(&person["user"]), text(&person["role"])))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn nobody_enters_without_a_token() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let url = format!("http://{}{map}/access", world.address());
    let answer = reqwest::get(url).await.unwrap();
    assert_eq!(answer.status(), 401);
    assert_eq!(
        world.get("not/a/token", &format!("{map}/access")).await,
        (401, error("signed-out"))
    );
    assert_eq!(
        world
            .join("not-a.token.at.all!", &map, shared(), false)
            .await
            .err()
            .unwrap(),
        "signed-out"
    );
}

/// All that asks for a map, for someone with no access to it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn the_map_of_someone_else_is_like_none() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let none = format!("/v1/maps/{}", uuid::Uuid::new_v4());
    let id = uuid::Uuid::new_v4();
    let digest = "0".repeat(64);
    let draft = json!({ "text": "Hello", "part": "topic/1/2" });
    let role = json!({ "role": "viewer" });
    let requests = [
        (Method::DELETE, String::new(), Value::Null),
        (Method::POST, "/stop".into(), Value::Null),
        (Method::POST, "/changes".into(), Value::Null),
        (Method::GET, "/access".into(), Value::Null),
        (Method::PUT, "/access/people/ben".into(), role.clone()),
        (Method::DELETE, "/access/people/ben".into(), Value::Null),
        (Method::PUT, "/access/organizations/acme".into(), role),
        (
            Method::DELETE,
            "/access/organizations/acme".into(),
            Value::Null,
        ),
        (Method::PUT, "/owner".into(), json!({ "user": "eve" })),
        (Method::GET, "/people".into(), Value::Null),
        (
            Method::POST,
            "/invitations".into(),
            json!({ "address": "eve@example.org", "role": "editor" }),
        ),
        (Method::DELETE, format!("/invitations/{id}"), Value::Null),
        (Method::GET, format!("/files/{digest}"), Value::Null),
        (Method::PUT, format!("/files/{digest}"), Value::Null),
        (Method::GET, "/threads".into(), Value::Null),
        (Method::POST, "/threads".into(), draft.clone()),
        (Method::PUT, "/threads/seen".into(), json!({ "until": 1 })),
        (
            Method::POST,
            format!("/threads/{id}/comments"),
            draft.clone(),
        ),
        (
            Method::PUT,
            format!("/threads/{id}/resolved"),
            json!({ "resolved": true }),
        ),
        (Method::PATCH, format!("/comments/{id}"), draft),
        (Method::DELETE, format!("/comments/{id}"), Value::Null),
    ];
    for (method, path, body) in requests {
        for map in [&map, &none, "/v1/maps/something"] {
            let path = format!("{map}{path}");
            let answer = world
                .ask("eve.acme", method.clone(), &path, body.clone())
                .await;
            assert_eq!(answer, (404, error("unknown")), "{method} {path}");
        }
    }
    for map in [&map, &none, "/v1/maps/something"] {
        let refused = world
            .join("eve.acme", map, shared(), false)
            .await
            .err()
            .unwrap();
        assert_eq!(refused, "unknown");
    }
    assert_eq!(
        people(&world, "ann", &map).await,
        [("ann".into(), "owner".into())]
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn an_organization_can_view() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    let path = format!("{map}/access/organizations/acme");
    assert_eq!(
        world
            .put("ann.acme", &path, json!({ "role": "viewer" }))
            .await
            .0,
        204
    );
    let mut ben = world.open("ben.acme", &map).await;
    assert_eq!(ben.welcome["role"], "viewer");
    let change = ben.add("by ben");
    let answer = ben.send(&change).await;
    assert_eq!(
        (&answer["type"], &answer["reason"]),
        (&json!("refused"), &json!("not-allowed"))
    );
    // Others are strangers, also those of other organizations.
    for token in ["ben", "eve.other"] {
        assert_eq!(world.get(token, &format!("{map}/threads")).await.0, 404);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn only_ones_own_organization_can_get_access() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    let viewer = json!({ "role": "viewer" });
    // Someone the server knows, but of another organization.
    world.share("eve.other").await;
    for path in [
        "organizations/other",
        "people/eve",
        "people/nobody",
        "people/a%00b",
    ] {
        let answer = world
            .put("ann.acme", &format!("{map}/access/{path}"), viewer.clone())
            .await;
        assert_eq!(answer, (422, error("unknown-person")), "{path}");
    }
    let alone = world.share("cat").await;
    let answer = world
        .put(
            "cat",
            &format!("{alone}/access/organizations/acme"),
            viewer.clone(),
        )
        .await;
    assert_eq!(answer, (422, error("unknown-person")));
    // A colleague who has used the server before.
    world.share("ben.acme").await;
    assert_eq!(
        world
            .put("ann.acme", &format!("{map}/access/people/ben"), viewer)
            .await
            .0,
        204
    );
    assert_eq!(world.get("ben", &format!("{map}/threads")).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn only_the_owner_gives_access() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    world.invite("ann.acme", &map, "ben.acme", "editor").await;
    world.invite("ann.acme", &map, "cat", "viewer").await;
    let role = json!({ "role": "editor" });
    let requests = [
        (Method::GET, "/access", Value::Null),
        (Method::PUT, "/access/people/cat", role.clone()),
        (Method::DELETE, "/access/people/cat", Value::Null),
        (Method::PUT, "/access/organizations/acme", role),
        (Method::DELETE, "/access/organizations/acme", Value::Null),
        (
            Method::POST,
            "/invitations",
            json!({ "address": "eve@example.org", "role": "viewer" }),
        ),
        (Method::PUT, "/owner", json!({ "user": "ben" })),
        (Method::POST, "/stop", Value::Null),
        (Method::DELETE, "", Value::Null),
    ];
    for (method, path, body) in requests {
        let answer = world
            .ask("ben.acme", method.clone(), &format!("{map}{path}"), body)
            .await;
        assert_eq!(answer, (403, error("not-allowed")), "{method} {path}");
    }
    let expected = [("ann", "owner"), ("ben", "editor"), ("cat", "viewer")];
    let expected = expected.map(|(user, role)| (user.to_owned(), role.to_owned()));
    assert_eq!(people(&world, "ann.acme", &map).await, expected);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn there_is_always_one_owner() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "viewer").await;
    let own = format!("{map}/access/people/ann");
    let owner = json!({ "role": "owner" });
    for answer in [
        world.put("ann", &own, json!({ "role": "viewer" })).await,
        world.delete("ann", &own).await,
        world
            .put("ann", &format!("{map}/access/people/ben"), owner.clone())
            .await,
        world
            .post(
                "ann",
                &format!("{map}/invitations"),
                json!({ "address": "a@b", "role": "owner" }),
            )
            .await,
    ] {
        assert_eq!(answer, (403, error("not-allowed")));
    }
    let hand_over = format!("{map}/owner");
    let answer = world.put("ann", &hand_over, json!({ "user": "eve" })).await;
    assert_eq!(answer, (422, error("unknown-person")));
    assert_eq!(
        world
            .put("ann", &hand_over, json!({ "user": "ben" }))
            .await
            .0,
        204
    );
    let expected = [("ann", "editor"), ("ben", "owner")];
    let expected = expected.map(|(user, role)| (user.to_owned(), role.to_owned()));
    assert_eq!(people(&world, "ben", &map).await, expected);
    assert_eq!(
        world
            .put("ann", &hand_over, json!({ "user": "ann" }))
            .await
            .0,
        403
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_works_once_and_for_one_address() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let secret = world.invitation("ann", &map, "ben", "commenter").await;
    let accept = json!({ "secret": secret });
    let unusable = (404, error("invitation-unusable"));
    let path = "/v1/invitations/accept";
    // Someone else has the link, and learns nothing.
    assert_eq!(world.post("eve", path, accept.clone()).await, unusable);
    let unverified = world.post("ben..unverified", path, accept.clone()).await;
    assert_eq!(unverified, (403, error("address-not-verified")));
    assert_eq!(world.get("ben", &format!("{map}/threads")).await.0, 404);

    let (status, answer) = world.post("ben", path, accept.clone()).await;
    assert_eq!((status, &answer["role"]), (200, &json!("commenter")));
    assert_eq!(world.get("ben", &format!("{map}/threads")).await.0, 200);
    assert_eq!(world.post("ben", path, accept.clone()).await, unusable);
    // Nor does it bring access back.
    assert_eq!(
        world
            .delete("ann", &format!("{map}/access/people/ben"))
            .await
            .0,
        204
    );
    assert_eq!(world.post("ben", path, accept).await, unusable);
    assert_eq!(world.get("ben", &format!("{map}/threads")).await.0, 404);
    for secret in ["", "abc", &"A".repeat(43)] {
        assert_eq!(
            world.post("ben", path, json!({ "secret": secret })).await,
            unusable
        );
    }
}

/// For example after a double click.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn accepting_twice_at_once_gives_access() {
    let world = World::new().await;
    for _ in 0..15 {
        let map = world.share("ann").await;
        let secret = world.invitation("ann", &map, "ben", "editor").await;
        let accept = json!({ "secret": secret });
        let answers = (0..3).map(|_| world.post("ben", "/v1/invitations/accept", accept.clone()));
        let answers = futures_util::future::join_all(answers).await;
        let accepted = answers.iter().filter(|(status, _)| *status == 200);
        assert_eq!(accepted.count(), 1, "{answers:?}");
        assert_eq!(world.get("ben", &format!("{map}/threads")).await.0, 200);
        // Or there would be too many requests.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Ben had access before, which must not come back either.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn nobody_gets_access_while_sharing_stops() {
    let world = World::new().await;
    for round in 0..40 {
        let map = world.share("ann").await;
        world.invite("ann", &map, "ben", "viewer").await;
        let secret = world.invitation("ann", &map, "ben", "editor").await;
        let accept = world.post("ben", "/v1/invitations/accept", json!({ "secret": secret }));
        let stop = async {
            tokio::time::sleep(Duration::from_micros(round * 100)).await;
            world.post("ann", &format!("{map}/stop"), Value::Null).await
        };
        let (_, stopped) = tokio::join!(accept, stop);
        assert_eq!(stopped.0, 204);
        assert_eq!(
            people(&world, "ann", &map).await,
            [("ann".into(), "owner".into())],
            "round {round}"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_is_used_up_although_the_client_hangs_up() {
    let world = World::new().await;
    let mut accepted = 0;
    for round in 0..40 {
        let map = world.share("ann").await;
        let secret = world.invitation("ann", &map, "ben", "editor").await;
        let accept = json!({ "secret": secret }).to_string();
        let path = "/v1/invitations/accept";
        let after = Duration::from_micros(round * 300);
        world
            .hang_up("ben", Method::POST, path, &accept, after)
            .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        // A slow computer can still be between giving access and using up the
        // invitation. If the server gave up there, this never ends well.
        let deadline = Instant::now() + Duration::from_secs(5);
        let has_access = loop {
            let (_, access) = world.get("ann", &format!("{map}/access")).await;
            let has_access = access["people"].as_array().unwrap().len() == 2;
            let is_open = access["invitations"].as_array().unwrap().len() == 1;
            if has_access != is_open {
                break has_access;
            }
            assert!(Instant::now() < deadline, "round {round}: {access}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        accepted += usize::from(has_access);
    }
    assert!(accepted > 0);
}

/// A server that crashes can leave access and invitation. Withdrawing the one
/// must withdraw the other.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn withdrawn_access_does_not_come_back_with_a_half_accepted_invitation() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let secret = world.invitation("ann", &map, "ben", "editor").await;
    world.sql("UPDATE invitations SET claimed_by = 'ben'").await;
    let ben = format!("{map}/access/people/ben");
    assert_eq!(world.delete("ann", &ben).await.0, 204);
    let accept = json!({ "secret": secret });
    let answer = world.post("ben", "/v1/invitations/accept", accept).await;
    assert_eq!(answer, (404, error("invitation-unusable")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_ends_after_seven_days_or_when_it_is_withdrawn() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let secret = world.invitation("ann", &map, "ben", "editor").await;
    let (_, access) = world.get("ann", &format!("{map}/access")).await;
    let invitation = &access["invitations"][0];
    assert_eq!(invitation["address"], "ben@example.org");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let left = invitation["expires"].as_i64().unwrap() - now.as_millis() as i64;
    let days = left as f64 / 86_400_000.;
    assert!((6.99..7.01).contains(&days), "{days}");

    let accept = json!({ "secret": secret });
    world
        .sql("UPDATE invitations SET expires_at = expires_at - interval '7 days'")
        .await;
    let answer = world.post("ben", "/v1/invitations/accept", accept).await;
    assert_eq!(answer, (404, error("invitation-unusable")));
    let (_, access) = world.get("ann", &format!("{map}/access")).await;
    assert_eq!(access["invitations"], json!([]));

    let secret = world.invitation("ann", &map, "ben", "editor").await;
    let (_, access) = world.get("ann", &format!("{map}/access")).await;
    let id = access["invitations"][0]["id"].as_str().unwrap();
    let path = format!("{map}/invitations/{id}");
    assert_eq!(world.delete("ann", &path).await.0, 204);
    assert_eq!(world.delete("ann", &path).await, (404, error("unknown")));
    let answer = world
        .post("ben", "/v1/invitations/accept", json!({ "secret": secret }))
        .await;
    assert_eq!(answer, (404, error("invitation-unusable")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn inviting_tells_nothing_about_accounts() {
    let world = World::new().await;
    let map = world.share("ann").await;
    // Ben has an account that the server knows.
    world.share("ben").await;
    let mut answers = Vec::new();
    for address in ["ben@example.org", "nobody@example.org"] {
        let input = json!({ "address": address, "role": "viewer" });
        let (status, mut answer) = world
            .post("ann", &format!("{map}/invitations"), input)
            .await;
        for (place, name) in [
            ("invitation", "id"),
            ("invitation", "address"),
            ("invitation", "expires"),
        ] {
            answer[place][name] = Value::Null;
        }
        answer["secret"] = Value::Null;
        answers.push((status, answer));
    }
    assert_eq!(answers[0].0, 201);
    assert_eq!(answers[0], answers[1]);
    let input = json!({ "address": "no address", "role": "viewer" });
    let answer = world
        .post("ann", &format!("{map}/invitations"), input)
        .await;
    assert_eq!(answer, (400, error("invalid")));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_never_lowers_a_role() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let secret = world.invitation("ann", &map, "ann", "viewer").await;
    let answer = world
        .post("ann", "/v1/invitations/accept", json!({ "secret": secret }))
        .await;
    assert_eq!((answer.0, &answer.1["role"]), (200, &json!("owner")));
    assert_eq!(
        people(&world, "ann", &map).await,
        [("ann".into(), "owner".into())]
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn withdrawn_access_ends_an_open_connection() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ann = world.open("ann", &map).await;
    let mut ben = world.open("ben", &map).await;
    ben.write("allowed").await;
    let late = ben.add("too late");
    assert_eq!(
        world
            .delete("ann", &format!("{map}/access/people/ben"))
            .await
            .0,
        204
    );
    // Sent before Ben's app knows of it.
    ben.send_without_waiting(&late).await;
    assert_eq!(ben.wait_for("closed").await["reason"], "no-access");
    ann.see("allowed").await;
    ann.see_nothing().await;
    ann.write("by ann").await;
    ben.see_nothing().await;
    let refused = world
        .join("ben", &map, ben.shared, true)
        .await
        .err()
        .unwrap();
    assert_eq!(refused, "unknown");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn another_role_holds_at_once() {
    let world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ben = world.open("ben", &map).await;
    let path = format!("{map}/access/people/ben");
    assert_eq!(
        world.put("ann", &path, json!({ "role": "viewer" })).await.0,
        204
    );
    assert_eq!(ben.wait_for("closed").await["reason"], "access-changed");
    let mut ben = world.join("ben", &map, ben.shared, true).await.unwrap();
    assert_eq!(ben.welcome["role"], "viewer");
    let change = ben.add("no");
    assert_eq!(ben.send(&change).await["reason"], "not-allowed");
    let upload = world
        .send("ben", Method::POST, &format!("{map}/changes"), change)
        .await;
    assert_eq!(upload.status(), 403);
}

/// Nobody tells the server, which has to notice by itself.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn whoever_leaves_the_organization_loses_access() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    let path = format!("{map}/access/organizations/acme");
    assert_eq!(
        world
            .put("ann.acme", &path, json!({ "role": "editor" }))
            .await
            .0,
        204
    );
    let mut ben = world.open("ben.acme", &map).await;
    world.relations.leave_organization("ben");
    let closed = ben.wait_long_for("closed", Duration::from_secs(30)).await;
    assert_eq!(closed["reason"], "no-access");
    assert_eq!(
        world.get("ben.acme", &format!("{map}/threads")).await.0,
        404
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn without_an_answer_about_access_nothing_is_shown_or_changed() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    world.relations.go_down();
    let unavailable = (503, error("unavailable"));
    assert_eq!(
        world.get("ann", &format!("{map}/threads")).await,
        unavailable
    );
    assert_eq!(world.delete("ann", &map).await, unavailable);
    assert_eq!(
        world
            .join("ann", &map, shared(), false)
            .await
            .err()
            .unwrap(),
        "unavailable"
    );
    let change = ann.add("lost?");
    assert_eq!(ann.send(&change).await["reason"], "unavailable");
    // A map that nobody could own is not kept.
    let state = shared().state();
    let answer = world.send("ann", Method::POST, "/v1/maps", state).await;
    assert_eq!(answer.status(), 503);
    assert_eq!(world.count("SELECT count(*) FROM maps").await, 1);

    world.relations.recover();
    assert_eq!(world.count("SELECT count(*) FROM changes").await, 0);
    let mut again = world.join("ann", &map, ann.shared, true).await.unwrap();
    assert_eq!(again.send(&change).await["type"], "confirmed");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn a_silent_service_is_no_yes_either() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let mut ann = world.open("ann", &map).await;
    world.relations.go_silent();
    let answer = world.get("ann", &format!("{map}/threads")).await;
    assert_eq!(answer, (503, error("unavailable")));
    let closed = ann.wait_long_for("closed", Duration::from_secs(30)).await;
    assert_eq!(closed["reason"], "unavailable");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn sharing_can_stop_and_the_map_be_deleted() {
    let world = World::new().await;
    let map = world.share("ann.acme").await;
    let path = format!("{map}/access/organizations/acme");
    assert_eq!(
        world
            .put("ann.acme", &path, json!({ "role": "viewer" }))
            .await
            .0,
        204
    );
    world.invite("ann.acme", &map, "ben", "editor").await;
    let secret = world.invitation("ann.acme", &map, "cat", "editor").await;
    let mut ann = world.open("ann.acme", &map).await;
    let mut ben = world.open("ben", &map).await;
    let mut dan = world.open("dan.acme", &map).await;
    ben.write("the last word").await;

    assert_eq!(
        world
            .post("ann.acme", &format!("{map}/stop"), Value::Null)
            .await
            .0,
        204
    );
    assert_eq!(ben.wait_for("closed").await["reason"], "stopped");
    assert_eq!(dan.wait_for("closed").await["reason"], "stopped");
    let answer = world
        .post("cat", "/v1/invitations/accept", json!({ "secret": secret }))
        .await;
    assert_eq!(answer.0, 404);
    // The owner still gets everything, and can then delete it.
    ann.see("the last word").await;
    ann.write("saved").await;
    let digest = cybermind_sync::Digest::of(b"file");
    let file = format!("{map}/files/{digest}");
    assert_eq!(
        world
            .send("ann.acme", Method::PUT, &file, "file")
            .await
            .status(),
        204
    );
    let thread = json!({ "part": "topic/1/1", "text": "Hello" });
    assert_eq!(
        world
            .post("ann.acme", &format!("{map}/threads"), thread)
            .await
            .0,
        201
    );

    assert_eq!(world.delete("ann.acme", &map).await.0, 204);
    assert_eq!(ann.wait_for("closed").await["reason"], "deleted");
    let unknown = (404, error("unknown"));
    assert_eq!(world.delete("ann.acme", &map).await, unknown);
    assert_eq!(world.get("ann.acme", &file).await, unknown);
    assert_eq!(
        world
            .join("ann.acme", &map, shared(), false)
            .await
            .err()
            .unwrap(),
        "unknown"
    );
    for (left, count) in [
        ("changes", world.count("SELECT count(*) FROM changes").await),
        ("files", world.count("SELECT count(*) FROM files").await),
        (
            "comments",
            world.count("SELECT count(*) FROM comments").await,
        ),
        ("clients", world.count("SELECT count(*) FROM clients").await),
        ("visits", world.count("SELECT count(*) FROM visits").await),
        ("grants", world.count("SELECT count(*) FROM grants").await),
    ] {
        assert_eq!(count, 0, "{left}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn pages_of_the_web_app_may_ask_and_others_not() {
    let world = World::new().await;
    let client = reqwest::Client::new();
    let url = format!("http://{}/v1/maps", world.address());
    for (origin, allowed) in [
        ("https://app.example", true),
        ("https://evil.example", false),
    ] {
        let question = client.request(Method::OPTIONS, &url);
        let question = question.header("origin", origin);
        let question = question.header("access-control-request-method", "POST");
        let answer = question.send().await.unwrap();
        let header = answer.headers().get("access-control-allow-origin");
        assert_eq!(header.is_some_and(|header| header == origin), allowed);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn requests_are_limited() {
    let world = World::new().await;
    let map = world.share("ann").await;
    let large = json!({ "text": "a".repeat(200_000), "part": "topic/1/1" });
    let answer = world.post("ann", &format!("{map}/threads"), large).await;
    assert_eq!(answer, (413, error("too-large")));
    let answer = world
        .post(
            "ann",
            &format!("{map}/threads"),
            json!({ "secret text": 1 }),
        )
        .await;
    assert_eq!(answer, (400, error("invalid")));
    // All at once, because the limit is one of time.
    let people = format!("{map}/people");
    let answers = (0..400).map(|_| world.get("ann", &people));
    let answers = futures_util::future::join_all(answers).await;
    assert!(answers.iter().any(|(status, _)| *status == 429));
    assert_eq!(world.get("ben", &format!("{map}/people")).await.0, 404);
}
