//! Losing the connection over which servers hear of each other. This is a file
//! of its own because it ends that connection for every server that runs, and
//! the files run one after the other.

mod common;

use std::time::Duration;

use common::World;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn everyone_connects_again_after_news_may_have_been_missed() {
    let mut world = World::new().await;
    let map = world.share("ann").await;
    world.invite("ann", &map, "ben", "editor").await;
    let mut ann = world.open("ann", &map).await;
    ann.write("before").await;
    let ended = world
        .sql(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity
             WHERE datname = current_database() AND query LIKE 'LISTEN%'",
        )
        .await;
    assert_eq!(ended, 1);
    assert_eq!(ann.wait_for("closed").await["reason"], "reconnect");

    // Then the server hears of others as before.
    let mut ann = world.join("ann", &map, ann.shared, true).await.unwrap();
    world.start().await;
    let mut ben = world.open("ben", &map).await;
    // It would also find the change by itself, but not as soon as that.
    tokio::time::sleep(Duration::from_millis(300)).await;
    ben.write("after").await;
    ann.see("after").await;
    assert_eq!(ann.shared.document(), ben.shared.document());
}
