//! Master server, squad files, banned addresses, player numbers and settings.
//!
//! Replaces the parts of these files in `engine/Poseidon/Network` that decide something:
//!
//! | | |
//! |---|---|
//! | [`json`] | cJSON, for the answers and requests of the master server |
//! | [`address`], [`request`], [`answer`], [`token`] | `MasterServerServiceClient` |
//! | [`browser`], [`publisher`] | `MasterServerBrowser`, `MasterServerPublisher` |
//! | [`xml`] | `SAXParser` in `XML/Xml.cpp` |
//! | [`ban`] | `IpBan` |
//! | [`identity`] | `MultiplayerAuth` |
//! | [`checksum`] | `IntegrityCheck` |
//!
//! Left in C++: curl, threads, the machine's id, the settings in `NetworkConfig` (only stored
//! there), copying from one struct to another, and functions that nothing calls: taking apart
//! the URL of the master server and of a proxy, which curl does, the filter as a condition
//! (`BuildMasterServerBrowserFilterString`), and reading a field of a listed server by its name.

pub mod address;
pub mod answer;
pub mod ban;
pub mod browser;
pub mod checksum;
pub mod identity;
pub mod json;
pub mod publisher;
pub mod request;
pub mod token;
pub mod xml;

/// `atoi`: white space, a sign and digits; 0 if there are none.
///
/// DIVERGENCE: undefined in C++ if the number does not fit. Linux takes the lower 32 bits of a
/// 64-bit number that stops at its limits, Windows stops at the limits of 32 bits. This does what
/// Linux does on every system.
fn atoi(text: &[u8]) -> i32 {
    let start = text.iter().take_while(|&&c| matches!(c, b' ' | b'\t'..=b'\r')).count();
    let (negative, digits) = match &text[start..] {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    let value = digits.iter().take_while(|c| c.is_ascii_digit()).fold(0i64, |value, c| {
        let digit = i64::from(c - b'0');
        // Built up on the side of the sign, so that both limits are reached exactly.
        value.saturating_mul(10).saturating_add(if negative { -digit } else { digit })
    });
    value as i32
}

#[cfg(test)]
mod tests {
    use super::atoi;

    #[test]
    fn numbers_as_in_c() {
        for (text, want) in [
            ("2302", 2302),
            (" \t\r-7x", -7),
            ("+5", 5),
            ("+-5", 0),
            ("", 0),
            ("2147483648", i32::MIN),
            ("4294967298", 2),
            ("99999999999999999999", -1),
            ("-99999999999999999999", 0),
        ] {
            assert_eq!(atoi(text.as_bytes()), want, "{text}");
        }
    }
}
