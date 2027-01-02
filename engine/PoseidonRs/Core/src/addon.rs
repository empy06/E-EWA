//! `AddonRegistry` matching `AddonSystem`'s `MapStringToClass<AddonInfo, AutoArray<AddonInfo>>`
//! (`engine/Poseidon/Asset/Addon/AddonSystem.cpp`).
//!
//! DIVERGENCE: `AddonSystem::AddonInfoMap` in C++ uses the default case-sensitive
//! `MapClassTraits<AddonInfo>` (`strcmp` + `CalculateStringHashValue`). Here keys are
//! ASCII-lowercased so addon lookup is case-insensitive while preserving the stored `name` and
//! `prefix` bytes.

use crate::string_map::{Keyed, StringMap};
use crate::text::until_nul;

/// Stored addon metadata (`AddonInfo`: name -> prefix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddonInfo {
    name: Vec<u8>,
    prefix: Vec<u8>,
    key_lower: Vec<u8>,
}

impl AddonInfo {
    pub fn new(name: &[u8], prefix: &[u8]) -> Self {
        let name = until_nul(name).to_vec();
        let prefix = until_nul(prefix).to_vec();
        let key_lower = name.iter().map(u8::to_ascii_lowercase).collect();
        Self { name, prefix, key_lower }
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
        &self.key_lower
    }
}

/// Case-insensitive ASCII addon registry backed by [`StringMap`].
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
    /// Duplicate names (case-insensitive ASCII) overwrite the existing entry in place.
    pub fn register(&mut self, name: &[u8], prefix: &[u8]) {
        self.map.insert(AddonInfo::new(name, prefix));
    }

    /// `AddonSystem::FindAddonInfo(name)`.
    pub fn find(&self, name: &[u8]) -> Option<&AddonInfo> {
        let lower: Vec<u8> = until_nul(name).iter().map(u8::to_ascii_lowercase).collect();
        self.map.get(&lower)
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
    fn case_insensitive_lookup_preserves_original_bytes() {
        let mut reg = AddonRegistry::new();
        reg.register(b"CA_Wheeled", b"ca\\wheeled\\");
        assert_eq!(reg.len(), 1);

        let info = reg.find(b"ca_wheeled").unwrap();
        assert_eq!(info.name(), b"CA_Wheeled");
        assert_eq!(info.prefix(), b"ca\\wheeled\\");
        assert_eq!(reg.find_prefix(b"CA_WHEELED"), Some(b"ca\\wheeled\\".as_slice()));
        assert_eq!(reg.find_prefix(b"Ca_WhEeLeD\0extra"), Some(b"ca\\wheeled\\".as_slice()));
        assert!(reg.find(b"missing").is_none());
    }

    #[test]
    fn duplicate_overwrites_in_place_and_clear_empties() {
        let mut reg = AddonRegistry::new();
        reg.register(b"MyAddon", b"addons\\v1\\");
        reg.register(b"Other", b"addons\\other\\");
        assert_eq!(reg.len(), 2);

        // Registering the same name with different case replaces the existing entry.
        reg.register(b"myaddon", b"addons\\v2\\");
        assert_eq!(reg.len(), 2);
        let info = reg.find(b"MYADDON").unwrap();
        assert_eq!(info.name(), b"myaddon");
        assert_eq!(info.prefix(), b"addons\\v2\\");

        reg.clear();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
        assert!(reg.find(b"myaddon").is_none());
        assert!(reg.find(b"other").is_none());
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
            let query = format!("addon_{i}");
            let expected = format!("pfx\\{i}\\");
            assert_eq!(reg.find_prefix(query.as_bytes()), Some(expected.as_bytes()));
        }
    }
}
