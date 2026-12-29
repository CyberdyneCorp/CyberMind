//! Invitations by mail address.

use std::fmt;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::refusal::{Outage, Refusal};
use super::role::Role;

/// A mail address in the form in which addresses are compared.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Address(String);

impl Address {
    /// Checks only what tells an address from something else. Whether it is the
    /// right one shows when someone accepts.
    pub fn parse(text: &str) -> Result<Address, Refusal> {
        // Other letters stay as they are: `to_lowercase` turns some that only
        // look alike into the same.
        let text = text.trim().to_ascii_lowercase();
        let is_plain = !text.chars().any(|c| c.is_whitespace() || c.is_control());
        let parts: Vec<&str> = text.split('@').collect();
        let is_address = matches!(parts[..], [name, host] if !name.is_empty() && !host.is_empty());
        if text.len() > 254 || !is_plain || !is_address {
            return Err(Refusal::Invalid);
        }
        Ok(Address(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the link holds. Never part of the log.
pub struct Secret([u8; 32]);

impl Secret {
    pub fn random() -> Result<Secret, Outage> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|error| Outage::new("random numbers", error))?;
        Ok(Secret(bytes))
    }

    pub fn parse(text: &str) -> Option<Secret> {
        let bytes = BASE64_URL_SAFE_NO_PAD.decode(text).ok()?;
        bytes.try_into().ok().map(Secret)
    }

    pub fn text(&self) -> String {
        BASE64_URL_SAFE_NO_PAD.encode(self.0)
    }

    /// What the database keeps.
    pub fn digest(&self) -> [u8; 32] {
        Sha256::digest(self.0).into()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// An open invitation, as the owner sees it.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Invitation {
    pub id: Uuid,
    pub address: String,
    pub role: Role,
    /// Milliseconds since 1970.
    pub expires: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_compared_without_case_and_spaces() {
        assert_eq!(
            Address::parse(" Ann@Example.org ").unwrap().as_str(),
            "ann@example.org"
        );
        // This begins with the sign for Kelvin, and is someone else's.
        let kelvin = Address::parse("\u{212A}ate@example.org").unwrap();
        assert!(kelvin != Address::parse("kate@example.org").unwrap());
        for bad in ["", "ann", "@example.org", "ann@", "a@b@c", "a b@c", "a\n@c"] {
            assert!(Address::parse(bad).is_err(), "{bad}");
        }
        assert!(Address::parse(&format!("{}@example.org", "a".repeat(250))).is_err());
    }

    #[test]
    fn secrets_can_be_read_back_and_are_not_shown() {
        let secret = Secret::random().unwrap();
        let read = Secret::parse(&secret.text()).unwrap();
        assert_eq!(read.digest(), secret.digest());
        assert_eq!(format!("{secret:?}"), "Secret");
        assert!(Secret::parse("short").is_none());
    }
}
