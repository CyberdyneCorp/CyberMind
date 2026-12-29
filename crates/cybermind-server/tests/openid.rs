//! Tokens of a fake identity service that speaks OpenID Connect.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use cybermind_server::adapters::openid::{OpenId, Patience};
use cybermind_server::application::ports::Identity;
use cybermind_server::domain::refusal::Refusal;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// A pair of keys with an id.
struct Key {
    id: &'static str,
    private: EncodingKey,
    public: Value,
}

impl Key {
    fn new(id: &'static str) -> Key {
        let kind = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let private = EcdsaKeyPair::generate_pkcs8(kind, &SystemRandom::new()).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(kind, private.as_ref()).unwrap();
        // The first byte says that both coordinates follow.
        let point = &pair.public_key().as_ref()[1..];
        let text = |bytes: &[u8]| BASE64_URL_SAFE_NO_PAD.encode(bytes);
        Key {
            id,
            private: EncodingKey::from_ec_der(private.as_ref()),
            public: json!({
                "kty": "EC", "crv": "P-256", "use": "sig", "alg": "ES256", "kid": id,
                "x": text(&point[..32]), "y": text(&point[32..]),
            }),
        }
    }

    fn sign(&self, claims: &Value) -> String {
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(self.id.into());
        encode(&header, claims, &self.private).unwrap()
    }
}

#[derive(Default)]
struct Service {
    issuer: Mutex<String>,
    keys: Mutex<Vec<Value>>,
    is_down: AtomicBool,
    fetches: AtomicUsize,
}

impl Service {
    async fn start(keys: &[&Key]) -> Arc<Service> {
        let service = Arc::new(Service::default());
        service.publish(keys);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        *service.issuer.lock().unwrap() = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(keys_of))
            .with_state(service.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        service
    }

    fn publish(&self, keys: &[&Key]) {
        *self.keys.lock().unwrap() = keys.iter().map(|key| key.public.clone()).collect();
    }

    fn issuer(&self) -> String {
        self.issuer.lock().unwrap().clone()
    }

    fn client(&self, patience: Patience) -> OpenId {
        OpenId::new(&self.issuer(), "cybermind", "org_id", patience).unwrap()
    }

    fn claims(&self) -> Value {
        json!({
            "iss": self.issuer(), "aud": ["other", "cybermind"], "sub": "user-1", "exp": now() + 300,
            "name": "Ann", "email": "ann@example.org", "email_verified": true, "org_id": "acme",
        })
    }

    fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

async fn discovery(State(service): State<Arc<Service>>) -> Json<Value> {
    let issuer = service.issuer();
    Json(json!({ "issuer": issuer, "jwks_uri": format!("{issuer}/keys") }))
}

async fn keys_of(State(service): State<Arc<Service>>) -> Response {
    service.fetches.fetch_add(1, Ordering::SeqCst);
    if service.is_down.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let keys = service.keys.lock().unwrap().clone();
    Json(json!({ "keys": keys })).into_response()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

const PATIENCE: Patience = Patience {
    fresh: Duration::from_millis(100),
    usable: Duration::from_millis(600),
    pause: Duration::from_millis(50),
};

async fn refusal(client: &OpenId, token: &str) -> Refusal {
    client
        .person(token)
        .await
        .err()
        .expect("the token is accepted")
}

#[tokio::test]
async fn a_valid_token_says_who_someone_is() {
    let key = Key::new("one");
    let service = Service::start(&[&key]).await;
    let client = service.client(Patience::default());
    let person = client
        .person(&key.sign(&service.claims()))
        .await
        .ok()
        .unwrap();
    assert_eq!(person.member.user.0, "user-1");
    assert_eq!(person.member.organization.unwrap().0, "acme");
    assert_eq!(person.name, "Ann");
    assert_eq!(person.address.as_deref(), Some("ann@example.org"));
    assert!(person.expires > SystemTime::now());
}

#[tokio::test]
async fn an_address_counts_only_if_it_is_verified() {
    let key = Key::new("one");
    let service = Service::start(&[&key]).await;
    let client = service.client(Patience::default());
    for verified in [json!(false), json!(null), json!("true"), json!(1)] {
        let mut claims = service.claims();
        claims["email_verified"] = verified;
        let person = client.person(&key.sign(&claims)).await.ok().unwrap();
        assert_eq!(person.address, None);
    }
}

#[tokio::test]
async fn wrong_claims_are_refused() {
    let key = Key::new("one");
    let service = Service::start(&[&key]).await;
    let client = service.client(Patience::default());
    for (name, value) in [
        ("aud", json!("another-service")),
        ("aud", json!(["another-service"])),
        ("aud", Value::Null),
        ("iss", json!("https://id.example.org")),
        ("iss", Value::Null),
        ("exp", json!(now() - 60)),
        ("exp", Value::Null),
        ("nbf", json!(now() + 60)),
        ("sub", json!("")),
        ("sub", json!("a\nb")),
        ("sub", Value::Null),
        ("org_id", json!(["acme"])),
    ] {
        let mut claims = service.claims();
        claims[name] = value.clone();
        if value.is_null() {
            claims.as_object_mut().unwrap().remove(name);
        }
        let refused = refusal(&client, &key.sign(&claims)).await;
        assert_eq!(refused, Refusal::SignedOut, "{name} {value}");
    }
}

#[tokio::test]
async fn forged_tokens_are_refused() {
    let (key, other) = (Key::new("one"), Key::new("one"));
    let service = Service::start(&[&key]).await;
    let client = service.client(Patience::default());
    let claims = service.claims();
    let token = key.sign(&claims);
    let text = |value: &Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
    let body = text(&claims);
    let signature = token.rsplit('.').next().unwrap();
    // Signed with the public key, as if it were a password.
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("one".into());
    let password = key.public["x"].as_str().unwrap().as_bytes();
    let with_password = encode(
        &header,
        &claims,
        &EncodingKey::from_secret(password).unwrap(),
    )
    .unwrap();
    let forged = [
        other.sign(&claims),
        with_password,
        format!("{}.{body}.", text(&json!({ "alg": "none", "kid": "one" }))),
        format!(
            "{}.{body}.{signature}",
            text(&json!({ "alg": "RS256", "kid": "one" }))
        ),
        format!("{}.{body}.{signature}", text(&json!({ "alg": "ES256" }))),
        token[..token.len() - 4].to_owned(),
        "a.b.c".to_owned(),
        String::new(),
        "a".repeat(100_000),
    ];
    for token in forged {
        assert_eq!(refusal(&client, &token).await, Refusal::SignedOut);
    }
}

#[tokio::test]
async fn keys_can_change() {
    let (old, new) = (Key::new("old"), Key::new("new"));
    let service = Service::start(&[&old]).await;
    let client = service.client(PATIENCE);
    let claims = service.claims();
    assert!(client.person(&old.sign(&claims)).await.is_ok());
    service.publish(&[&new]);
    tokio::time::sleep(PATIENCE.pause).await;
    // An unknown key is a reason to look again.
    assert!(client.person(&new.sign(&claims)).await.is_ok());
    assert_eq!(
        refusal(&client, &old.sign(&claims)).await,
        Refusal::SignedOut
    );
}

#[tokio::test]
async fn unknown_keys_do_not_cause_many_requests() {
    let (key, unknown) = (Key::new("one"), Key::new("two"));
    let service = Service::start(&[&key]).await;
    let client = service.client(Patience::default());
    let claims = service.claims();
    assert!(client.person(&key.sign(&claims)).await.is_ok());
    for _ in 0..50 {
        assert_eq!(
            refusal(&client, &unknown.sign(&claims)).await,
            Refusal::SignedOut
        );
    }
    assert_eq!(service.fetches(), 1);
}

#[tokio::test]
async fn without_an_answer_keys_are_used_only_for_a_while() {
    let key = Key::new("one");
    let service = Service::start(&[&key]).await;
    let client = service.client(PATIENCE);
    let token = key.sign(&service.claims());
    assert!(client.person(&token).await.is_ok());
    service.is_down.store(true, Ordering::SeqCst);
    tokio::time::sleep(PATIENCE.fresh).await;
    assert!(client.person(&token).await.is_ok());
    tokio::time::sleep(PATIENCE.usable).await;
    let refused = refusal(&client, &token).await;
    assert!(matches!(refused, Refusal::Unavailable(_)), "{refused:?}");
    service.is_down.store(false, Ordering::SeqCst);
    tokio::time::sleep(PATIENCE.pause).await;
    assert!(client.person(&token).await.is_ok());
}

#[tokio::test]
async fn an_identity_service_that_is_not_there_is_no_yes() {
    let key = Key::new("one");
    let service = Service::start(&[&key]).await;
    let token = key.sign(&service.claims());
    // Nobody listens on this port.
    let client = OpenId::new("http://127.0.0.1:1", "cybermind", "org_id", PATIENCE).unwrap();
    assert!(matches!(
        refusal(&client, &token).await,
        Refusal::Unavailable(_)
    ));
    // It says that it is someone else.
    let address = service.issuer();
    *service.issuer.lock().unwrap() = "https://id.example.org".into();
    let client = OpenId::new(&address, "cybermind", "org_id", PATIENCE).unwrap();
    assert!(matches!(
        refusal(&client, &token).await,
        Refusal::Unavailable(_)
    ));
}
