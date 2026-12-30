//! What must not be in the log. This has a program of its own, because the log
//! belongs to the whole program.

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex};

use common::World;
use cybermind_server::adapters::logging::subscriber;
use reqwest::Method;
use serde_json::{Value, json};
use tracing::Level;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn the_log_has_no_content_tokens_links_or_addresses() {
    let lines = Lines::default();
    let writer = lines.clone();
    let log = subscriber(Level::TRACE, move || writer.clone());
    tracing::subscriber::set_global_default(log).unwrap();

    let world = World::new().await;
    let map = world.share("anntoken").await;
    let secret = world
        .invitation("anntoken", &map, "bentoken", "editor")
        .await;
    let accept = json!({ "secret": secret });
    // Refused, accepted, and used up.
    assert_eq!(
        world
            .post("evetoken", "/v1/invitations/accept", accept.clone())
            .await
            .0,
        404
    );
    let (_, access) = world.get("anntoken", &format!("{map}/access")).await;
    let invitation = access["invitations"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        world
            .post("bentoken", "/v1/invitations/accept", accept.clone())
            .await
            .0,
        200
    );
    assert_eq!(
        world
            .post("bentoken", "/v1/invitations/accept", accept)
            .await
            .0,
        404
    );
    let mut ann = world.open("anntoken", &map).await;
    ann.write("Secret title").await;
    let broken = ann.add("Secret title of a broken change");
    ann.send(&broken[..broken.len() - 2]).await;
    let comment = json!({ "part": "topic/1/2", "text": "Secret comment" });
    assert_eq!(
        world
            .post("bentoken", &format!("{map}/threads"), comment)
            .await
            .0,
        201
    );
    let wrong = json!({ "part": "Secret part", "text": 3 });
    assert_eq!(
        world
            .post("bentoken", &format!("{map}/threads"), wrong)
            .await
            .0,
        400
    );
    world
        .put(
            "anntoken",
            &format!("{map}/access/people/evetoken"),
            json!({ "role": "viewer" }),
        )
        .await;
    ann.say(json!({ "type": "select", "parts": ["Secret selection"] }))
        .await;
    ann.wait_for("closed").await;
    // Errors of the database quote values.
    world
        .sql("ALTER TABLE comments ADD CHECK (body NOT LIKE '%forbidden%')")
        .await;
    let comment = json!({ "part": "topic/1/2", "text": "Secret and forbidden" });
    assert_eq!(
        world
            .post("bentoken", &format!("{map}/threads"), comment)
            .await
            .0,
        503
    );
    world.relations.go_down();
    assert_eq!(
        world
            .send("anntoken", Method::DELETE, &map, "")
            .await
            .status(),
        503
    );

    let log = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    for hidden in ["token", "Secret", "forbidden", "example.org", &secret] {
        assert!(!log.contains(hidden), "\"{hidden}\" is in the log:\n{log}");
    }
    let events: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let refused: Vec<&Value> = events
        .iter()
        .map(|event| &event["fields"])
        .filter(|fields| fields["message"] == "an invitation was refused")
        .collect();
    assert_eq!(refused[0]["invitation"], json!(invitation));
    assert_eq!(refused[0]["reason"], "for another address");
    assert_eq!(refused[1]["reason"], "unknown, used or withdrawn");
    assert!(log.contains("SQLSTATE 23514"), "{log}");
    assert!(log.contains("/v1/maps/{map}/access/people/{user}"));
}
