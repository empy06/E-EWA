//! Voting system: `Vote`, `Voting` and `Votings` in `NetworkMisc.cpp` and `NetworkImplServer.hpp`.
//!
//! Matches `29c612d`: in `Votings::check`, each satisfied vote is copied out and removed before the callback runs,
//! so a callback that clears or modifies the voting list cannot invalidate the entry being applied.

use crate::rules::auth::{vote_selection_complete, vote_threshold_met};

/// A single vote cast by a player (`Vote`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vote {
    pub player: i32,
    pub value: Vec<u8>,
}

impl Vote {
    /// `Vote::HasValue`.
    pub fn has_value(&self, val: &[u8]) -> bool {
        self.value == val
    }
}

/// One active voting topic (`Voting`).
#[derive(Clone, Debug, Default)]
pub struct Voting {
    pub id: Vec<u8>,
    pub threshold: f32,
    pub selection: bool,
    votes: Vec<Vote>,
}

impl Voting {
    pub fn new(id: Vec<u8>, threshold: f32, selection: bool) -> Self {
        Self { id, threshold, selection, votes: Vec::new() }
    }

    pub fn votes(&self) -> &[Vote] {
        &self.votes
    }

    /// `Voting::HasID`.
    pub fn has_id(&self, id: &[u8]) -> bool {
        self.id == id
    }

    /// `Voting::Add`: replaces a player's previous vote if present, otherwise appends. Returns the index.
    pub fn add(&mut self, player: i32, value: Option<&[u8]>) -> usize {
        let index = match self.votes.iter().position(|v| v.player == player) {
            Some(i) => i,
            None => {
                self.votes.push(Vote { player, value: Vec::new() });
                self.votes.len() - 1
            }
        };
        self.votes[index].value = value.map(|v| v.to_vec()).unwrap_or_default();
        index
    }

    /// `Voting::GetValue`: returns `(best_value, max_votes, second_max_votes)`.
    /// When there are no votes, returns `(None, 0, 0)` (leaving `n`/`n2` untouched in C++ when empty).
    pub fn best_value(&self) -> (Option<&[u8]>, i32, i32) {
        if self.votes.is_empty() {
            return (None, 0, 0);
        }
        let mut values: Vec<&Vote> = Vec::new();
        let mut counts: Vec<i32> = Vec::new();
        for vote in &self.votes {
            match values.iter().position(|v| v.has_value(&vote.value)) {
                Some(j) => counts[j] += 1,
                None => {
                    values.push(vote);
                    counts.push(1);
                }
            }
        }
        let mut best_idx: Option<usize> = None;
        let mut max_votes: i32 = 0;
        for (i, &c) in counts.iter().enumerate() {
            if c > max_votes {
                max_votes = c;
                best_idx = Some(i);
            }
        }
        let mut max2_votes: i32 = 0;
        for (i, &c) in counts.iter().enumerate() {
            if c > max2_votes && Some(i) != best_idx {
                max2_votes = c;
            }
        }
        (best_idx.map(|i| values[i].value.as_slice()), max_votes, max2_votes)
    }

    /// `Voting::Check`: `identities` holds the `dpnid` of every present player.
    pub fn check(&self, identities: &[i32]) -> bool {
        let n = i32::try_from(identities.len()).unwrap_or(i32::MAX);
        let mut sum: i32 = 0;
        for vote in &self.votes {
            if identities.contains(&vote.player) {
                sum += 1;
            }
        }
        if vote_threshold_met(sum, n, self.threshold) {
            return true;
        }
        if !self.selection {
            return false;
        }
        let rest = n.wrapping_sub(sum);
        let (_, first, second) = self.best_value();
        vote_selection_complete(first, second, rest)
    }
}

/// A resolved vote ready to be applied: `(id, best_value)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedVote {
    pub id: Vec<u8>,
    pub value: Option<Vec<u8>>,
}

/// Collection of active votings (`Votings`).
#[derive(Clone, Debug, Default)]
pub struct Votings {
    items: Vec<Voting>,
}

impl Votings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[Voting] {
        &self.items
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// `Votings::Add`: adds/updates a vote and checks whether it is now satisfied.
    /// If satisfied, the voting is copied and deleted before returning `Some(AppliedVote)`.
    pub fn add(
        &mut self,
        id: &[u8],
        threshold: f32,
        player: i32,
        value: Option<&[u8]>,
        selection: bool,
        identities: &[i32],
    ) -> Option<AppliedVote> {
        let index = match self.items.iter().position(|v| v.has_id(id)) {
            Some(i) => i,
            None => {
                self.items.push(Voting::new(id.to_vec(), threshold, selection));
                self.items.len() - 1
            }
        };
        self.items[index].add(player, value);
        if self.items[index].check(identities) {
            let copy = self.items.remove(index);
            let value = copy.best_value().0.map(|v| v.to_vec());
            Some(AppliedVote { id: copy.id, value })
        } else {
            None
        }
    }

    /// `Votings::Check`: checks all active votings, copying and removing each satisfied voting before invoking
    /// `apply(id, value)`. Matches `29c612d` so `apply` may safely mutate or clear this `Votings`.
    pub fn check(&mut self, identities: &[i32], mut apply: impl FnMut(&mut Self, AppliedVote)) {
        let mut i = 0;
        while i < self.items.len() {
            if self.items[i].check(identities) {
                let copy = self.items.remove(i);
                let value = copy.best_value().0.map(|v| v.to_vec());
                apply(self, AppliedVote { id: copy.id, value });
            } else {
                i += 1;
            }
        }
    }
}
