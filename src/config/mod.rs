//! The application's own configuration, on top of the framework's sections.
//!
//! Both values are parsed when the application boots. An invalid value stops
//! the boot with an error naming the variable, instead of being ignored.

use std::net::IpAddr;
use std::str::FromStr;

use laravel::config::Section;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

#[derive(Clone, Debug, Section)]
pub struct Tracker {
    /// IANA zone that decides which calendar day is "today" for overdue
    /// highlighting. The framework's own `today()` is always UTC.
    #[env("APP_TIMEZONE", default = LocalZone::default())]
    pub timezone: LocalZone,
    /// Addresses or CIDR networks of the reverse proxies in front of the app.
    /// Only requests arriving from these may set `X-Forwarded-*`.
    #[env("TRUSTED_PROXIES", default = TrustedProxies::default())]
    pub trusted_proxies: TrustedProxies,
}

/// Today's date in the configured time zone.
pub fn today() -> Date {
    let zone = laravel::config().section::<Tracker>().timezone.0.clone();
    laravel::now().with_time_zone(zone).date()
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalZone(TimeZone);

impl Default for LocalZone {
    fn default() -> Self {
        Self(TimeZone::UTC)
    }
}

impl FromStr for LocalZone {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let name = raw.trim();
        if name.is_empty() {
            return Ok(Self::default());
        }
        TimeZone::get(name)
            .map(Self)
            .map_err(|_| "expected an IANA time zone such as Asia/Taipei".to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies(pub Vec<String>);

impl FromStr for TrustedProxies {
    type Err = String;

    /// A comma-separated list. `*` is refused on purpose: it would let any
    /// client choose its own address and so sidestep the login rate limit.
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let proxies: Vec<String> = raw
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        if proxies.iter().all(|proxy| is_ip_or_network(proxy)) {
            Ok(Self(proxies))
        } else {
            Err("expected IP addresses or CIDR networks, such as 10.0.0.1,10.1.0.0/16".to_string())
        }
    }
}

fn is_ip_or_network(raw: &str) -> bool {
    let (address, prefix) = match raw.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (raw, None),
    };
    let Ok(address) = address.parse::<IpAddr>() else {
        return false;
    };
    let longest = if address.is_ipv4() { 32 } else { 128 };
    prefix.is_none_or(|prefix| {
        prefix
            .parse::<u8>()
            .is_ok_and(|bits| (1..=longest).contains(&bits))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_proxies_accept_only_addresses_and_networks() {
        assert_eq!("".parse(), Ok(TrustedProxies::default()));
        assert_eq!(
            "10.0.0.1, 172.16.0.0/12,fd00::/8".parse(),
            Ok(TrustedProxies(vec![
                "10.0.0.1".into(),
                "172.16.0.0/12".into(),
                "fd00::/8".into()
            ]))
        );
        // "1"/"true" used to be the documented values; "*" and /0 trust everyone.
        for raw in [
            "1",
            "true",
            "*",
            "0.0.0.0/0",
            "::/0",
            "10.0.0.0/33",
            "proxy",
        ] {
            assert!(raw.parse::<TrustedProxies>().is_err(), "accepted {raw}");
        }
    }

    #[test]
    fn timezone_must_be_a_real_zone() {
        assert_eq!("".parse(), Ok(LocalZone::default()));
        assert!("Asia/Taipei".parse::<LocalZone>().is_ok());
        assert!("Mars/Olympus".parse::<LocalZone>().is_err());
    }
}
