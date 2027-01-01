//! Per-message authorization classification: `NetworkServerDispatch.hpp` and `NetworkServerDispatch.cpp`.

/// `Poseidon::MsgAuth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MsgAuth {
    Public = 0,
    GameMaster = 1,
    ServerOrigin = 2,
    ObjectOwner = 3,
    Unconnected = 4,
}

/// The `NetworkMessageType` values classified as `ServerOrigin` in `NetworkServerDispatch.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerOriginTypes {
    pub player: i32,
    pub logout: i32,
    pub squad: i32,
    pub integrity_question: i32,
    pub player_state: i32,
    pub change_owner: i32,
}

/// `ClassifyAuth` from `NetworkServerDispatch.cpp`. Returns `None` for out-of-range message types.
pub fn classify_auth(
    msg_type: i32,
    total_types: i32,
    server_origin: &ServerOriginTypes,
) -> Option<MsgAuth> {
    if msg_type < 0 || msg_type >= total_types {
        return None;
    }
    let is_server_origin = msg_type == server_origin.player
        || msg_type == server_origin.logout
        || msg_type == server_origin.squad
        || msg_type == server_origin.integrity_question
        || msg_type == server_origin.player_state
        || msg_type == server_origin.change_owner;
    Some(if is_server_origin { MsgAuth::ServerOrigin } else { MsgAuth::Public })
}
