//! Many people on many maps, for the development server of `dev.rs`.
//!
//!     cargo run --release -p cybermind-server --example load -- [options]
//!
//! `--port 8787,8788` several servers with one database, `--maps 200` and
//! `--people 3` on each, `--crowd 50` people on one more map, `--topics 200` in
//! each map, `--pause 2000` milliseconds between two changes of a person,
//! `--seconds 60`.
//!
//! It measures how long the server takes to confirm a change and to bring it to
//! the others, and checks at the end that every confirmed change is there.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use cybermind_core::{Document, Sheet, TopicTree};
use cybermind_sync::Shared;
use futures_util::future::join_all;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::task::LocalSet;
use tokio::time::{Instant as Time, sleep, sleep_until, timeout, timeout_at};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// Threads for the people.
const THREADS: usize = 4;
/// Begins the titles of new topics, before the time and a semicolon.
const MARK: &[u8] = b"sent-at ";
/// Everyone opens their map within this time.
const ARRIVAL: Duration = Duration::from_secs(5);
/// Time for the last answers.
const REST: Duration = Duration::from_secs(5);

struct Plan {
    ports: Vec<u16>,
    maps: usize,
    people: usize,
    crowd: usize,
    topics: usize,
    pause: Duration,
    duration: Duration,
}

impl Plan {
    fn read() -> Result<Plan> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let mut options: HashMap<&str, &str> = HashMap::new();
        for pair in arguments.chunks(2) {
            let [name, value] = pair else {
                bail!("{} has no value", pair[0]);
            };
            options.insert(name, value);
        }
        let mut take = |name, default| options.remove(name).unwrap_or(default);
        let plan = Plan {
            ports: take("--port", "8787")
                .split(',')
                .map(str::parse)
                .collect::<Result<_, _>>()?,
            maps: take("--maps", "200").parse()?,
            people: take("--people", "3").parse()?,
            crowd: take("--crowd", "50").parse()?,
            topics: take("--topics", "200").parse()?,
            pause: Duration::from_millis(take("--pause", "2000").parse()?),
            duration: Duration::from_secs(take("--seconds", "60").parse()?),
        };
        ensure!(options.is_empty(), "unknown: {:?}", options.keys());
        Ok(plan)
    }

    fn port(&self, number: usize) -> u16 {
        self.ports[number % self.ports.len()]
    }
}

/// What someone has seen, in milliseconds.
#[derive(Default)]
struct Report {
    confirmed: Vec<f64>,
    delivered: Vec<f64>,
    /// Titles of confirmed changes.
    titles: Vec<String>,
}

fn main() -> Result<()> {
    let plan = Plan::read()?;
    let start = Instant::now();
    let runtime = tokio::runtime::Runtime::new()?;
    let maps = runtime.block_on(share_all(&plan))?;
    println!("{} maps shared in {:.1?}", maps.len(), start.elapsed());
    let begin = Instant::now() + 2 * ARRIVAL;
    let reports: Vec<(usize, Report)> = std::thread::scope(|scope| {
        let (plan, maps) = (&plan, &maps);
        let threads = (0..THREADS).map(|n| scope.spawn(move || work(plan, maps, n, start, begin)));
        let threads: Vec<_> = threads.collect();
        let reports = threads
            .into_iter()
            .map(|thread| thread.join().expect("a thread failed"));
        reports.flatten().collect()
    });
    print(&plan, &maps, &reports);
    runtime.block_on(check(&plan, &maps, &reports))
}

