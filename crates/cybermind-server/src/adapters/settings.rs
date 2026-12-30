//! Settings from the environment.

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use reqwest::Url;
use tracing::Level;

use crate::domain::limits::{Capacity, MB};

const PREFIX: &str = "CYBERMIND_";

pub struct Settings {
    pub listen: SocketAddr,
    /// Holds a password, so nothing here may be printed.
    pub database_url: String,
    pub database_connections: u32,
    pub issuer: String,
    pub audience: String,
    pub organization_claim: String,
    /// Where the web app is, such as `https://example.org`.
    pub web_origins: Vec<String>,
    pub capacity: Capacity,
    pub log: Level,
}

/// Everything that is wrong, so that it can be repaired at once.
#[derive(Debug, PartialEq, Eq)]
pub struct Problems(pub Vec<String>);

impl fmt::Display for Problems {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "The settings are incomplete:")?;
        self.0.iter().try_for_each(|text| write!(f, "\n- {text}"))
    }
}

impl std::error::Error for Problems {}

/// Reads settings, and remembers what is wrong.
struct Reader<F> {
    get: F,
    problems: Vec<String>,
}

impl<F: Fn(&str) -> Option<String>> Reader<F> {
    fn optional(&self, name: &str) -> Option<String> {
        let value = (self.get)(&format!("{PREFIX}{name}"))?;
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    }

    fn required(&mut self, name: &str, meaning: &str) -> String {
        self.optional(name).unwrap_or_else(|| {
            self.wrong(name, &format!("is missing: {meaning}"));
            String::new()
        })
    }

    /// The value, or the default if there is none.
    fn parsed<T>(&mut self, name: &str, default: T, parse: impl Fn(&str) -> Option<T>) -> T {
        let Some(text) = self.optional(name) else {
            return default;
        };
        parse(&text).unwrap_or_else(|| {
            self.wrong(name, "cannot be understood");
            default
        })
    }

    fn megabytes(&mut self, name: &str, default: usize, least: usize) -> usize {
        self.parsed(name, default, |text| {
            let bytes = text.parse::<usize>().ok()?.checked_mul(MB)?;
            // PostgreSQL counts with a sign.
            (least..=i64::MAX as usize)
                .contains(&bytes)
                .then_some(bytes)
        })
    }

    /// Values are not repeated, because they can be secret.
    fn wrong(&mut self, name: &str, problem: &str) {
        self.problems.push(format!("{PREFIX}{name} {problem}"));
    }
}

impl Settings {
    pub fn from_env() -> Result<Settings, Problems> {
        Settings::read(|name| std::env::var(name).ok())
    }

    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Settings, Problems> {
        let mut reader = Reader {
            get,
            problems: Vec::new(),
        };
        let usual = Capacity::default();
        let settings = Settings {
            listen: reader.parsed("LISTEN", ([127, 0, 0, 1], 8080).into(), |text| {
                text.parse().ok()
            }),
            database_url: reader.required("DATABASE_URL", "the address of PostgreSQL"),
            // One listens for news, and changes of access need two.
            database_connections: reader.parsed("DATABASE_CONNECTIONS", 20, |text| {
                text.parse().ok().filter(|count| (5..=1000).contains(count))
            }),
            issuer: reader.required("ISSUER", "the address of the identity service"),
            audience: reader.required("AUDIENCE", "how tokens name this server"),
            organization_claim: reader
                .optional("ORGANIZATION_CLAIM")
                .unwrap_or_else(|| "org_id".to_owned()),
            web_origins: reader.parsed("WEB_ORIGINS", Vec::new(), |text| {
                let origins = text.split(',').map(|origin| origin.trim().to_owned());
                let origins: Vec<String> = origins.collect();
                origins
                    .iter()
                    .all(|origin| is_origin(origin))
                    .then_some(origins)
            }),
            capacity: Capacity {
                storage_per_person: reader.megabytes(
                    "STORAGE_PER_PERSON_MB",
                    usual.storage_per_person,
                    MB,
                ),
                open_maps: reader.megabytes(
                    "OPEN_MAPS_MB",
                    usual.open_maps,
                    Capacity::LEAST_OPEN_MAPS,
                ),
            },
            log: reader.parsed("LOG", Level::INFO, |text| text.parse().ok()),
        };
        let issuer = Url::parse(&settings.issuer);
        if !settings.issuer.is_empty() && !issuer.is_ok_and(|address| is_safe_address(&address)) {
            reader.wrong("ISSUER", "must begin with https://");
        }
        if reader.problems.is_empty() {
            Ok(settings)
        } else {
            Err(Problems(reader.problems))
        }
    }
}

