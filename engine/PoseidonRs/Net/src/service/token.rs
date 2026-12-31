//! The secret by which the master server knows a game server again, and its file.
//!
//! It must never get into a log.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};

use poseidon_core::path::from_bytes;
use poseidon_core::text::until_nul;

use super::json::{self, Value};

/// `CaptureIssuedServerToken`: the token in the answer to a registration, if there is a new one.
pub fn issued(answer: &[u8]) -> Option<Vec<u8>> {
    let answer = json::parse(answer)?;
    answer.get("token").and_then(Value::string).filter(|token| !token.is_empty()).map(Into::into)
}

/// `StartMasterServerPublisher`: one file for each port, in the user's folder.
pub fn path(folder: &[u8], port: i32) -> Vec<u8> {
    let folder = until_nul(folder);
    let separator: &[u8] = match folder.last() {
        None | Some(b'/' | b'\\') => b"",
        Some(_) => b"/",
    };
    [folder, separator, format!("papabear_token_{port}").as_bytes()].concat()
}

/// `LoadServerTokenLocked`: the first line of the file. Empty if it cannot be read.
///
/// DIVERGENCE: on Windows, C++ reads the UTF-8 of the path in the code page of the system, so that
/// it does not find a folder with other letters than ASCII.
pub fn load(path: &[u8]) -> Vec<u8> {
    let mut line = Vec::new();
    if let Ok(file) = File::open(from_bytes(until_nul(path))) {
        // Like C++, keep what was read before an error.
        let _ = BufReader::new(file).read_until(b'\n', &mut line);
    }
    while let Some(b'\n' | b'\r' | b' ') = line.last() {
        line.pop();
    }
    line
}

/// `StoreMasterServerServiceTokenFile`: replace the file at once, by way of another one, so that
/// there is always a whole one. False if that fails; the old one stays then.
///
/// DIVERGENCE: on Windows, C++ waits until the new name is on the disk, and see [`load`].
pub fn store(path: &[u8], token: &[u8]) -> bool {
    let path = until_nul(path);
    let temporary = from_bytes(&[path, b".tmp"].concat());
    let stored = File::create(&temporary)
        .and_then(|mut file| file.write_all(token))
        .and_then(|()| fs::rename(&temporary, from_bytes(path)));
    if stored.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    stored.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issued_tokens() {
        assert_eq!(issued(br#"{"ok":true,"token":"abc"}"#), Some(b"abc".to_vec()));
        for answer in [&b"{}"[..], b"", b"[\"token\"]", br#"{"token":""}"#, br#"{"token":5}"#] {
            assert_eq!(issued(answer), None, "{answer:?}");
        }
    }

    #[test]
    fn paths() {
        assert_eq!(path(b"", 2302), b"papabear_token_2302");
        assert_eq!(path(b"a", 2302), b"a/papabear_token_2302");
        assert_eq!(path(b"a\\", -1), b"a\\papabear_token_-1");
    }

    #[test]
    fn file_is_replaced() {
        let folder = std::env::temp_dir().join(format!("poseidon-token-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = path(&poseidon_core::path::to_bytes(&folder), 1);
        assert_eq!(load(&file), b"");
        assert!(store(&file, b"first-token"));
        assert!(store(&file, b"second \r\r"));
        assert_eq!(load(&file), b"second");
        assert!(store(&file, b"one\ntwo"));
        assert_eq!(load(&file), b"one");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "no temporary file is left");
        assert!(!store(&[&file[..], b"/nowhere"].concat(), b"token"));
        fs::remove_dir_all(&folder).unwrap();
    }
}
