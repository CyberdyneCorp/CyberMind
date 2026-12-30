//! The client of the app with the real server.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::World;
use cybermind_core::{Blob, Document, Picture, Sheet, TopicId, TopicTree};
use cybermind_live::{Account, Api, Heard, Link, Live, Over, Problem, Role, Say, connect};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tokio::task::JoinHandle;
use tokio::time::timeout;

const SOON: Duration = Duration::from_secs(10);

fn api(world: &World, token: &str) -> Api {
    Api::new(Account {
        server: format!("http://{}", world.address()),
        app: "https://app.example/".to_owned(),
        token: token.to_owned(),
        organization: None,
    })
    .unwrap()
}

fn document() -> Document {
    let tree = TopicTree::new("root").with([TopicTree::new("a")]);
    Document::from_sheet(Sheet::from_tree("Map", tree))
}

fn picture(size: usize) -> Picture {
    let data: Vec<u8> = (0..size).map(|i| (i * i / 7) as u8).collect();
    Picture {
        data: data.into(),
        width: 40.,
        height: 40.,
        source: String::new(),
    }
}

/// The open map of one person, as the app has it.
struct App {
    api: Api,
    live: Live,
    says: UnboundedSender<Say>,
    heard: UnboundedReceiver<Heard>,
    task: JoinHandle<()>,
}

fn talk(
    api: &Api,
    map: &str,
    version: Option<Vec<u8>>,
) -> (
    UnboundedSender<Say>,
    UnboundedReceiver<Heard>,
    JoinHandle<()>,
) {
    let (says, to_say) = unbounded();
    let (sender, heard) = unbounded();
    // It runs in another thread in the desktop app, so it has to be `Send`.
    let task = connect(api.clone(), map.to_owned(), version, to_say, sender);
    (says, heard, tokio::spawn(task))
}

impl App {
    async fn share(world: &World, token: &str, document: &Document) -> App {
        let api = api(world, token);
        let prepared = Live::prepare(document).unwrap();
        let map = api.share(prepared.state()).await.unwrap();
        for (digest, file) in prepared.files() {
            api.upload(&map, digest, &file).await.unwrap();
        }
        let live = prepared.shared(map.clone());
        let (says, heard, task) = talk(&api, &map, Some(live.version()));
        let mut app = App {
            api,
            live,
            says,
            heard,
            task,
        };
        app.until(|live| live.link() == Link::Online).await;
        app
    }

    async fn join(world: &World, token: &str, map: &str) -> Result<App, Option<String>> {
        let api = api(world, token);
        let (says, mut heard, task) = talk(&api, map, None);
        let welcome = match timeout(SOON, heard.next()).await.unwrap().unwrap() {
            Heard::Welcome(welcome) => welcome,
            Heard::Closed(reason) => return Err(reason),
            other => panic!("{other:?} comes first"),
        };
        let Heard::Update(state) = timeout(SOON, heard.next()).await.unwrap().unwrap() else {
            panic!("the map does not follow");
        };
        let live = Live::open(map.to_owned(), welcome, &state).unwrap();
        Ok(App {
            api,
            live,
            says,
            heard,
            task,
        })
    }

    fn speak(&mut self) {
        for say in self.live.say() {
            self.says.unbounded_send(say).ok();
        }
    }

    async fn until(&mut self, done: impl Fn(&Live) -> bool) {
        let waiting = async {
            loop {
                self.speak();
                if done(&self.live) {
                    break;
                }
                let news = self.heard.next().await.expect("the connection is over");
                self.live.hear(news);
            }
        };
        timeout(SOON, waiting).await.expect("nothing happens");
    }

    async fn reconnect(&mut self) {
        self.task.abort();
        self.live.hear(Heard::Closed(None));
        let version = Some(self.live.version());
        (self.says, self.heard, self.task) = talk(&self.api, &self.live.map, version);
        self.until(|live| live.link() == Link::Online).await;
    }

    fn add(&mut self, title: &str, image: Option<Picture>) -> TopicId {
        let (id, changed) = self.live.change(None, |document| {
            let sheet = &mut document.sheets[0];
            let id = sheet.append(sheet.root, TopicTree::new(title));
            sheet.edit(id, |content| content.image = image);
            id
        });
        assert!(changed);
        id
    }
}

fn has(live: &Live, title: &str) -> bool {
    let mut topics = live.document().sheets[0].topics.values();
    topics.any(|topic| topic.content.title == title)
}

