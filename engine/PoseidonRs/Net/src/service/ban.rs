//! Addresses that may not join, one in each line of `ipban.txt`.

use std::collections::HashSet;

use poseidon_core::text::{eq_ignore_case, until_nul};

/// `ParseIPv4`: four numbers up to 255 with points between them, the first one in the highest
/// byte. Nothing else but white space around them.
pub fn parse_ipv4(text: &[u8]) -> Option<u32> {
    let text = until_nul(text);
    let mut rest = &text[text.iter().take_while(|&&c| matches!(c, b' ' | b'\t')).count()..];
    let mut address = 0;
    for i in 0..4 {
        if i > 0 {
            rest = rest.strip_prefix(b".")?;
        }
        let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=3).contains(&digits) {
            return None;
        }
        let part = rest[..digits].iter().fold(0, |value, c| value * 10 + u32::from(c - b'0'));
        if part > 255 {
            return None;
        }
        address = address << 8 | part;
        rest = &rest[digits..];
    }
    rest.iter().all(|c| matches!(c, b' ' | b'\t' | b'\r' | b'\n')).then_some(address)
}

/// `FormatIPv4`
pub fn format_ipv4(address: u32) -> String {
    std::net::Ipv4Addr::from(address).to_string()
}

/// `LoadIpBanList`: every address once. Other lines are ignored.
pub fn read_list(text: &[u8]) -> Vec<u32> {
    let mut seen = HashSet::new();
    text.split(|c| matches!(c, b'\r' | b'\n'))
        .filter_map(parse_ipv4)
        .filter(|&address| seen.insert(address))
        .collect()
}

/// `SaveIpBanList`
pub fn write_list(addresses: &[u32]) -> Vec<u8> {
    addresses.iter().flat_map(|&address| (format_ipv4(address) + "\r\n").into_bytes()).collect()
}

/// What a ban during the game writes down. Both lists are always checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BanMode {
    Id = 0,
    Ip = 1,
    Both = 2,
}

/// `ParseBanMode`
pub fn ban_mode(text: &[u8]) -> BanMode {
    if eq_ignore_case(text, b"id") {
        BanMode::Id
    } else if eq_ignore_case(text, b"ip") {
        BanMode::Ip
    } else {
        BanMode::Both
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for (text, address) in [
            ("1.2.3.4", 0x0102_0304),
            ("0.0.0.0", 0),
            ("255.255.255.255", u32::MAX),
            ("192.168.1.50\n", 0xc0a8_0132),
            (" \t10.0.0.001 \t\r\n", 0x0a00_0001),
            ("8.8.8.8\0x", 0x0808_0808),
        ] {
            assert_eq!(parse_ipv4(text.as_bytes()), Some(address), "{text}");
        }
        for text in [
            "",
            "1.2.3",
            "1.2.3.4.5",
            "256.0.0.1",
            "1.2.3.999",
            "a.b.c.d",
            "1.2.3.4x",
            "1..3.4",
            "\n1.2.3.4",
            "1.2.3.0004",
            "1.2.3.4 5",
            "1.2.3.",
        ] {
            assert_eq!(parse_ipv4(text.as_bytes()), None, "{text}");
        }
        assert_eq!(format_ipv4(0xac10_fe01), "172.16.254.1");
    }

    #[test]
    fn lists() {
        let list = read_list(b"1.2.3.4\r\n\r\n# x\n8.8.8.8\r1.2.3.4\n 1.1.1.1");
        assert_eq!(list, [0x0102_0304, 0x0808_0808, 0x0101_0101]);
        assert_eq!(write_list(&list), b"1.2.3.4\r\n8.8.8.8\r\n1.1.1.1\r\n");
        assert!(read_list(b"").is_empty() && write_list(&[]).is_empty());
    }

    #[test]
    fn modes() {
        for (text, mode) in [
            ("id", BanMode::Id),
            ("IP", BanMode::Ip),
            ("both", BanMode::Both),
            ("", BanMode::Both),
            ("nonsense", BanMode::Both),
        ] {
            assert_eq!(ban_mode(text.as_bytes()), mode, "{text}");
        }
    }
}
