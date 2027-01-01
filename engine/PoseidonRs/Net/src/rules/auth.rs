//! Who may do what on the server: `NetworkServerAuth.hpp`.
//!
//! Players are their numbers (`dpnid`); `ai_player` and `no_player` are `AI_PLAYER` and `NO_PLAYER`, and
//! `no_game_master` is `AI_PLAYER` where the game calls these. States are numbers of `NetworkGameState`.

use poseidon_core::text::eq_ignore_case;

/// `AdminLoginPasswordAccepted`: `password_admin` is the entry of the server's config, `None` if there is none.
/// A missing or empty one lets nobody in.
pub fn admin_password_accepted(password_admin: Option<&[u8]>, provided: &[u8]) -> bool {
    match password_admin {
        Some(real) if !real.is_empty() => provided == real,
        _ => false,
    }
}

/// `AdminLoginAllowed`.
pub fn admin_login_allowed(
    dedicated: bool,
    game_master: i32,
    voted_admin: bool,
    no_game_master: i32,
) -> bool {
    dedicated && (game_master == no_game_master || voted_admin)
}

/// `CommandFromGameMaster`.
pub fn command_from_game_master(dedicated: bool, from: i32, game_master: i32) -> bool {
    dedicated && from == game_master
}

/// `CommandFromPasswordAdmin`.
pub fn command_from_password_admin(
    dedicated: bool,
    from: i32,
    game_master: i32,
    voted_admin: bool,
) -> bool {
    dedicated && from == game_master && !voted_admin
}

/// `RemoteExecServerAuthorized`.
pub fn remote_exec_server_authorized(from: i32, game_master: i32, no_game_master: i32) -> bool {
    game_master != no_game_master && from == game_master
}

/// `RemoteExecPolicyMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteExecPolicy {
    DenyClient = 0,
    AllowListed = 1,
    AllowAll = 2,
}

impl RemoteExecPolicy {
    /// The value of the enum in C++; others count as `DenyClient`, which is what the C++ switch does with them.
    pub fn from_number(number: i32) -> Self {
        match number {
            1 => Self::AllowListed,
            2 => Self::AllowAll,
            _ => Self::DenyClient,
        }
    }
}

/// `RemoteExecNameAllowed`: the name is in the list, in any case.
pub fn remote_exec_name_allowed<'a>(
    allowed: impl IntoIterator<Item = &'a [u8]>,
    name: &[u8],
) -> bool {
    allowed.into_iter().any(|allowed| eq_ignore_case(allowed, name))
}

/// `RemoteExecClientAuthorized`.
pub fn remote_exec_client_authorized<'a>(
    from: i32,
    game_master: i32,
    bot_client: i32,
    no_game_master: i32,
    policy: RemoteExecPolicy,
    allowed: impl IntoIterator<Item = &'a [u8]>,
    name: &[u8],
) -> bool {
    if from == bot_client || (game_master != no_game_master && from == game_master) {
        return true;
    }
    match policy {
        RemoteExecPolicy::AllowAll => true,
        RemoteExecPolicy::AllowListed => remote_exec_name_allowed(allowed, name),
        RemoteExecPolicy::DenyClient => false,
    }
}

/// `ComputeAdminRights`: clears both bits, and sets one of them for the game master.
pub fn admin_rights(
    rights: i32,
    is_game_master: bool,
    voted_admin: bool,
    admin_bit: i32,
    voted_admin_bit: i32,
) -> i32 {
    let rights = rights & !(admin_bit | voted_admin_bit);
    match (is_game_master, voted_admin) {
        (false, _) => rights,
        (true, true) => rights | voted_admin_bit,
        (true, false) => rights | admin_bit,
    }
}

/// `CommandFromAdminOrBot`.
pub fn command_from_admin_or_bot(from: i32, game_master: i32, bot_client: i32) -> bool {
    from == bot_client || from == game_master
}

