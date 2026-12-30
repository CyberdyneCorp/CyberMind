//! Checks tokens with standard OpenID Connect.
//!
//! The signing keys come from the identity service. They are fetched rarely,
//! whatever tokens arrive, and used only for a while when it gives no answer.

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use jsonwebtoken::jwk::{Jwk, KeyAlgorithm, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use reqwest::{Client, Url, redirect};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use tokio::sync::Mutex;

use super::settings::is_safe_address;
use crate::application::ports::Identity;
use crate::domain::limits::{MAX_NAME, MAX_TOKEN, MAX_WAIT, MB};
use crate::domain::person::{Member, OrganizationId, Person, UserId, is_id};
use crate::domain::refusal::{Outage, Refusal};

/// Only signatures that the server cannot make itself.
const ALGORITHMS: [(Algorithm, KeyAlgorithm); 4] = [
    (Algorithm::RS256, KeyAlgorithm::RS256),
    (Algorithm::PS256, KeyAlgorithm::PS256),
    (Algorithm::ES256, KeyAlgorithm::ES256),
    (Algorithm::EdDSA, KeyAlgorithm::EdDSA),
];
/// Clocks may differ by this much.
const LEEWAY: Duration = Duration::from_secs(30);
const MAX_ANSWER: usize = MB;
const MAX_KEYS: usize = 100;

/// How long to rely on keys.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// After this they are fetched again.
    pub fresh: Duration,
    /// After this they are not used any more.
    pub usable: Duration,
    /// Shortest time between two attempts to fetch them.
    pub pause: Duration,
}

impl Default for Patience {
    fn default() -> Patience {
        Patience {
            fresh: Duration::from_secs(10 * 60),
            usable: Duration::from_secs(60 * 60),
            pause: Duration::from_secs(20),
        }
    }
}

pub struct OpenId {
    issuer: String,
    audience: String,
    organization_claim: String,
    patience: Patience,
    client: Client,
    keys: RwLock<Keys>,
    /// The last attempt. Whoever holds this is fetching.
    attempt: Mutex<Option<Instant>>,
}

#[derive(Clone, Default)]
struct Keys {
    by_id: HashMap<String, Jwk>,
    fetched: Option<Instant>,
}

impl Keys {
    fn is_younger_than(&self, age: Duration) -> bool {
        self.fetched.is_some_and(|fetched| fetched.elapsed() < age)
    }
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    exp: u64,
    name: Option<String>,
    preferred_username: Option<String>,
    email: Option<String>,
    #[serde(default)]
    email_verified: Value,
    #[serde(flatten)]
    others: Map<String, Value>,
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}

#[derive(Deserialize)]
struct KeySet {
    keys: Vec<Value>,
}

impl OpenId {
    pub fn new(
        issuer: &str,
        audience: &str,
        organization_claim: &str,
        patience: Patience,
    ) -> Result<OpenId, Outage> {
        let client = Client::builder()
            .timeout(MAX_WAIT)
            .redirect(redirect::Policy::none())
            .build();
        Ok(OpenId {
            issuer: issuer.to_owned(),
            audience: audience.to_owned(),
            organization_claim: organization_claim.to_owned(),
            patience,
            client: client.map_err(|error| Outage::new("identity service", error))?,
            keys: RwLock::default(),
            attempt: Mutex::new(None),
        })
    }

    async fn key(&self, id: &str) -> Result<Jwk, Refusal> {
        let known = self.known_keys();
        if known.is_younger_than(self.patience.usable)
            && let Some(key) = known.by_id.get(id)
        {
            if !known.is_younger_than(self.patience.fresh) {
                // One request looks for new keys while the others go on.
                if let Ok(attempt) = self.attempt.try_lock() {
                    self.refresh(attempt).await;
                }
            }
            return Ok(key.clone());
        }
        self.refresh(self.attempt.lock().await).await;
        let known = self.known_keys();
        if !known.is_younger_than(self.patience.usable) {
            return Err(Outage::new("identity service", "it gives no keys").into());
        }
        known.by_id.get(id).cloned().ok_or(Refusal::SignedOut)
    }

