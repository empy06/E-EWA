//! The list of game servers in the menu, which another thread fetches.
//!
//! C++ keeps the thread and the lists. This decides what to do with them.

/// `MasterServerBrowserState`. The other two of C++ are never reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle = 0,
    ListTransfer = 1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Browser {
    state: State,
    /// Whether the result of the last fetch is still wanted.
    wanted: bool,
}

/// What [`Browser::think`] makes of a finished fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finished {
    /// Show what was fetched. After a failure that is nothing.
    Show,
    /// The list was cleared in the meantime: show nothing.
    Discard,
}

impl Browser {
    pub fn state(&self) -> State {
        self.state
    }

    /// `UpdateMasterServerBrowser`: whether to fetch the list. Not while a fetch is running.
    ///
    /// After [`Self::halt`] one may still run. The caller has to wait for it then, and its result
    /// is lost.
    pub fn update(&mut self) -> bool {
        if self.state == State::ListTransfer {
            return false;
        }
        *self = Self { state: State::ListTransfer, wanted: true };
        true
    }

    /// `ThinkMasterServerBrowser`. `done`: the thread has finished.
    pub fn think(&mut self, done: bool) -> Option<Finished> {
        if self.state != State::ListTransfer || !done {
            return None;
        }
        let finished = if self.wanted { Finished::Show } else { Finished::Discard };
        *self = Self::default();
        Some(finished)
    }

    /// `HaltMasterServerBrowser`: no longer wait for the fetch.
    pub fn halt(&mut self) {
        self.state = State::Idle;
    }

    /// `ClearMasterServerBrowser`
    pub fn clear(&mut self) {
        self.wanted = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_shown_by_think_only() {
        let mut browser = Browser::default();
        assert_eq!(browser.think(true), None);
        assert!(browser.update());
        assert!(!browser.update(), "one at a time");
        assert_eq!(browser.think(false), None);
        assert_eq!(browser.state(), State::ListTransfer);
        assert_eq!(browser.think(true), Some(Finished::Show));
        assert_eq!(browser, Browser::default());
    }

    #[test]
    fn clear_discards_a_running_fetch() {
        let mut browser = Browser::default();
        browser.update();
        browser.clear();
        assert_eq!(browser.think(true), Some(Finished::Discard));
        assert_eq!(browser.state(), State::Idle);
    }

    #[test]
    fn halt_stops_waiting() {
        let mut browser = Browser::default();
        browser.update();
        browser.halt();
        assert_eq!((browser.state(), browser.think(true)), (State::Idle, None));
        assert!(browser.update());
    }
}
