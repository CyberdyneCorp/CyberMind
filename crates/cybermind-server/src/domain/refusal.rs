//! Why something was not done.

/// Something that the server depends on gives no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outage {
    pub service: &'static str,
    /// For the log, so it must not hold data of people or maps.
    pub cause: String,
}

impl Outage {
    pub fn new(service: &'static str, cause: impl ToString) -> Outage {
        let cause = cause.to_string();
        Outage { service, cause }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    SignedOut,
    /// There is no such thing, or the person must not know that there is.
    Unknown,
    NotAllowed,
    /// There is no such person, or they have nothing to do with the map.
    UnknownPerson,
    /// It never existed, is used up, too old, withdrawn or for someone else.
    InvitationUnusable,
    AddressNotVerified,
    Invalid,
    TooLarge,
    TooMany,
    /// A change builds on others that are not here. Holds what is here.
    Missing(Vec<u8>),
    Unavailable(Outage),
}

impl Refusal {
    /// The name in the protocol.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::SignedOut => "signed-out",
            Refusal::Unknown => "unknown",
            Refusal::NotAllowed => "not-allowed",
            Refusal::UnknownPerson => "unknown-person",
            Refusal::InvitationUnusable => "invitation-unusable",
            Refusal::AddressNotVerified => "address-not-verified",
            Refusal::Invalid => "invalid",
            Refusal::TooLarge => "too-large",
            Refusal::TooMany => "too-many",
            Refusal::Missing(_) => "missing",
            Refusal::Unavailable(_) => "unavailable",
        }
    }
}

impl From<Outage> for Refusal {
    fn from(outage: Outage) -> Refusal {
        Refusal::Unavailable(outage)
    }
}