fn is_origin(text: &str) -> bool {
    Url::parse(text).is_ok_and(|url| url.origin().ascii_serialization() == text)
}

/// Keys must come over HTTPS, except from this computer.
pub fn is_safe_address(address: &Url) -> bool {
    let host = address.host_str().unwrap_or_default();
    let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
    let is_here = host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback());
    address.scheme() == "https" || (address.scheme() == "http" && is_here)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETE: [(&str, &str); 3] = [
        (
            "CYBERMIND_DATABASE_URL",
            "postgres://me:secret@localhost/maps",
        ),
        ("CYBERMIND_ISSUER", "https://id.example.org"),
        ("CYBERMIND_AUDIENCE", "cybermind"),
    ];

    fn read(more: &[(&str, &str)]) -> Result<Settings, Problems> {
        // Later ones win.
        let all: Vec<(&str, &str)> = COMPLETE.iter().chain(more).copied().collect();
        Settings::read(|name| {
            let mut found = all.iter().rev().filter(|(known, _)| *known == name);
            found.next().map(|(_, value)| (*value).to_owned())
        })
    }

    fn problems(more: &[(&str, &str)]) -> String {
        let problems = read(more).err().expect("the settings are accepted");
        problems.to_string()
    }

    #[test]
    fn complete_settings_are_accepted() {
        let settings = read(&[
            ("CYBERMIND_WEB_ORIGINS", "https://a.org, https://b.org:8443"),
            ("CYBERMIND_STORAGE_PER_PERSON_MB", "100"),
        ]);
        let settings = settings.unwrap();
        assert_eq!(settings.capacity.storage_per_person, 100 * MB);
        assert_eq!(settings.capacity.open_maps, Capacity::default().open_maps);
        assert_eq!(settings.listen.to_string(), "127.0.0.1:8080");
        assert_eq!(settings.organization_claim, "org_id");
        assert_eq!(
            settings.web_origins,
            ["https://a.org", "https://b.org:8443"]
        );
    }

    #[test]
    fn everything_that_is_missing_is_named() {
        let problems = Settings::read(|_| None).err().unwrap().to_string();
        for name in ["DATABASE_URL", "ISSUER", "AUDIENCE"] {
            assert!(
                problems.contains(&format!("CYBERMIND_{name} is missing")),
                "{problems}"
            );
        }
    }

    #[test]
    fn wrong_settings_are_named_without_their_value() {
        for (name, value) in [
            ("CYBERMIND_LISTEN", "somewhere"),
            ("CYBERMIND_DATABASE_CONNECTIONS", "4"),
            ("CYBERMIND_WEB_ORIGINS", "https://a.org/app"),
            ("CYBERMIND_WEB_ORIGINS", "*"),
            ("CYBERMIND_STORAGE_PER_PERSON_MB", "0"),
            // Nobody could open a large map.
            ("CYBERMIND_OPEN_MAPS_MB", "100"),
            ("CYBERMIND_LOG", "loud"),
            ("CYBERMIND_ISSUER", "http://id.example.org"),
            ("CYBERMIND_AUDIENCE", "  "),
        ] {
            let problems = problems(&[(name, value)]);
            assert!(problems.contains(name), "{problems}");
            assert!(
                value.trim().is_empty() || !problems.contains(value),
                "{problems}"
            );
        }
    }

    #[test]
    fn an_issuer_on_this_computer_needs_no_https() {
        for issuer in [
            "http://localhost:9000",
            "http://127.0.0.1:9000",
            "http://[::1]:9000",
        ] {
            assert!(read(&[("CYBERMIND_ISSUER", issuer)]).is_ok(), "{issuer}");
        }
    }
}
