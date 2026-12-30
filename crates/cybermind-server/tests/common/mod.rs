//! What the tests share: servers with a database of their own, and people.
#![allow(dead_code)]

pub mod names;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use cybermind_core::{Document, Sheet, TopicTree};
use cybermind_server::adapters::http::{router, serve};
use cybermind_server::adapters::postgres::Postgres;
use cybermind_server::application::ports::Relations;
use cybermind_server::assemble;
use cybermind_server::domain::MapId;
use cybermind_server::domain::limits::Capacity;
use cybermind_server::domain::person::{Grant, Member, OrganizationId, Subject, UserId};
use cybermind_server::domain::refusal::Outage;
use cybermind_server::domain::role::Role;
use cybermind_sync::Shared;
use futures_util::{SinkExt, StreamExt};
use names::Names;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use uuid::Uuid;

/// Longest wait for something that should happen at once.
const SOON: Duration = Duration::from_secs(5);

/// Names a database that the tests may use, as in the README.
const DATABASE: &str = "CYBERMIND_TEST_DATABASE";

/// One or more servers with tables that nobody else uses.
pub struct World {
    pub database: Postgres,
    pub relations: Arc<Moody>,
    base_url: String,
    schema: String,
    capacity: Capacity,
    servers: Vec<(SocketAddr, JoinHandle<()>)>,
    client: reqwest::Client,
}

impl World {
    pub async fn new() -> World {
        World::with(Capacity::default()).await
    }

    pub async fn with(capacity: Capacity) -> World {
        let base_url = std::env::var(DATABASE);
        let base_url = base_url.unwrap_or_else(|_| panic!("{DATABASE} is not set, see README.md"));
        let schema = format!("test_{}", Uuid::new_v4().simple());
        execute(&base_url, format!("CREATE SCHEMA {schema}")).await;
        let mark = if base_url.contains('?') { '&' } else { '?' };
        let url = format!("{base_url}{mark}options=-c%20search_path%3D{schema}");
        let database = Postgres::connect(&url, 8).await.unwrap();
        let mut world = World {
            relations: Arc::new(Moody {
                inner: database.clone(),
                mood: AtomicU8::new(0),
                left: Mutex::default(),
            }),
            database,
            base_url,
            schema,
            capacity,
            servers: Vec::new(),
            client: reqwest::Client::new(),
        };
        world.start().await;
        world
    }

    /// Starts one more server with the same database. New people use it.
    pub async fn start(&mut self) {
        let relations = self.relations.clone();
        let server = assemble(&self.database, Arc::new(Names), relations, self.capacity);
        let server = server.await.unwrap();
        let app = router(
            server,
            self.database.clone(),
            &["https://app.example".into()],
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(serve(listener, app, std::future::pending()));
        self.servers.push((address, task));
    }

    /// Ends the last server without a word, as if it had crashed.
    pub fn kill(&mut self) {
        self.servers.pop().unwrap().1.abort();
    }

    pub fn address(&self) -> SocketAddr {
        self.servers.last().unwrap().0
    }

    pub async fn send(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: impl Into<reqwest::Body>,
    ) -> reqwest::Response {
        let url = format!("http://{}{path}", self.address());
        let request = self.client.request(method, url).bearer_auth(token);
        let request = request
            .header("content-type", "application/json")
            .body(body);
        request.send().await.unwrap()
    }

    /// Returns the status and the answer, which is null if it is empty.
    pub async fn ask(&self, token: &str, method: Method, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let response = self.send(token, method, path, body).await;
        let status = response.status().as_u16();
        let text = response.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or_default())
    }

    pub async fn get(&self, token: &str, path: &str) -> (u16, Value) {
        self.ask(token, Method::GET, path, Value::Null).await
    }

    pub async fn post(&self, token: &str, path: &str, body: Value) -> (u16, Value) {
        self.ask(token, Method::POST, path, body).await
    }

    pub async fn put(&self, token: &str, path: &str, body: Value) -> (u16, Value) {
        self.ask(token, Method::PUT, path, body).await
    }

    pub async fn delete(&self, token: &str, path: &str) -> (u16, Value) {
        self.ask(token, Method::DELETE, path, Value::Null).await
    }

    /// Shares a small map, and returns its address.
    pub async fn share(&self, token: &str) -> String {
        let response = self
            .send(token, Method::POST, "/v1/maps", shared().state())
            .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let answer: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
        format!("/v1/maps/{}", answer["map"].as_str().unwrap())
    }

