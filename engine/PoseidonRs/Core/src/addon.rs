//! `AddonRegistry` matching `AddonSystem`'s `MapStringToClass<AddonInfo, AutoArray<AddonInfo>>`
//! (`engine/Poseidon/Asset/Addon/AddonSystem.cpp`).
//!
//! Matches C++ default `MapClassTraits<AddonInfo>` (`HashMap.hpp`): case-sensitive `strcmp`
//! comparison and `CalculateStringHashValue` hashing on the raw addon name.

use crate::string_map::{Keyed, StringMap};
use crate::text::until_nul;

/// Stored addon metadata (`AddonInfo`: name -> prefix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddonInfo {
    name: Vec<u8>,
    prefix: Vec<u8>,
}

impl AddonInfo {
    pub fn new(name: &[u8], prefix: &[u8]) -> Self {
        Self { name: until_nul(name).to_vec(), prefix: until_nul(prefix).to_vec() }
    }

    #[inline]
    pub fn name(&self) -> &[u8] {
        &self.name
    }

    #[inline]
    pub fn prefix(&self) -> &[u8] {
        &self.prefix
    }
}

impl Keyed for AddonInfo {
    fn key(&self) -> &[u8] {
        &self.name
    }
}

/// Case-sensitive addon registry backed by [`StringMap`], matching C++ `AddonInfoMap`.
#[derive(Clone, Debug, Default)]
pub struct AddonRegistry {
    map: StringMap<AddonInfo>,
}

impl AddonRegistry {
    pub fn new() -> Self {
        Self { map: StringMap::new() }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.map.len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// `AddonSystem::RegisterAddon(name, prefix)`.
    ///
    /// Duplicate names (exact case-sensitive `strcmp`) overwrite the existing entry in place.
    pub fn register(&mut self, name: &[u8], prefix: &[u8]) {
        self.map.insert(AddonInfo::new(name, prefix));
    }

    /// `AddonSystem::FindAddonInfo(name)`.
    pub fn find(&self, name: &[u8]) -> Option<&AddonInfo> {
        self.map.get(until_nul(name))
    }

    /// Convenience helper returning just the stored prefix bytes.
    pub fn find_prefix(&self, name: &[u8]) -> Option<&[u8]> {
        self.find(name).map(AddonInfo::prefix)
    }

    /// `AddonSystem::ClearRegistry()`.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Iterate registered addons in `StringMap` chain order.
    pub fn iter(&self) -> impl Iterator<Item = &AddonInfo> {
        self.map.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_sensitive_lookup_matches_cpp_map() {
        let mut reg = AddonRegistry::new();
        reg.register(b"CA_Wheeled", b"ca\\wheeled\\");
        assert_eq!(reg.len(), 1);

        let info = reg.find(b"CA_Wheeled").unwrap();
        assert_eq!(info.name(), b"CA_Wheeled");
        assert_eq!(info.prefix(), b"ca\\wheeled\\");
        assert_eq!(reg.find_prefix(b"CA_Wheeled\0extra"), Some(b"ca\\wheeled\\".as_slice()));
        // Different case does not match in C++ default MapClassTraits (strcmp).
        assert!(reg.find(b"ca_wheeled").is_none());
        assert!(reg.find(b"CA_WHEELED").is_none());
        assert!(reg.find(b"missing").is_none());
    }

    #[test]
    fn mixed_case_coexists_exact_duplicate_overwrites_and_clear_empties() {
        let mut reg = AddonRegistry::new();
        reg.register(b"MyAddon", b"addons\\v1\\");
        reg.register(b"myaddon", b"addons\\lower\\");
        assert_eq!(reg.len(), 2);
        assert_eq!(reg.find_prefix(b"MyAddon"), Some(b"addons\\v1\\".as_slice()));
        assert_eq!(reg.find_prefix(b"myaddon"), Some(b"addons\\lower\\".as_slice()));

        // Exact duplicate overwrites in place.
        reg.register(b"MyAddon", b"addons\\v2\\");
        assert_eq!(reg.len(), 2);
        assert_eq!(reg.find_prefix(b"MyAddon"), Some(b"addons\\v2\\".as_slice()));
        assert_eq!(reg.find_prefix(b"myaddon"), Some(b"addons\\lower\\".as_slice()));

        reg.clear();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
        assert!(reg.find(b"MyAddon").is_none());
        assert!(reg.find(b"myaddon").is_none());
    }

    #[test]
    fn grows_beyond_default_chain_capacity() {
        let mut reg = AddonRegistry::new();
        for i in 0..600 {
            let name = format!("Addon_{i}");
            let prefix = format!("pfx\\{i}\\");
            reg.register(name.as_bytes(), prefix.as_bytes());
        }
        assert_eq!(reg.len(), 600);
        for i in 0..600 {
            let query = format!("Addon_{i}");
            let expected = format!("pfx\\{i}\\");
            assert_eq!(reg.find_prefix(query.as_bytes()), Some(expected.as_bytes()));
        }
    }
}