    fn known_keys(&self) -> Keys {
        let keys = self.keys.read();
        keys.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Fetches the keys, unless someone has just tried.
    async fn refresh(&self, mut attempt: tokio::sync::MutexGuard<'_, Option<Instant>>) {
        if attempt.is_some_and(|last| last.elapsed() < self.patience.pause) {
            return;
        }
        match self.fetch_keys().await {
            Ok(by_id) => {
                let mut keys = self.keys.write().unwrap_or_else(PoisonError::into_inner);
                *keys = Keys {
                    by_id,
                    fetched: Some(Instant::now()),
                };
            }
            Err(outage) => {
                tracing::warn!(cause = outage.cause, "the identity service gives no keys");
            }
        }
        *attempt = Some(Instant::now());
    }

    async fn fetch_keys(&self) -> Result<HashMap<String, Jwk>, Outage> {
        let issuer = self.issuer.trim_end_matches('/');
        let address = format!("{issuer}/.well-known/openid-configuration");
        let discovery: Discovery = self.fetch(&address).await?;
        if discovery.issuer != self.issuer {
            return Err(Outage::new("identity service", "it has another issuer"));
        }
        let set: KeySet = self.fetch(&discovery.jwks_uri).await?;
        // Keys of kinds that this server does not know are left out.
        let keys = set.keys.into_iter().take(MAX_KEYS);
        let keys = keys.filter_map(|key| serde_json::from_value::<Jwk>(key).ok());
        let is_for_signing = |key: &Jwk| {
            let public_key_use = key.common.public_key_use.as_ref();
            public_key_use.is_none_or(|purpose| *purpose == PublicKeyUse::Signature)
        };
        let keys = keys.filter(is_for_signing);
        let by_id = keys.filter_map(|key| Some((key.common.key_id.clone()?, key)));
        Ok(by_id.collect())
    }

    async fn fetch<T: DeserializeOwned>(&self, address: &str) -> Result<T, Outage> {
        let failed = |cause: &str| Outage::new("identity service", cause);
        let address = Url::parse(address).map_err(|_| failed("an address is damaged"))?;
        if !is_safe_address(&address) {
            return Err(failed("an address is not secure"));
        }
        let request = self.client.get(address).send().await;
        let mut answer = request
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| Outage::new("identity service", error.without_url()))?;
        let mut bytes = Vec::new();
        while let Some(part) = answer.chunk().await.map_err(|_| failed("it was cut off"))? {
            if bytes.len() + part.len() > MAX_ANSWER {
                return Err(failed("the answer is too long"));
            }
            bytes.extend_from_slice(&part);
        }
        serde_json::from_slice(&bytes).map_err(|_| failed("the answer is damaged"))
    }

    fn check(&self, token: &str, algorithm: Algorithm, key: &Jwk) -> Option<Claims> {
        let key = DecodingKey::from_jwk(key).ok()?;
        let mut validation = Validation::new(algorithm);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);
        validation.validate_nbf = true;
        validation.leeway = LEEWAY.as_secs();
        let token = decode::<Claims>(token, &key, &validation).ok()?;
        Some(token.claims)
    }

    fn person_of(&self, claims: Claims) -> Option<Person> {
        let organization = match claims.others.get(&self.organization_claim) {
            None | Some(Value::Null) => None,
            Some(Value::String(id)) if is_id(id) => Some(OrganizationId(id.clone())),
            Some(_) => return None,
        };
        let expires = UNIX_EPOCH.checked_add(Duration::from_secs(claims.exp))?;
        let name = claims.name.or(claims.preferred_username);
        let name = name.unwrap_or_default();
        let is_verified = claims.email_verified == Value::Bool(true);
        is_id(&claims.sub).then_some(Person {
            member: Member {
                user: UserId(claims.sub),
                organization,
            },
            name: name
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_NAME)
                .collect(),
            address: claims.email.filter(|_| is_verified),
            expires: SystemTime::checked_add(&expires, LEEWAY)?,
        })
    }
}

#[async_trait]
impl Identity for OpenId {
    async fn person(&self, token: &str) -> Result<Person, Refusal> {
        if token.len() > MAX_TOKEN {
            return Err(Refusal::SignedOut);
        }
        let header = decode_header(token).map_err(|_| Refusal::SignedOut)?;
        let mut algorithms = ALGORITHMS.into_iter();
        let allowed = algorithms.find(|(algorithm, _)| *algorithm == header.alg);
        let (algorithm, name) = allowed.ok_or(Refusal::SignedOut)?;
        let key = self.key(&header.kid.ok_or(Refusal::SignedOut)?).await?;
        if key.common.key_algorithm.is_some_and(|only| only != name) {
            return Err(Refusal::SignedOut);
        }
        let claims = self.check(token, algorithm, &key);
        let person = claims.and_then(|claims| self.person_of(claims));
        person.ok_or(Refusal::SignedOut)
    }
}