async fn invite(owner: &App, world: &World, token: &str, role: Role) -> App {
    let map = owner.live.map.clone();
    let address = format!("{token}@example.org");
    let secret = owner.api.invite(&map, &address, role).await.unwrap();
    assert_eq!(api(world, token).accept(&secret).await.unwrap(), map);
    App::join(world, token, &map).await.unwrap()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_people_share_a_map_with_pictures() {
    let world = World::new().await;
    let mut first = document();
    let root = first.sheets[0].root;
    first.sheets[0].edit(root, |content| content.image = Some(picture(500)));
    let mut ann = App::share(&world, "ann", &first).await;
    let mut ben = invite(&ann, &world, "ben", Role::Editor).await;
    ben.until(|live| live.missing_files() == 0).await;
    assert!(ben.live.document().sheets == ann.live.document().sheets);

    ann.add("hers", Some(picture(900)));
    ben.add("his", None);
    ben.speak();
    ann.until(|live| has(live, "his") && !live.owes()).await;
    ben.until(|live| has(live, "hers") && !live.owes() && live.missing_files() == 0)
        .await;
    assert!(ben.live.document().sheets == ann.live.document().sheets);

    ann.live.select(vec!["topic/1/2".to_owned()]);
    ann.speak();
    let selected = |live: &Live| {
        live.people()
            .iter()
            .any(|person| !person.selection.is_empty())
    };
    ben.until(selected).await;
    assert_eq!(ben.live.people()[0].name, "Ann");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn changes_larger_than_a_message_arrive() {
    let world = World::new().await;
    let mut ann = App::share(&world, "ann", &document()).await;
    let mut ben = invite(&ann, &world, "ben", Role::Viewer).await;
    let note: String = (0..300_000).map(|i| format!("{i} ")).collect();
    assert!(note.len() > 1 << 20);
    let long = note.clone();
    ann.live.change(None, |document| {
        let root = document.sheets[0].root;
        document.sheets[0].edit(root, |content| content.note = long);
    });
    ann.until(|live| !live.owes()).await;
    let root = ann.live.document().sheets[0].root;
    ben.until(|live| live.document().sheets[0].content(root).note == note)
        .await;
    // It is more than a message for someone who comes later, too.
    let late = App::join(&world, "ben", &ann.live.map).await.ok().unwrap();
    assert!(late.live.document().sheets[0].content(root).note == note);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn work_without_a_connection_is_sent_later() {
    let world = World::new().await;
    let mut ann = App::share(&world, "ann", &document()).await;
    let mut ben = invite(&ann, &world, "ben", Role::Editor).await;
    ann.live.hear(Heard::Closed(None));
    ann.add("offline", Some(picture(700)));
    ben.add("meanwhile", None);
    ben.until(|live| !live.owes()).await;
    ann.reconnect().await;
    ann.until(|live| !live.owes() && has(live, "meanwhile"))
        .await;
    ben.until(|live| has(live, "offline") && live.missing_files() == 0)
        .await;
    assert!(ben.live.document().sheets == ann.live.document().sheets);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn roles_and_the_end_of_access_are_noticed() {
    let world = World::new().await;
    let mut ann = App::share(&world, "ann", &document()).await;
    let mut ben = invite(&ann, &world, "ben", Role::Editor).await;
    let map = ann.live.map.clone();

    let access = ann.api.access(&map).await.unwrap();
    let roles: BTreeSet<_> = access.people.iter().map(|grant| grant.role).collect();
    assert_eq!(roles, BTreeSet::from([Role::Editor, Role::Owner]));
    let refused = ben.api.access(&map).await.unwrap_err();
    assert_eq!(refused, Problem::Refused("not-allowed".to_owned()));

    ann.api
        .set_person(&map, "ben", Some(Role::Viewer))
        .await
        .unwrap();
    ben.until(|live| live.link() == Link::Offline).await;
    ben.reconnect().await;
    assert_eq!(ben.live.role(), Role::Viewer);
    assert!(ben.live.locked().is_some());

    ann.api.stop(&map).await.unwrap();
    ben.until(|live| matches!(live.link(), Link::Over(_))).await;
    assert_eq!(ben.live.link(), Link::Over(Over::Stopped));
    // The owner can still take the last changes.
    ann.add("last", None);
    ann.until(|live| !live.owes()).await;
    ann.api.delete(&map).await.unwrap();
    let gone = App::join(&world, "ben", &map).await.err().unwrap();
    assert!(gone.is_some());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn invitations_are_for_one_person_and_one_time() {
    let world = World::new().await;
    let ann = App::share(&world, "ann", &document()).await;
    let map = ann.live.map.clone();
    let invited = ann.api.invite(&map, "ben@example.org", Role::Commenter);
    let secret = invited.await.unwrap();
    let unusable = Problem::Refused("invitation-unusable".to_owned());
    let refused = api(&world, "eve").accept(&secret).await.unwrap_err();
    assert_eq!(refused, unusable);
    assert_eq!(
        App::join(&world, "eve", &map).await.err(),
        Some(Some("unknown".to_owned()))
    );
    assert_eq!(api(&world, "ben").accept(&secret).await.unwrap(), map);

    let invited = ann.api.invite(&map, "eve@example.org", Role::Viewer);
    let secret = invited.await.unwrap();
    let waiting = ann.api.access(&map).await.unwrap().invitations;
    assert_eq!(waiting.len(), 1);
    ann.api
        .withdraw_invitation(&map, &waiting[0].id)
        .await
        .unwrap();
    let refused = api(&world, "eve").accept(&secret).await.unwrap_err();
    assert_eq!(refused, unusable);

    let nobody = api(&world, "").share(Vec::new()).await.unwrap_err();
    assert_eq!(nobody, Problem::Refused("signed-out".to_owned()));
    let file: Blob = vec![0; 33 << 20].into();
    let digest = cybermind_sync::Digest::of(&file);
    let refused = ann.api.upload(&map, digest, &file).await.unwrap_err();
    assert_eq!(refused, Problem::Refused("too-large".to_owned()));
}