async fn share_all(plan: &Plan) -> Result<Vec<String>> {
    let topics = (0..plan.topics).map(|index| TopicTree::new(format!("Topic {index}")));
    let root = TopicTree::new("root").with(topics);
    let document = Document::from_sheet(Sheet::from_tree("Map", root));
    let client = reqwest::Client::new();
    let mut maps = Vec::new();
    for number in 0..=plan.maps {
        let state = Shared::new(&document, Box::new(HashMap::new()))?.state();
        let url = format!("http://127.0.0.1:{}/v1/maps", plan.port(0));
        // Everyone else is of the same organization.
        let owner = format!("owner{number}.team{number}");
        let request = client.post(&url).bearer_auth(&owner).body(state);
        let answer = request.send().await?.error_for_status()?.text().await?;
        let answer: Value = serde_json::from_str(&answer)?;
        let map = answer["map"].as_str().context("no map")?.to_owned();
        let access = format!("{url}/{map}/access/organizations/team{number}");
        let request = client.put(access).bearer_auth(&owner);
        let request = request.header("content-type", "application/json");
        request
            .body(r#"{"role":"editor"}"#)
            .send()
            .await?
            .error_for_status()?;
        maps.push(map);
    }
    Ok(maps)
}

/// The people of one thread. The last map has the crowd.
fn work(
    plan: &Plan,
    maps: &[String],
    thread: usize,
    start: Instant,
    begin: Instant,
) -> Vec<(usize, Report)> {
    let mut people = Vec::new();
    for number in 0..maps.len() {
        let count = if number == plan.maps {
            plan.crowd
        } else {
            plan.people
        };
        people.extend((0..count).map(|person| (number, person)));
    }
    let mine: Vec<(usize, usize)> = people.into_iter().skip(thread).step_by(THREADS).collect();
    let count = mine.len();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let work = async {
        let last = Time::from_std(begin + plan.duration + 2 * REST);
        let people = mine
            .into_iter()
            .enumerate()
            .map(|(index, (map, person))| async move {
                let token = format!("person{person}of{map}.team{map}");
                let port = plan.port(person);
                let offset = plan.pause.mul_f64((index * 7919 % 1000) as f64 / 1000.);
                let work = async {
                    // Not all in the same moment, neither here nor there.
                    sleep(ARRIVAL.mul_f64(index as f64 / count as f64)).await;
                    let connection = connect(port, &token, &maps[map]).await?;
                    let end = begin + plan.duration;
                    edit(plan, connection, start, begin + offset, end).await
                };
                let report = timeout_at(last, work).await.context("no end")?;
                Ok::<_, anyhow::Error>((map, report.with_context(|| format!("{token} stopped"))?))
            });
        let mut reports = Vec::new();
        for report in join_all(people).await {
            match report {
                Ok(report) => reports.push(report),
                Err(problem) => println!("{problem:#}"),
            }
        }
        reports
    };
    match runtime {
        Ok(runtime) => runtime.block_on(LocalSet::new().run_until(work)),
        Err(_) => Vec::new(),
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Returns the connection with the map as it is.
async fn connect(port: u16, token: &str, map: &str) -> Result<(Socket, Shared)> {
    let url = format!("ws://127.0.0.1:{port}/v1/maps/{map}/live");
    let mut request = url.into_client_request()?;
    let protocols = format!("cybermind.v1, bearer.{token}").parse()?;
    request
        .headers_mut()
        .insert("sec-websocket-protocol", protocols);
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await?;
    socket.send(Message::text(r#"{"type":"hello"}"#)).await?;
    while let Some(message) = socket.next().await {
        match message? {
            Message::Binary(state) => {
                return Ok((socket, Shared::open(&state, Box::new(HashMap::new()))?));
            }
            Message::Text(text) => ensure!(text.contains("welcome"), "{text}"),
            _ => {}
        }
    }
    bail!("the server hung up")
}

/// Adds topics until the end. The changes of others are not merged here, so
/// that this program does not slow down the server on the same computer.
async fn edit(
    plan: &Plan,
    (mut socket, mut shared): (Socket, Shared),
    start: Instant,
    mut next: Instant,
    end: Instant,
) -> Result<Report> {
    let mut report = Report::default();
    let mut waiting: HashMap<u32, (Instant, String)> = HashMap::new();
    let mut number = 0;
    let past = |from: Instant| from.elapsed().as_secs_f64() * 1000.;
    while next < end || (!waiting.is_empty() && Instant::now() < end + REST) {
        let wake = if next < end { next } else { end + REST };
        tokio::select! {
            () = sleep_until(Time::from_std(wake)) => {
                if next >= end { break }
                number += 1;
                let title = format!("sent-at {};{number}", start.elapsed().as_micros());
                let (_, update) = shared.change(|document| {
                    let sheet = &mut document.sheets[0];
                    sheet.insert(sheet.root, 0, TopicTree::new(title.as_str()));
                })?;
                let update = update.context("nothing changed")?;
                waiting.insert(number, (Instant::now(), title));
                let message = [&number.to_be_bytes()[..], &update].concat();
                socket.send(Message::binary(message)).await?;
                next += plan.pause;
            }
            message = socket.next() => match message.context("the server hung up")?? {
                Message::Binary(update) => {
                    let now = start.elapsed().as_micros() as f64;
                    let times = sent_at(&update).into_iter();
                    report.delivered.extend(times.map(|time| (now - time) / 1000.));
                }
                Message::Text(text) => {
                    let message: Value = serde_json::from_str(&text)?;
                    match message["type"].as_str() {
                        Some("confirmed") => {
                            let number = message["number"].as_u64().unwrap_or_default() as u32;
                            let (sent, title) = waiting.remove(&number).context("what?")?;
                            report.confirmed.push(past(sent));
                            report.titles.push(title);
                        }
                        Some("alive" | "people") => {}
                        _ => bail!("{text}"),
                    }
                }
                _ => {}
            },
        }
    }
    ensure!(
        waiting.is_empty(),
        "{} changes have no answer",
        waiting.len()
    );
    // Others may still be sending.
    let rest = async { while socket.next().await.is_some() {} };
    let _ = timeout(Duration::from_millis(500), rest).await;
    sleep(Duration::from_millis(100)).await;
    Ok(report)
}

/// Finds the times in the titles of new topics.
fn sent_at(update: &[u8]) -> Vec<f64> {
    let places = update.windows(MARK.len()).enumerate();
    let places = places.filter(|(_, part)| *part == MARK);
    let times = places.filter_map(|(place, _)| {
        let rest = &update[place + MARK.len()..];
        let end = rest.iter().position(|byte| *byte == b';')?;
        std::str::from_utf8(&rest[..end]).ok()?.parse().ok()
    });
    times.collect()
}

fn print(plan: &Plan, maps: &[String], reports: &[(usize, Report)]) {
    let seconds = plan.duration.as_secs_f64();
    let is_crowd = |map: usize| map == maps.len() - 1;
    for (name, of_crowd) in [("many maps", false), ("one map", true)] {
        let group = reports.iter().filter(|(map, _)| is_crowd(*map) == of_crowd);
        let group: Rc<[&Report]> = group.map(|(_, report)| report).collect();
        let all = |pick: fn(&Report) -> &Vec<f64>| {
            let mut times: Vec<f64> = group.iter().flat_map(|r| pick(r)).copied().collect();
            times.sort_by(f64::total_cmp);
            times
        };
        println!("{name}: {} people", group.len());
        for (what, times) in [
            ("confirmed", all(|report| &report.confirmed)),
            ("delivered", all(|report| &report.delivered)),
        ] {
            let at = |part: f64| {
                let index = (times.len() as f64 * part) as usize;
                times
                    .get(index.min(times.len().saturating_sub(1)))
                    .copied()
                    .unwrap_or_default()
            };
            println!(
                "  {what}: {} ({:.0} per second), ms: median {:.1}, 95 % {:.1}, 99 % {:.1}, longest {:.1}",
                times.len(),
                times.len() as f64 / seconds,
                at(0.5),
                at(0.95),
                at(0.99),
                at(1.)
            );
        }
    }
}

async fn check(plan: &Plan, maps: &[String], reports: &[(usize, Report)]) -> Result<()> {
    let mut lost = 0;
    for (number, map) in maps.iter().enumerate() {
        let token = format!("owner{number}.team{number}");
        let (_, shared) = connect(plan.port(0), &token, map).await?;
        let topics = shared.document().sheets[0].topics.values();
        let there: HashSet<&str> = topics.map(|topic| topic.content.title.as_str()).collect();
        let of_map = reports.iter().filter(|(of, _)| *of == number);
        let mut titles = of_map.flat_map(|(_, report)| &report.titles);
        lost += titles
            .by_ref()
            .filter(|title| !there.contains(title.as_str()))
            .count();
    }
    ensure!(lost == 0, "{lost} confirmed changes are lost");
    let confirmed: usize = reports.iter().map(|(_, r)| r.titles.len()).sum();
    println!("All {confirmed} confirmed changes are there.");
    let people = plan.maps * plan.people + plan.crowd;
    let stopped = people - reports.len();
    ensure!(
        stopped == 0,
        "{stopped} of {people} people did not get to the end"
    );
    Ok(())
}
