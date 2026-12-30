//! Requests to the server for shared maps.

use std::fmt;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use cybermind_core::Blob;
use cybermind_sync::Digest;
use reqwest::{Client, Method, RequestBuilder, Response, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::messages::Role;

/// For small requests, and for those that carry a map or a file.
const SHORT: Duration = Duration::from_secs(30);
const LONG: Duration = Duration::from_secs(600);
/// The largest file of a map.
pub const MAX_FILE: usize = 32 << 20;

/// Where shared maps are, and who asks for them.
#[derive(Clone)]
pub struct Account {
    /// Address of the server, `https` unless it is on this computer.
    pub server: String,
    /// For links to maps: a page with the web app.
    pub app: String,
    pub token: String,
    /// The person's organization, to share maps with all of its members.
    pub organization: Option<String>,
}

/// Why a request did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The server says no, with this code.
    Refused(String),
    /// No answer, or none that makes sense.
    Unreachable,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Problem::Refused(code) = self else {
            return f.write_str("The server cannot be reached. Try again in a moment");
        };
        f.write_str(match code.as_str() {
            "signed-out" => "You are signed out. Sign in again",
            "not-allowed" => "Your role does not allow this",
            "address-not-verified" => "Your account has no confirmed mail address",
            "unknown" => "There is no such map, or you have no access to it",
            "invitation-unusable" => {
                "This invitation cannot be used. It may be too old, used already, or meant for \
                 another mail address"
            }
            "too-large" => "This is too large for a shared map",
            "unknown-person" => "This person must be invited first",
            "too-many" => "That was too much at once. Try again in a moment",
            "unavailable" => "The server has a problem. Try again in a moment",
            _ => "The server does not accept this",
        })
    }
}

impl std::error::Error for Problem {}

