//! Addresses of game servers and of the master server.

use poseidon_core::text::until_nul;

use super::atoi;

/// `TryParseMasterServerServiceServerAddress`: what is before and after the last colon. Callers
/// also see the parts of an address that is refused, see [`is_usable`].
///
/// An IPv6 address keeps its brackets.
pub fn split(url: &[u8]) -> (&[u8], i32) {
    let url = until_nul(url);
    match url.iter().rposition(|&c| c == b':') {
        Some(colon) => (&url[..colon], atoi(&url[colon + 1..])),
        None => (b"", 0),
    }
}

pub fn is_usable(address: &[u8], port: i32) -> bool {
    !address.is_empty() && port > 0
}

/// `BuildMasterServerServiceServerId`: empty if the address is not usable.
pub fn server_id(address: &[u8], port: i32) -> Vec<u8> {
    if is_usable(address, port) {
        [address, format!(":{port}").as_bytes()].concat()
    } else {
        Vec::new()
    }
}

/// `FormatNetworkMasterServerAttribution`: who runs the list of servers, as shown in menus.
pub fn attribution(host: &[u8]) -> Vec<u8> {
    let host = until_nul(host);
    let name = [&b"https://"[..], b"http://"].iter().find_map(|scheme| host.strip_prefix(*scheme));
    let name = if host.is_empty() { b"disabled" } else { name.unwrap_or(host) };
    [b"Operated by ", name].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses() {
        for (url, address, port, usable) in [
            ("10.0.0.5:2302", "10.0.0.5", 2302, true),
            ("[::1]:2302", "[::1]", 2302, true),
            ("::1", ":", 1, true),
            (":2302", "", 2302, false),
            ("host:", "host", 0, false),
            ("host:-1", "host", -1, false),
            ("host", "", 0, false),
        ] {
            let parts = split(url.as_bytes());
            assert_eq!(parts, (address.as_bytes(), port), "{url}");
            assert_eq!(is_usable(parts.0, parts.1), usable, "{url}");
            let id = if usable { url.as_bytes() } else { b"" };
            assert_eq!(server_id(parts.0, parts.1), id, "{url}");
        }
    }

    #[test]
    fn attribution_includes_the_configured_endpoint() {
        for (host, want) in [
            ("https://master.example", "Operated by master.example"),
            ("http://master.example", "Operated by master.example"),
            ("master.example", "Operated by master.example"),
            ("https://", "Operated by "),
            ("", "Operated by disabled"),
        ] {
            assert_eq!(attribution(host.as_bytes()), want.as_bytes(), "{host}");
        }
    }
}
