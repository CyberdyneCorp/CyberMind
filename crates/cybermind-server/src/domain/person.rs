//! People, as their tokens describe them.

use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::role::Role;

/// The id of an account at the identity service.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(pub String);

/// Ids of people and organizations are short texts of any kind.
pub fn is_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= 255 && !text.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OrganizationId(pub String);

/// All that decides about access.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
    pub user: UserId,
    pub organization: Option<OrganizationId>,
}

/// Someone who is signed in.
#[derive(Clone)]
pub struct Person {
    pub member: Member,
    pub name: String,
    /// Only if the identity service has verified it.
    pub address: Option<String>,
    /// When their token ends.
    pub expires: SystemTime,
}

/// How others see someone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Profile {
    pub user: UserId,
    /// Nobody knows the name of someone who never opened a map.
    pub name: Option<String>,
}

/// Someone who has a map open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Presence {
    pub connection: uuid::Uuid,
    pub user: UserId,
    pub name: String,
    pub selection: Vec<String>,
}

/// Who can have access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    User(UserId),
    Organization(OrganizationId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub subject: Subject,
    pub role: Role,
}