impl From<reqwest::Error> for Problem {
    fn from(_: reqwest::Error) -> Problem {
        Problem::Unreachable
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Grant {
    pub user: String,
    /// Missing for people who never opened a map.
    pub name: Option<String>,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OrganizationGrant {
    pub organization: String,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Invitation {
    pub id: String,
    pub address: String,
    pub role: Role,
    /// Milliseconds since 1970.
    pub expires: u64,
}

/// Who may do what with a map.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Access {
    pub people: Vec<Grant>,
    pub organizations: Vec<OrganizationGrant>,
    pub invitations: Vec<Invitation>,
}

#[derive(Clone)]
pub struct Api {
    account: Account,
    server: Url,
    pub(crate) http: Client,
}

impl Api {
    pub fn new(account: Account) -> Result<Api> {
        let server = Url::parse(&account.server).context("the address of the server is wrong")?;
        let is_here = matches!(server.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        ensure!(
            server.scheme() == "https" || server.scheme() == "http" && is_here,
            "the address of the server must begin with https"
        );
        let http = Client::builder();
        // WebSockets need it.
        #[cfg(not(target_family = "wasm"))]
        let http = http.http1_only();
        Ok(Api {
            account,
            server,
            http: http.build()?,
        })
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    /// The server, for people.
    pub fn host(&self) -> &str {
        self.server.host_str().unwrap_or(&self.account.server)
    }

    /// Ids can have any character, so they are escaped.
    pub(crate) fn address(&self, parts: &[&str]) -> Url {
        let mut address = self.server.clone();
        if let Ok(mut path) = address.path_segments_mut() {
            path.pop_if_empty().push("v1").extend(parts);
        }
        address
    }

    fn request(&self, method: Method, parts: &[&str]) -> RequestBuilder {
        let request = self.http.request(method, self.address(parts));
        request.bearer_auth(&self.account.token).timeout(SHORT)
    }

    // ---- maps ----------------------------------------------------------

    /// Gives the server a map, and returns its name there.
    pub async fn share(&self, state: Vec<u8>) -> Result<String, Problem> {
        #[derive(Deserialize)]
        struct Answer {
            map: String,
        }
        let request = self.request(Method::POST, &["maps"]).timeout(LONG);
        let answer: Answer = read(request.body(state)).await?;
        Ok(answer.map)
    }

    pub async fn upload(&self, map: &str, digest: Digest, file: &Blob) -> Result<(), Problem> {
        if file.len() > MAX_FILE {
            return Err(Problem::Refused("too-large".to_owned()));
        }
        let digest = digest.to_string();
        let request = self.request(Method::PUT, &["maps", map, "files", &digest]);
        done(request.timeout(LONG).body(file.to_vec())).await
    }

    pub async fn download(&self, map: &str, digest: Digest) -> Result<Blob, Problem> {
        let name = digest.to_string();
        let request = self.request(Method::GET, &["maps", map, "files", &name]);
        let contents = answer(request.timeout(LONG)).await?.bytes().await?.to_vec();
        if Digest::of(&contents) != digest {
            return Err(Problem::Unreachable);
        }
        Ok(contents.into())
    }

    /// Sends a change that is too large for a message.
    pub(crate) async fn change(&self, map: &str, update: Vec<u8>) -> Result<Response, Problem> {
        let request = self.request(Method::POST, &["maps", map, "changes"]);
        Ok(request.timeout(LONG).body(update).send().await?)
    }

    pub async fn stop(&self, map: &str) -> Result<(), Problem> {
        done(self.request(Method::POST, &["maps", map, "stop"])).await
    }

    pub async fn delete(&self, map: &str) -> Result<(), Problem> {
        done(self.request(Method::DELETE, &["maps", map])).await
    }

    // ---- access --------------------------------------------------------

    pub async fn access(&self, map: &str) -> Result<Access, Problem> {
        read(self.request(Method::GET, &["maps", map, "access"])).await
    }

    /// `None` withdraws the access.
    pub async fn set_person(
        &self,
        map: &str,
        user: &str,
        role: Option<Role>,
    ) -> Result<(), Problem> {
        self.set_role(&["maps", map, "access", "people", user], role)
            .await
    }

    pub async fn set_organization(
        &self,
        map: &str,
        organization: &str,
        role: Option<Role>,
    ) -> Result<(), Problem> {
        let parts = ["maps", map, "access", "organizations", organization];
        self.set_role(&parts, role).await
    }

    async fn set_role(&self, parts: &[&str], role: Option<Role>) -> Result<(), Problem> {
        done(match role {
            Some(role) => json_body(self.request(Method::PUT, parts), &json!({ "role": role })),
            None => self.request(Method::DELETE, parts),
        })
        .await
    }

    /// Makes someone with access the owner. The one before becomes an editor.
    pub async fn hand_over(&self, map: &str, user: &str) -> Result<(), Problem> {
        let request = self.request(Method::PUT, &["maps", map, "owner"]);
        done(json_body(request, &json!({ "user": user }))).await
    }

    /// Returns the secret for the link. It is never shown again.
    pub async fn invite(&self, map: &str, address: &str, role: Role) -> Result<String, Problem> {
        #[derive(Deserialize)]
        struct Answer {
            secret: String,
        }
        let request = self.request(Method::POST, &["maps", map, "invitations"]);
        let body = json!({ "address": address, "role": role });
        let answer: Answer = read(json_body(request, &body)).await?;
        Ok(answer.secret)
    }

    pub async fn withdraw_invitation(&self, map: &str, invitation: &str) -> Result<(), Problem> {
        let parts = ["maps", map, "invitations", invitation];
        done(self.request(Method::DELETE, &parts)).await
    }

    /// Returns the map that the person has access to now.
    pub async fn accept(&self, secret: &str) -> Result<String, Problem> {
        #[derive(Deserialize)]
        struct Answer {
            map: String,
        }
        let request = self.request(Method::POST, &["invitations", "accept"]);
        let answer: Answer = read(json_body(request, &json!({ "secret": secret }))).await?;
        Ok(answer.map)
    }
}

fn json_body(request: RequestBuilder, body: &Value) -> RequestBuilder {
    let request = request.header("Content-Type", "application/json");
    request.body(body.to_string())
}

async fn answer(request: RequestBuilder) -> Result<Response, Problem> {
    let response = request.send().await?;
    if response.status().is_success() {
        return Ok(response);
    }
    Err(refusal(&response.bytes().await?).0)
}

/// The reason, and what the server has if it lacks something.
pub(crate) fn refusal(body: &[u8]) -> (Problem, Option<String>) {
    #[derive(Deserialize)]
    struct Refusal {
        error: String,
        version: Option<String>,
    }
    match serde_json::from_slice::<Refusal>(body) {
        Ok(refusal) => (Problem::Refused(refusal.error), refusal.version),
        // From something between the app and the server.
        Err(_) => (Problem::Unreachable, None),
    }
}

async fn done(request: RequestBuilder) -> Result<(), Problem> {
    answer(request).await.map(drop)
}

async fn read<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Problem> {
    let body = answer(request).await?.bytes().await?;
    serde_json::from_slice(&body).map_err(|_| Problem::Unreachable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(server: &str) -> Result<Api> {
        Api::new(Account {
            server: server.to_owned(),
            app: String::new(),
            token: String::new(),
            organization: None,
        })
    }

    #[test]
    fn tokens_are_never_sent_in_the_clear() {
        assert!(api("https://maps.example.org").is_ok());
        assert!(api("http://127.0.0.1:8787").is_ok());
        assert!(api("http://localhost").is_ok());
        for bad in [
            "http://maps.example.org",
            "http://localhost.example.org",
            "ftp://localhost",
            "maps",
            "",
        ] {
            assert!(api(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn ids_cannot_leave_their_place_in_an_address() {
        let api = api("https://example.org/maps/").unwrap();
        let address = api.address(&["maps", "m", "access", "people", "a/../b?c#d"]);
        assert_eq!(
            address.as_str(),
            "https://example.org/maps/v1/maps/m/access/people/a%2F..%2Fb%3Fc%23d"
        );
    }

    #[test]
    fn answers_of_other_servers_are_no_refusals() {
        assert_eq!(refusal(b"<html>Bad gateway").0, Problem::Unreachable);
        let (problem, version) = refusal(br#"{"error":"missing","version":"AA=="}"#);
        assert_eq!(problem, Problem::Refused("missing".to_owned()));
        assert_eq!(version.as_deref(), Some("AA=="));
    }
}
