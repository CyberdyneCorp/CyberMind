//! Signs in anyone who says a name. For tests and the development server, and
//! never part of the program.

use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use cybermind_server::application::ports::Identity;
use cybermind_server::domain::person::{Member, OrganizationId, Person, UserId};
use cybermind_server::domain::refusal::Refusal;

/// The token `ann` is a person, and `ann.acme` the same one as a member of an
/// organization. Their address is `ann@example.org`. After a second dot,
/// `unverified` means that it is not verified, and `short` that the token ends
/// after a moment.
pub struct Names;

#[async_trait]
impl Identity for Names {
    async fn person(&self, token: &str) -> Result<Person, Refusal> {
        let mut parts = token.split('.');
        let name = parts.next().unwrap_or_default();
        let organization = parts.next().filter(|name| !name.is_empty());
        let kind = parts.next().unwrap_or_default();
        if name.is_empty()
            || !token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
        {
            return Err(Refusal::SignedOut);
        }
        let seconds = if kind == "short" { 2 } else { 3600 };
        Ok(Person {
            member: Member {
                user: UserId(name.to_owned()),
                organization: organization.map(|id| OrganizationId(id.to_owned())),
            },
            name: format!("{}{}", name[..1].to_uppercase(), &name[1..]),
            address: (kind != "unverified").then(|| format!("{name}@example.org")),
            expires: SystemTime::now() + Duration::from_secs(seconds),
        })
    }
}