/// `SelectPlayerAuthorized`.
pub fn select_player_authorized(from: i32, player: i32, game_master: i32, bot_client: i32) -> bool {
    from == player || command_from_admin_or_bot(from, game_master, bot_client)
}

/// `VotingOpen`.
pub fn voting_open(dedicated: bool, game_master: i32, no_game_master: i32) -> bool {
    dedicated && game_master == no_game_master
}

/// `VoteThresholdMet`: more votes than the part `threshold` of the players. As in C++, `sum` and `n` are made
/// `float` and multiplied in `float`.
pub fn vote_threshold_met(sum: i32, n: i32, threshold: f32) -> bool {
    sum as f32 > threshold * n as f32
}

/// `VoteSelectionComplete`.
///
/// DIVERGENCE: `second + rest` overflows in C++ only past `INT_MAX` players; it wraps here.
pub fn vote_selection_complete(first: i32, second: i32, rest: i32) -> bool {
    first >= second.wrapping_add(rest)
}

/// `RoleSwapAllowed`.
pub fn role_swap_allowed(
    current: i32,
    new: i32,
    from: i32,
    ai_player: i32,
    no_player: i32,
) -> bool {
    ((current == ai_player || current == no_player) && new == from)
        || (current == from && (new == ai_player || new == no_player))
        || (current == ai_player && new == no_player)
        || (current == no_player && new == ai_player)
}

/// `RoleSelfRefreshAllowed`.
pub fn role_self_refresh_allowed(current: i32, new: i32, from: i32) -> bool {
    current == from && new == from
}

/// `RoleDuplicateClearRequired`.
pub fn role_duplicate_clear_required(found: i32, target: i32) -> bool {
    found >= 0 && found != target
}

/// `ShouldLockRole`.
pub fn should_lock_role(player: i32, from: i32, ai_player: i32, no_player: i32) -> bool {
    player != ai_player && player != no_player && player != from
}

/// The states of `NetworkGameState` that the rules about missions use.
#[derive(Clone, Copy, Debug)]
pub struct MissionStates {
    pub prepare_ok: i32,
    pub transfer_mission: i32,
    pub load_island: i32,
    pub briefing: i32,
    pub play: i32,
}

/// `DelayedRoleShouldStartMissionCatchUp`.
pub fn delayed_role_should_start_mission_catch_up(
    accepted_delayed_role: bool,
    server_state: i32,
    player_state: i32,
    has_role: bool,
    states: &MissionStates,
) -> bool {
    accepted_delayed_role
        && server_state >= states.transfer_mission
        && server_state <= states.briefing
        && player_state < states.briefing
        && has_role
}

/// `ShouldIgnoreStaleMissionReadyState`.
pub fn should_ignore_stale_mission_ready_state(
    requested_state: i32,
    player_state: i32,
    server_state: i32,
    states: &MissionStates,
) -> bool {
    server_state >= states.transfer_mission
        && server_state <= states.briefing
        && player_state >= states.transfer_mission
        && requested_state <= states.prepare_ok
}

/// `ShouldBroadcastNetworkMissionState`.
pub fn should_broadcast_mission_state(
    target_state: i32,
    joining_in_progress: bool,
    player_state: i32,
    mission_participant: bool,
    states: &MissionStates,
) -> bool {
    if !mission_participant && target_state >= states.transfer_mission {
        return false;
    }
    if !joining_in_progress {
        return true;
    }
    if target_state == states.briefing {
        return player_state >= states.load_island;
    }
    if target_state == states.play {
        return player_state >= states.briefing;
    }
    true
}

/// `ClientShouldAcceptTransferState` and `ClientShouldPrepareLoadIsland`, which are the same.
pub fn client_before_load_island(client_state: i32, load_island_state: i32) -> bool {
    client_state < load_island_state
}

/// `RelayEligible`.
pub fn relay_eligible(player: i32, player_state: i32, from: i32, min_state: i32) -> bool {
    player != from && player_state >= min_state
}
