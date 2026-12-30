//! PBO archives ("banks"): `QFBank` in `engine/Poseidon/IO/Streams/QBStream.cpp`,
//! `FileBankManager` in `engine/Poseidon/IO/PackFiles.cpp` and the XOR1024 cipher in
//! `engine/Poseidon/Security/XOR1024.cpp`.
//!
//! A bank is `[properties] entry* terminator data*`. An entry is a NUL-terminated name and
//! five little-endian `i32`s. Data blocks follow in entry order, so offsets are implied by
//! the running total of lengths; the stored offset is ignored.
//!
//! Not ported here: mounting, locking and patch-file overrides, which belong to the file
//! server rather than the format.

mod cipher;
mod pack;
mod read;

pub use cipher::{Cipher, CipherLookup, Xor1024};
pub use pack::{
    pack, pack_dir, pack_encrypted, scan_dir, PackOptions, SourceFile, ENCRYPT, NO_COMPRESS,
};
pub use read::{Bank, BankError, Entry, Headers, Property, ReadEntryError};

/// Entry data is stored as is.
pub const MAGIC_STORED: i32 = 0;
/// Entry data is LZSS-compressed.
pub const MAGIC_COMPRESSED: i32 = i32::from_be_bytes(*b"Cprs");
/// Entry data is encrypted with the bank's `encryption` cipher.
pub const MAGIC_ENCRYPTED: i32 = i32::from_be_bytes(*b"Encr");
/// An empty leading entry that announces the property list.
pub const MAGIC_PROPERTIES: i32 = i32::from_be_bytes(*b"Vers");

#[cfg(test)]
mod tests {
    use super::*;
    use poseidon_core::text;

    fn no_cipher(_: &[u8]) -> Option<Box<dyn Cipher>> {
        None
    }

    fn xor(name: &[u8]) -> Option<Box<dyn Cipher>> {
        text::eq_ignore_case(name, b"xor1024").then(|| Box::<Xor1024>::default() as _)
    }

    fn fixture(name: &str) -> Vec<u8> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/pbo/");
        std::fs::read(format!("{dir}{name}")).unwrap()
    }

    fn sources() -> Vec<SourceFile> {
        [
            ("b\\Second.SQS", &b"second second second second"[..]),
            ("A.jpg", b"not packed"),
            ("empty.txt", b""),
        ]
        .map(|(name, data)| SourceFile { name: name.into(), time: 7, data: data.to_vec() })
        .to_vec()
    }

    fn encryption() -> Vec<Property> {
        vec![Property { name: b"encryption".to_vec(), value: b"XOR1024".to_vec() }]
    }

    fn check_contents(bank: &Bank<Vec<u8>>, ciphers: CipherLookup<'_>) {
        for file in sources() {
            assert_eq!(bank.read(&file.name, ciphers).unwrap(), file.data);
        }
        assert_eq!(bank.len(), 3);
        assert_eq!(bank.read(b"missing", ciphers), Err(ReadEntryError::NotFound));
    }

    #[test]
    fn reads_the_fixtures() {
        for name in ["addon_fixture.pbo", "mission_fixture.Intro.pbo", "triisl.pbo"] {
            let bank = Bank::parse(fixture(name), &no_cipher).unwrap();
            assert!(!bank.is_empty(), "{name}");
            for entry in bank.entries() {
                bank.read_entry(entry, &no_cipher).unwrap();
            }
        }
        let bank = Bank::parse(fixture("triisl.pbo"), &no_cipher).unwrap();
        assert!(bank.find(b"INTRO.Abel\\mission.sqm").is_some());
        assert!(bank.find(b"intro.abel/mission.sqm").is_some());
    }

    #[test]
    fn packed_banks_read_back() {
        for compress in [false, true] {
            let bytes = pack(&sources(), &PackOptions { compress, ..PackOptions::default() });
            assert!(bytes.starts_with(b"A.jpg\0"), "sorted, original case");
            let bank = Bank::parse(bytes, &no_cipher).unwrap();
            check_contents(&bank, &no_cipher);
            let magic = |name: &[u8]| bank.find(name).unwrap().magic;
            assert_eq!(magic(b"a.jpg"), MAGIC_STORED);
            assert_eq!(magic(b"empty.txt") == MAGIC_COMPRESSED, compress);
        }
    }

    #[test]
    fn encrypted_banks_need_their_cipher() {
        let bytes = pack_encrypted(&sources(), &Xor1024::default(), &encryption(), None);
        let bank = Bank::parse(bytes.clone(), &xor).unwrap();
        check_contents(&bank, &xor);
        assert_eq!(bank.read(b"a.jpg", &no_cipher), Err(ReadEntryError::UnknownCipher));
        // Without the cipher the engine sees an empty bank, not an error.
        assert!(Bank::parse(bytes, &no_cipher).unwrap().is_empty());
    }

    #[test]
    fn absurd_encrypted_header_size_is_rejected() {
        let bytes = pack_encrypted(&[], &Xor1024::default(), &encryption(), None);
        // The two sizes sit just before the 1024-byte encrypted header block.
        let sizes = bytes.len() - 1024 - 8;
        for bad in [-1i32, i32::MAX] {
            let mut bytes = bytes.clone();
            bytes[sizes + 4..sizes + 8].copy_from_slice(&bad.to_le_bytes());
            assert_eq!(Bank::parse(bytes, &xor).unwrap_err(), BankError::HeaderSize);
        }
    }

    #[test]
    fn truncated_and_empty_banks_do_not_fail() {
        assert!(Bank::parse(Vec::new(), &no_cipher).unwrap().is_empty());
        let mut bytes = pack(&sources(), &PackOptions::default());
        bytes.truncate(bytes.len() - 4);
        let bank = Bank::parse(bytes, &no_cipher).unwrap();
        assert_eq!(
            bank.read(b"b/second.sqs", &no_cipher).unwrap(),
            &b"second second second se"[..]
        );
    }
}