    /// Invites someone, who accepts.
    pub async fn invite(&self, owner: &str, map: &str, token: &str, role: &str) {
        let secret = self.invitation(owner, map, token, role).await;
        let accept = json!({ "secret": secret });
        let (status, answer) = self.post(token, "/v1/invitations/accept", accept).await;
        assert_eq!((status, &answer["role"]), (200, &json!(role)));
    }

    pub async fn invitation(&self, owner: &str, map: &str, token: &str, role: &str) -> String {
        let name = token.split('.').next().unwrap();
        let input = json!({ "address": format!("{name}@example.org"), "role": role });
        let (status, answer) = self.post(owner, &format!("{map}/invitations"), input).await;
        assert_eq!(status, 201, "{answer}");
        answer["secret"].as_str().unwrap().to_owned()
    }

    pub async fn open(&self, token: &str, map: &str) -> App {
        self.join(token, map, shared(), false).await.unwrap()
    }

    /// Connects again with what the app had, or for the first time. The error
    /// is the reason why the connection was closed.
    pub async fn join(
        &self,
        token: &str,
        map: &str,
        shared: Shared,
        has_map: bool,
    ) -> Result<App, String> {
        let mut socket = self.connect(token, map).await;
        let version = has_map.then(|| BASE64_STANDARD.encode(shared.version()));
        let hello = json!({ "type": "hello", "version": version }).to_string();
        // A refused connection may be over already.
        let _ = socket.send(Message::text(hello)).await;
        let mut app = App {
            socket,
            shared,
            welcome: Value::Null,
            heard: Vec::new(),
            number: 0,
        };
        app.welcome = match app.hear().await {
            Heard::Message(message) if message["type"] == "welcome" => message,
            Heard::Message(message) => return Err(message["reason"].as_str().unwrap().into()),
            other => panic!("no welcome but {other:?}"),
        };
        let Heard::Update(update) = app.hear().await else {
            panic!("the welcome has no update");
        };
        if has_map {
            app.shared.receive(&update).unwrap();
        } else {
            app.shared = Shared::open(&update, Box::new(HashMap::new())).unwrap();
        }
        Ok(app)
    }

    pub async fn connect(
        &self,
        token: &str,
        map: &str,
    ) -> WebSocketStream<MaybeTlsStream<TcpStream>> {
        let url = format!("ws://{}{map}/live", self.address());
        let mut request = url.into_client_request().unwrap();
        let protocols = format!("cybermind.v1, bearer.{token}").parse().unwrap();
        request
            .headers_mut()
            .insert("sec-websocket-protocol", protocols);
        tokio_tungstenite::connect_async(request).await.unwrap().0
    }

    /// Sends a request, and hangs up after a while without reading the answer.
    pub async fn hang_up(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: &str,
        after: Duration,
    ) {
        let _socket = self.request(token, method, path, body).await;
        tokio::time::sleep(after).await;
    }

    /// Sends a request. The answer is for whoever reads it.
    pub async fn request(&self, token: &str, method: Method, path: &str, body: &str) -> TcpStream {
        let mut socket = TcpStream::connect(self.address()).await.unwrap();
        let length = body.len();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nhost: test\r\nauthorization: Bearer {token}\r\n\
             content-type: application/json\r\ncontent-length: {length}\r\n\r\n{body}"
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        socket
    }

    /// Locks all maps, as another server does that has stopped in the middle of
    /// a change. Ends when the result is dropped.
    pub async fn lock_maps(&self) -> sqlx::PgConnection {
        use sqlx::Connection;
        let connection = sqlx::PgConnection::connect(&self.base_url).await;
        let mut connection = connection.unwrap();
        let sql = format!("BEGIN; SELECT FROM {}.maps FOR UPDATE", self.schema);
        let query = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
        query.execute(&mut connection).await.unwrap();
        connection
    }

