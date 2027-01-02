//! From where an identity may call: addresses, or networks by their prefix.

use std::net::IpAddr;

const MOST: usize = 16;

/// One network as its first address and the length of its prefix.
struct Network {
    first: u128,
    is_v4: bool,
    prefix: u32,
}

fn bits(address: IpAddr) -> (u128, bool) {
    match address.to_canonical() {
        IpAddr::V4(v4) => (u128::from(u32::from(v4)), true),
        IpAddr::V6(v6) => (u128::from(v6), false),
    }
}

/// What is left of an address of `width` bits once its prefix is kept.
fn kept(address: u128, prefix: u32, width: u32) -> u128 {
    address.checked_shr(width - prefix).unwrap_or(0)
}

impl Network {
    fn parse(text: &str) -> Option<Self> {
        let (address, prefix) = match text.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text, None),
        };
        let (first, is_v4) = bits(address.parse().ok()?);
        let width = Self::width(is_v4);
        let prefix = match prefix {
            Some(digits) if digits.bytes().all(|b| b.is_ascii_digit()) => digits.parse().ok()?,
            Some(_) => return None,
            None => width,
        };
        (prefix <= width).then_some(Self {
            first,
            is_v4,
            prefix,
        })
    }

    fn width(is_v4: bool) -> u32 {
        if is_v4 {
            32
        } else {
            128
        }
    }

    fn holds(&self, address: IpAddr) -> bool {
        let (address, is_v4) = bits(address);
        let width = Self::width(is_v4);
        is_v4 == self.is_v4
            && kept(address, self.prefix, width) == kept(self.first, self.prefix, width)
    }
}

/// Whether `text` is a list of networks as it is written by hand.
pub fn is_list(text: &str) -> bool {
    text.split(',').count() <= MOST && text.split(',').all(|one| Network::parse(one).is_some())
}

/// Whether the address is in one of these. What cannot be read holds nobody.
pub fn hold(networks: &str, address: IpAddr) -> bool {
    let mut networks = networks.split(',').filter_map(Network::parse);
    networks.any(|network| network.holds(address))
}

#[cfg(test)]
mod tests {
    use super::{hold, is_list};

    #[test]
    fn an_address_is_held_by_its_network_alone() {
        let held = |networks: &str, address: &str| hold(networks, address.parse().unwrap());
        assert!(held("10.0.0.0/8", "10.200.3.4"));
        assert!(held("10.0.0.0/8", "::ffff:10.1.1.1"));
        assert!(!held("10.0.0.0/8", "11.0.0.1"));
        assert!(held("192.0.2.7", "192.0.2.7") && !held("192.0.2.7", "192.0.2.8"));
        assert!(held("192.0.2.0/24,2001:db8::/32", "2001:db8:1::9"));
        assert!(!held("2001:db8::/32", "2001:db9::1") && !held("2001:db8::/32", "32.1.13.184"));
        assert!(held("0.0.0.0/0", "8.8.8.8") && !held("0.0.0.0/0", "2001:db8::1"));
        assert!(held("::/0", "2001:db8::1"));
        assert!(!held("", "127.0.0.1") && !held("anywhere", "127.0.0.1"));
    }

    #[test]
    fn a_list_is_read_whole_or_refused() {
        assert!(is_list("10.0.0.0/8") && is_list("10.0.0.0/8,2001:db8::1"));
        for bad in [
            "",
            "10.0.0.0/33",
            "10.0.0/8",
            "10.0.0.0/",
            "10.0.0.0/+8",
            "10.0.0.0/8,",
            "::/129",
            "home",
        ] {
            assert!(!is_list(bad), "{bad}");
        }
        assert!(!is_list(&vec!["10.0.0.1"; 17].join(",")));
    }
}
