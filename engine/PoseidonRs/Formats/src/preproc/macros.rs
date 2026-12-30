//! The table of `#define`s: `Preproc::DefineSymb` in a `MapStringToClass`.
//!
//! Not a [`poseidon_core::StringMap`], because `#undef` depends on the position in the chain.

use std::rc::Rc;

use poseidon_core::string_map::hash;

const FIRST_TABLE_SIZE: usize = 15;
const ITEMS_PER_CHAIN: usize = 32;

#[derive(Clone, Debug, Default)]
pub struct Macro {
    pub name: Vec<u8>,
    pub params: Rc<[Rc<[u8]>]>,
    pub value: Rc<[u8]>,
    /// Being expanded, or hit by the `#undef` bug (see [`MacroTable::undef`]): not expanded, but
    /// still defined for `#ifdef`.
    pub blocked: bool,
}

#[derive(Debug)]
pub struct MacroTable {
    chains: Vec<Vec<Macro>>,
    count: usize,
}

impl MacroTable {
    pub fn new() -> Self {
        Self { chains: vec![Vec::new(); FIRST_TABLE_SIZE], count: 0 }
    }

    fn slot(&self, name: &[u8]) -> usize {
        hash(name) as usize % self.chains.len()
    }

    /// Number of names a lookup may have to compare.
    pub fn lookup_cost(&self, name: &[u8]) -> usize {
        self.chains[self.slot(name)].len()
    }

    pub fn get(&self, name: &[u8]) -> Option<&Macro> {
        self.chains[self.slot(name)].iter().find(|item| item.name == name)
    }

    pub fn get_mut(&mut self, name: &[u8]) -> Option<&mut Macro> {
        let slot = self.slot(name);
        self.chains[slot].iter_mut().find(|item| item.name == name)
    }

    /// Add, or replace in place.
    pub fn define(&mut self, item: Macro) {
        if let Some(old) = self.get_mut(&item.name) {
            *old = item;
            return;
        }
        if self.count == ITEMS_PER_CHAIN * self.chains.len() {
            let size = (self.chains.len() + 1) * 2 - 1;
            let old = std::mem::replace(&mut self.chains, vec![Vec::new(); size]);
            for item in old.into_iter().flatten() {
                let slot = self.slot(&item.name);
                self.chains[slot].push(item);
            }
        }
        let slot = self.slot(&item.name);
        self.chains[slot].push(item);
        self.count += 1;
    }

    /// Remove a macro, if there is one.
    ///
    /// C++ moves the rest of the chain down with an assignment that leaves out the blocked flag,
    /// and starts with a new, blocked item. So the next macro in the chain stops expanding until
    /// it is defined again, and flags already set stay at their position.
    pub fn undef(&mut self, name: &[u8]) {
        let slot = self.slot(name);
        let chain = &mut self.chains[slot];
        let Some(at) = chain.iter().position(|item| item.name == name) else { return };
        chain.remove(at);
        self.count -= 1;
        for i in (at + 1..chain.len()).rev() {
            chain[i].blocked = chain[i - 1].blocked;
        }
        if let Some(next) = chain.get_mut(at) {
            next.blocked = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn define(table: &mut MacroTable, name: &str) {
        table.define(Macro { name: name.into(), ..Macro::default() });
    }

    fn blocked(table: &MacroTable, names: &[&str]) -> Vec<bool> {
        names.iter().map(|name| table.get(name.as_bytes()).unwrap().blocked).collect()
    }

    #[test]
    fn undef_blocks_the_next_macro_in_the_chain() {
        // 15 apart, so all in one chain.
        let names = ["A", "P", "_", "n"];
        let mut table = MacroTable::new();
        for name in names {
            assert_eq!(table.slot(name.as_bytes()), table.slot(b"A"));
            define(&mut table, name);
        }
        table.undef(b"P");
        assert!(table.get(b"P").is_none());
        assert_eq!(blocked(&table, &["A", "_", "n"]), [false, true, false]);
        // The flag stays in the second place.
        table.undef(b"A");
        assert_eq!(blocked(&table, &["_", "n"]), [true, true]);
        define(&mut table, "_");
        assert_eq!(blocked(&table, &["_", "n"]), [false, true]);
        table.undef(b"n");
        table.undef(b"not there");
        assert_eq!(blocked(&table, &["_"]), [false]);
    }

    #[test]
    fn growing_keeps_everything() {
        let mut table = MacroTable::new();
        for i in 0..1000 {
            define(&mut table, &format!("m{i}"));
            define(&mut table, &format!("m{i}"));
        }
        assert_eq!((table.count, table.chains.len()), (1000, 63));
        assert!((0..1000).all(|i| table.get(format!("m{i}").as_bytes()).is_some()));
    }
}
