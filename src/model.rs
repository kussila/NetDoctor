use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};

pub const DEFAULTS: &str = include_str!("../config/default.toml");
pub const DNS: &str = include_str!("../config/endpoints/dns.toml");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const QUERY: &str = "example.com.";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub version: u8,
    pub timeout_ms: u32,
    pub interval_s: u64,
    pub slow_ms: u32,
    pub slow_dns_ms: u32,
    pub jitter_ms: u32,
    pub retention_days: u16,
    pub operator: String,
    pub plan: String,
}

impl Settings {
    pub fn parse(source: &str) -> Result<Self> {
        let s: Self = toml::from_str(source)?;
        ensure!(s.version == 1, "Version de configuration inconnue");
        ensure!(
            (500..=5000).contains(&s.timeout_ms),
            "timeout_ms doit être compris entre 500 et 5000"
        );
        ensure!(
            (10..=86400).contains(&s.interval_s),
            "interval_s doit être compris entre 10 et 86400"
        );
        for t in [s.slow_ms, s.slow_dns_ms, s.jitter_ms] {
            ensure!((1..=60000).contains(&t), "Seuil invalide (1 à 60000 ms)");
        }
        for label in [&s.operator, &s.plan] {
            ensure!(
                label.chars().count() <= 36
                    && !label.chars().any(char::is_control)
                    && !encoding_rs::WINDOWS_1252.encode(label).2,
                "Les champs operator et plan acceptent 36 caractères latins au maximum"
            );
        }
        Ok(s)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub status: String,
    pub scope: String,
    pub ipv4: Ipv4Addr,
    pub ipv6: Ipv6Addr,
    pub host: String,
    pub source: String,
    pub review: String,
    pub min_interval_s: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: u8,
    pub targets: Vec<Target>,
}

impl Catalog {
    pub fn load(source: &str) -> Result<Self> {
        let mut c: Self = toml::from_str(source)?;
        ensure!(c.version == 1, "Version de catalogue inconnue");
        for t in &c.targets {
            ensure!(
                matches!(t.status.as_str(), "active" | "candidate" | "retired"),
                "Statut non reconnu"
            );
        }
        c.targets.retain(|t| t.status == "active");
        ensure!(
            c.targets.len() <= 2,
            "Deux références au maximum pour cette version"
        );
        for t in &c.targets {
            ensure!(
                t.scope == "anycast"
                    && t.source.starts_with("https://")
                    && !t.review.is_empty()
                    && (1..=10).contains(&t.min_interval_s)
                    && t.host
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                    && !t.host.is_empty()
                    && !t.name.is_empty()
                    && t.name.len() <= 15
                    && t.name.bytes().all(|b| b.is_ascii_alphanumeric())
                    && !t.ipv4.is_unspecified()
                    && !t.ipv4.is_multicast()
                    && !t.ipv6.is_multicast()
                    && !t.ipv6.is_unspecified(),
                "Référence invalide dans le catalogue"
            );
        }
        if let [a, b] = c.targets.as_slice() {
            ensure!(
                a.name != b.name && a.ipv4 != b.ipv4 && a.ipv6 != b.ipv6 && a.host != b.host,
                "Références dupliquées"
            );
        }
        Ok(c)
    }

    pub fn public() -> Result<Self> {
        let c = Self::load(DNS)?;
        ensure!(c.targets.len() == 2, "Il faut deux références actives");
        Ok(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Method {
    Icmp4,
    Tcp4,
    Tcp6,
    SystemDns,
    DnsUdp,
    Https,
    Trace,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Self::Icmp4 => "ICMP v4",
            Self::Tcp4 => "TCP v4",
            Self::Tcp6 => "TCP v6",
            Self::SystemDns => "DNS système",
            Self::DnsUdp => "DNS UDP",
            Self::Https => "HTTPS",
            Self::Trace => "Trace v4",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Timeout,
    Failed,
    Unavailable,
    Hop,
}

impl Outcome {
    pub fn success(self) -> bool {
        matches!(self, Self::Ok | Self::Hop)
    }
}

pub const GATEWAY: &str = "Passerelle";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub method: Method,
    pub target: String,
    pub outcome: Outcome,
    pub ms: Option<f64>,
    pub detail: String,
    pub ttl: Option<u8>,
}

impl Sample {
    pub fn new(
        method: Method,
        target: &str,
        outcome: Outcome,
        ms: Option<f64>,
        detail: &str,
    ) -> Self {
        Self {
            method,
            target: target.into(),
            outcome,
            ms,
            detail: detail.into(),
            ttl: None,
        }
    }

    pub fn na(method: Method, target: &str, detail: &str) -> Self {
        Self::new(method, target, Outcome::Unavailable, None, detail)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Round {
    pub at_ms: i64,
    pub samples: Vec<Sample>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    /// Offset captured when collection began. Older records displayed UTC.
    #[serde(default)]
    pub offset_s: i32,
    pub program: String,
    pub mode: String,
    pub started_ms: i64,
    pub interface: String,
    pub interval_s: Option<u64>,
    pub settings: Settings,
    pub catalog: Catalog,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: i64,
    pub meta: Meta,
    pub state: String,
    pub rounds: Vec<Round>,
}

pub fn stamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "n.d.".into())
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_config() {
        assert!(Settings::parse(DEFAULTS).is_ok());
        assert!(Settings::parse(&DEFAULTS.replace("interval_s = 30", "interval_s = 2")).is_err());
        assert!(Settings::parse(&format!("{DEFAULTS}\nunknown=true")).is_err());
    }

    #[test]
    fn no_geography_by_assumption() {
        for data in [
            include_str!("../config/endpoints/algeria.toml"),
            include_str!("../config/endpoints/international.toml"),
        ] {
            assert!(Catalog::load(data).unwrap().targets.is_empty());
        }
        assert!(
            Catalog::load(&DNS.replace("active", "candidate"))
                .unwrap()
                .targets
                .is_empty()
        );
        assert!(
            Catalog::load(&DNS.replace("active", "retired"))
                .unwrap()
                .targets
                .is_empty()
        );
        assert!(Catalog::load(&DNS.replace("min_interval_s = 1", "min_interval_s = 0")).is_err());
        assert_eq!(Catalog::public().unwrap().targets.len(), 2);
    }
}