    /// Waits until this SQL gives the number.
    pub async fn wait_until(&self, sql: &'static str, number: i64, time: Duration) {
        let reached = async {
            while self.count(sql).await != number {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let reached = timeout(time, reached).await;
        assert!(reached.is_ok(), "{sql} never was {number}");
    }

    /// Runs SQL on the tables of this world.
    pub async fn sql(&self, sql: &'static str) -> u64 {
        let done = sqlx::query(sql).execute(self.database.pool()).await;
        done.unwrap().rows_affected()
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(self.database.pool())
            .await
            .unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for (_, task) in &self.servers {
            task.abort();
        }
        let (url, schema) = (self.base_url.clone(), self.schema.clone());
        let clean = async move { execute(&url, format!("DROP SCHEMA {schema} CASCADE")).await };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let thread = std::thread::spawn(move || runtime.unwrap().block_on(clean));
        // A test that has failed says more than this.
        let _ = thread.join();
    }
}

async fn execute(url: &str, sql: String) {
    use sqlx::Connection;
    let mut connection = sqlx::PgConnection::connect(url).await.expect("no database");
    let query = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
    query.execute(&mut connection).await.unwrap();
}

/// Relationships as they are in the database, unless the service has a problem
/// or knows of someone who has left their organization.
pub struct Moody {
    inner: Postgres,
    mood: AtomicU8,
    left: Mutex<HashSet<UserId>>,
}

const DOWN: u8 = 1;
const SILENT: u8 = 2;

impl Moody {
    /// Every question gets an error.
    pub fn go_down(&self) {
        self.mood.store(DOWN, Ordering::SeqCst);
    }

    /// Every question stays open.
    pub fn go_silent(&self) {
        self.mood.store(SILENT, Ordering::SeqCst);
    }

    pub fn recover(&self) {
        self.mood.store(0, Ordering::SeqCst);
    }

    pub fn leave_organization(&self, user: &str) {
        self.left.lock().unwrap().insert(UserId(user.into()));
    }

    async fn answer(&self) -> Result<&Postgres, Outage> {
        match self.mood.load(Ordering::SeqCst) {
            DOWN => Err(Outage::new("relations", "a test")),
            SILENT => std::future::pending().await,
            _ => Ok(&self.inner),
        }
    }

    fn has_left(&self, user: &UserId) -> bool {
        self.left.lock().unwrap().contains(user)
    }
}

#[async_trait]
impl Relations for Moody {
    async fn role(&self, map: MapId, member: &Member) -> Result<Option<Role>, Outage> {
        let mut member = member.clone();
        if self.has_left(&member.user) {
            member.organization = None;
        }
        self.answer().await?.role(map, &member).await
    }

    async fn is_member(
        &self,
        organization: &OrganizationId,
        user: &UserId,
    ) -> Result<bool, Outage> {
        let is_member = self.answer().await?.is_member(organization, user).await?;
        Ok(is_member && !self.has_left(user))
    }

    async fn grants(&self, map: MapId) -> Result<Vec<Grant>, Outage> {
        self.answer().await?.grants(map).await
    }

    async fn own(&self, map: MapId, owner: &UserId) -> Result<(), Outage> {
        self.answer().await?.own(map, owner).await
    }

    async fn grant(&self, map: MapId, subject: &Subject, role: Role) -> Result<(), Outage> {
        self.answer().await?.grant(map, subject, role).await
    }

    async fn withdraw(&self, map: MapId, subject: &Subject) -> Result<(), Outage> {
        self.answer().await?.withdraw(map, subject).await
    }

    async fn hand_over(&self, map: MapId, from: &UserId, to: &UserId) -> Result<bool, Outage> {
        self.answer().await?.hand_over(map, from, to).await
    }

    async fn withdraw_others(&self, map: MapId) -> Result<(), Outage> {
        self.answer().await?.withdraw_others(map).await
    }

    async fn forget(&self, map: MapId) -> Result<(), Outage> {
        self.answer().await?.forget(map).await
    }
}

#[derive(Debug)]
pub enum Heard {
    Update(Vec<u8>),
    Message(Value),
    /// The reason in the last frame.
    Closed(String),
    /// Nobody is there any more.
    Gone,
}

/// Someone's app with an open map. It does what `PROTOCOL.md` says.
pub struct App {
    pub socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pub shared: Shared,
    pub welcome: Value,
    /// Messages that nobody waited for.
    pub heard: Vec<Value>,
    number: u32,
}

impl App {
    /// The next message, whatever it is.
    pub async fn hear(&mut self) -> Heard {
        self.hear_within(SOON).await.expect("nothing was heard")
    }

    async fn hear_within(&mut self, time: Duration) -> Option<Heard> {
        let next = async {
            loop {
                match self.socket.next().await {
                    Some(Ok(Message::Binary(update))) => return Heard::Update(update.to_vec()),
                    Some(Ok(Message::Text(text))) => {
                        let message: Value = serde_json::from_str(&text).unwrap();
                        if message["type"] != "alive" {
                            return Heard::Message(message);
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        let reason = frame.map(|frame| frame.reason.to_string());
                        return Heard::Closed(reason.unwrap_or_default());
                    }
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => return Heard::Gone,
                }
            }
        };
        timeout(time, next).await.ok()
    }

    /// Waits for a message of this type. Merges changes that come before it.
    pub async fn wait_for(&mut self, kind: &str) -> Value {
        self.wait_long_for(kind, SOON).await
    }

    pub async fn wait_long_for(&mut self, kind: &str, time: Duration) -> Value {
        if let Some(index) = self
            .heard
            .iter()
            .position(|message| message["type"] == kind)
        {
            return self.heard.remove(index);
        }
        let end = tokio::time::Instant::now() + time;
        loop {
            let left = end.saturating_duration_since(tokio::time::Instant::now());
            match self.hear_within(left).await {
                Some(Heard::Message(message)) if message["type"] == kind => return message,
                Some(Heard::Message(message)) => self.heard.push(message),
                Some(Heard::Update(update)) => drop(self.shared.receive(&update).unwrap()),
                other => panic!("no {kind} but {other:?}"),
            }
        }
    }

    /// Waits until there is a topic with this title.
    pub async fn see(&mut self, title: &str) {
        while !titles(&self.shared).contains(title) {
            match self.hear().await {
                Heard::Update(update) => drop(self.shared.receive(&update).unwrap()),
                Heard::Message(message) => self.heard.push(message),
                other => panic!("no {title} but {other:?}"),
            }
        }
    }

    /// Checks that no change comes for a while.
    pub async fn see_nothing(&mut self) {
        let end = tokio::time::Instant::now() + Duration::from_millis(400);
        loop {
            let left = end.saturating_duration_since(tokio::time::Instant::now());
            match self.hear_within(left).await {
                None | Some(Heard::Gone | Heard::Closed(_)) => return,
                Some(Heard::Message(message)) => self.heard.push(message),
                Some(Heard::Update(_)) => panic!("a change has arrived"),
            }
        }
    }

    /// Adds a subtopic to the root, and returns the change.
    pub fn add(&mut self, title: &str) -> Vec<u8> {
        let changed = self.shared.change(|document| {
            let sheet = &mut document.sheets[0];
            sheet.insert(sheet.root, 0, TopicTree::new(title));
        });
        changed.unwrap().1.unwrap()
    }

    /// Sends a change and returns the answer.
    pub async fn send(&mut self, update: &[u8]) -> Value {
        self.number += 1;
        self.send_without_waiting(update).await;
        let number = self.number;
        loop {
            match self.hear().await {
                Heard::Message(answer) if answer["number"] == number => return answer,
                Heard::Message(closed) if closed["type"] == "closed" => return closed,
                Heard::Message(message) => self.heard.push(message),
                Heard::Update(update) => drop(self.shared.receive(&update).unwrap()),
                other => panic!("no answer but {other:?}"),
            }
        }
    }

    pub async fn send_without_waiting(&mut self, update: &[u8]) {
        let message = [&self.number.to_be_bytes()[..], update].concat();
        self.socket.send(Message::binary(message)).await.unwrap();
    }

    /// Adds a topic, and waits until the server has stored it.
    pub async fn write(&mut self, title: &str) {
        let update = self.add(title);
        let answer = self.send(&update).await;
        assert_eq!(answer["type"], "confirmed", "{answer}");
    }

    pub async fn say(&mut self, message: Value) {
        self.socket
            .send(Message::text(message.to_string()))
            .await
            .unwrap();
    }
}

pub fn document() -> Document {
    let root = TopicTree::new("root").with([TopicTree::new("first")]);
    Document::from_sheet(Sheet::from_tree("Map", root))
}

pub fn shared() -> Shared {
    Shared::new(&document(), Box::new(HashMap::new())).unwrap()
}

pub fn titles(shared: &Shared) -> HashSet<String> {
    let topics = shared.document().sheets[0].topics.values();
    topics.map(|topic| topic.content.title.clone()).collect()
}
