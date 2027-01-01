//! Where files that other players send may go: `NetworkCustomAssets.hpp`, the folder of received missions
//! (`NetworkMissionTransfer.cpp`) and the upload folder of the server (`GetRelUploadPath` in `NetworkServerMsg.cpp`
//! and `NetworkServerMsgOnMessage.cpp`).
//!
//! Texts are those of C++ before their first NUL; an empty result is an empty `RString`. Cases are compared in ASCII
//! only, as `stricmp` does in the C locale.

use poseidon_core::text::eq_ignore_case;

/// `NetworkSquadFileMaxSize`: the largest picture of a squad.
pub const SQUAD_FILE_MAX_SIZE: usize = 1024 * 1024;

fn join(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn starts_with_ignore_case(text: &[u8], prefix: &[u8]) -> bool {
    text.len() >= prefix.len() && eq_ignore_case(&text[..prefix.len()], prefix)
}

/// The last `/` or `\`, as `findLastSep` and the copies of it in `NetworkCustomAssets.hpp`.
fn last_separator(text: &[u8]) -> Option<usize> {
    text.iter().rposition(|&c| c == b'/' || c == b'\\')
}

fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    text.windows(what.len()).position(|window| window == what)
}

/// `IsSafeNetworkAssetPathComponent`: one name, without a way up or into another folder.
pub fn is_safe_component(value: &[u8]) -> bool {
    !value.is_empty()
        && value != b"."
        && value != b".."
        && !value.iter().any(|&c| c == b'/' || c == b'\\' || c == b':')
}

/// `IsNetworkHttpUrl`.
pub fn is_http_url(value: &[u8]) -> bool {
    value.starts_with(b"http://") || value.starts_with(b"https://")
}

/// `NetworkSquadPictureStorageName`: the name of a picture on disk, which for an address is its last part.
pub fn squad_picture_storage_name(picture: &[u8]) -> &[u8] {
    if picture.is_empty() || !is_http_url(picture) {
        return picture;
    }
    match last_separator(picture) {
        Some(at) => &picture[at + 1..],
        None => picture,
    }
}

/// `BuildNetworkSquadPictureRelativePath`.
pub fn squad_picture_relative_path(squad_nick: &[u8], picture: &[u8]) -> Vec<u8> {
    let storage = squad_picture_storage_name(picture);
    if !is_safe_component(squad_nick) || !is_safe_component(storage) {
        return Vec::new();
    }
    join(&[b"squads/", squad_nick, b"/", storage])
}

fn under_tmp(relative: Vec<u8>) -> Vec<u8> {
    if relative.is_empty() {
        relative
    } else {
        join(&[b"tmp/", &relative])
    }
}

/// `BuildNetworkSquadPictureTmpPath`.
pub fn squad_picture_tmp_path(squad_nick: &[u8], picture: &[u8]) -> Vec<u8> {
    under_tmp(squad_picture_relative_path(squad_nick, picture))
}

/// `BuildNetworkSquadPictureDownloadUrl`: an address as it is, or a name next to the squad's XML file.
pub fn squad_picture_download_url(squad_xml_url: &[u8], picture: &[u8]) -> Vec<u8> {
    if is_http_url(picture) {
        let climbs = [&b"/../"[..], b"/./", b"\\..\\", b"\\.\\"];
        if climbs.iter().any(|climb| find(picture, climb).is_some()) {
            return Vec::new();
        }
        return if is_safe_component(squad_picture_storage_name(picture)) {
            picture.to_vec()
        } else {
            Vec::new()
        };
    }
    if !is_safe_component(picture) {
        return Vec::new();
    }
    match last_separator(squad_xml_url) {
        Some(at) => join(&[&squad_xml_url[..=at], picture]),
        None => picture.to_vec(),
    }
}

/// The path `FindNetworkSquadPicturePath` asks about, or empty if it asks about none.
pub fn squad_picture_path(user_dir: &[u8], squad_nick: &[u8], picture: &[u8]) -> Vec<u8> {
    let relative = squad_picture_tmp_path(squad_nick, picture);
    if relative.is_empty() {
        relative
    } else {
        join(&[user_dir, &relative])
    }
}

/// `IsNetworkPlayerFaceAssetName`.
pub fn is_face_asset_name(name: &[u8]) -> bool {
    eq_ignore_case(name, b"face.paa") || eq_ignore_case(name, b"face.jpg")
}

/// `BuildNetworkPlayerStorageKey`: the folder of a player, named by the number.
pub fn storage_key(player_id: i32) -> Vec<u8> {
    if player_id <= 0 {
        Vec::new()
    } else {
        player_id.to_string().into_bytes()
    }
}

/// `IsNetworkPlayerStorageKey`: digits only.
pub fn is_storage_key(key: &[u8]) -> bool {
    is_safe_component(key) && key.iter().all(u8::is_ascii_digit)
}

/// `NormalizeNetworkPathSeparators`: `/` for `\`; empty if it would not fit the buffer of 1024 bytes.
pub fn normalize_separators(path: &[u8]) -> Vec<u8> {
    if path.len() >= 1024 {
        return Vec::new();
    }
    path.iter().map(|&c| if c == b'\\' { b'/' } else { c }).collect()
}

/// `BuildNetworkPlayerAssetRelativePath`.
pub fn player_asset_relative_path(key: &[u8], asset: &[u8]) -> Vec<u8> {
    if !is_storage_key(key) || !is_safe_component(asset) || !is_face_asset_name(asset) {
        return Vec::new();
    }
    join(&[b"players/", key, b"/", asset])
}

/// `BuildNetworkPlayerAssetRelativeDir`.
pub fn player_asset_relative_dir(key: &[u8]) -> Vec<u8> {
    if !is_storage_key(key) {
        return Vec::new();
    }
    join(&[b"players/", key, b"/"])
}

/// `BuildNetworkPlayerAssetTmpPath`.
pub fn player_asset_tmp_path(key: &[u8], asset: &[u8]) -> Vec<u8> {
    under_tmp(player_asset_relative_path(key, asset))
}

/// `BuildNetworkPlayerAssetTmpDir`.
pub fn player_asset_tmp_dir(key: &[u8]) -> Vec<u8> {
    under_tmp(player_asset_relative_dir(key))
}

/// `BuildNetworkServerUploadPath`.
pub fn server_upload_path(server_tmp_dir: &[u8], relative: &[u8]) -> Vec<u8> {
    if relative.is_empty() {
        return Vec::new();
    }
    join(&[&normalize_separators(server_tmp_dir), b"/", &normalize_separators(relative)])
}

/// `BuildNetworkServerSquadPictureUploadPath`.
pub fn server_squad_picture_upload_path(
    server_tmp_dir: &[u8],
    squad_nick: &[u8],
    picture: &[u8],
) -> Vec<u8> {
    server_upload_path(server_tmp_dir, &squad_picture_relative_path(squad_nick, picture))
}

/// `BuildNetworkServerPlayerUploadDir`.
pub fn server_player_upload_dir(server_tmp_dir: &[u8], player_id: i32) -> Vec<u8> {
    server_upload_path(server_tmp_dir, &player_asset_relative_dir(&storage_key(player_id)))
}

/// `BuildNetworkServerPlayerAssetUploadPath`.
pub fn server_player_asset_upload_path(
    server_tmp_dir: &[u8],
    player_id: i32,
    asset: &[u8],
) -> Vec<u8> {
    server_upload_path(server_tmp_dir, &player_asset_relative_path(&storage_key(player_id), asset))
}

/// `BuildNetworkPlayerSoundRelativePath`.
pub fn player_sound_relative_path(key: &[u8], sound: &[u8]) -> Vec<u8> {
    if !is_storage_key(key) || !is_safe_component(sound) {
        return Vec::new();
    }
    join(&[b"players/", key, b"/sound/", sound])
}

/// `BuildNetworkPlayerSoundRelativeDir`.
pub fn player_sound_relative_dir(key: &[u8]) -> Vec<u8> {
    if !is_storage_key(key) {
        return Vec::new();
    }
    join(&[b"players/", key, b"/sound/"])
}

/// `BuildNetworkPlayerSoundTmpPath`.
pub fn player_sound_tmp_path(key: &[u8], sound: &[u8]) -> Vec<u8> {
    under_tmp(player_sound_relative_path(key, sound))
}

/// `BuildNetworkPlayerSoundTmpDir`.
pub fn player_sound_tmp_dir(key: &[u8]) -> Vec<u8> {
    under_tmp(player_sound_relative_dir(key))
}

/// `BuildNetworkServerPlayerSoundUploadDir`.
pub fn server_player_sound_upload_dir(server_tmp_dir: &[u8], player_id: i32) -> Vec<u8> {
    server_upload_path(server_tmp_dir, &player_sound_relative_dir(&storage_key(player_id)))
}

/// `BuildNetworkServerPlayerSoundUploadPath`.
pub fn server_player_sound_upload_path(
    server_tmp_dir: &[u8],
    player_id: i32,
    sound: &[u8],
) -> Vec<u8> {
    server_upload_path(server_tmp_dir, &player_sound_relative_path(&storage_key(player_id), sound))
}

/// `BuildNetworkCustomRadioSoundPath`: a sound of another player, or one of ours.
pub fn custom_radio_sound_path(
    remote_player: &[u8],
    sound: &[u8],
    local_sound_dir: &[u8],
) -> Vec<u8> {
    if !remote_player.is_empty() {
        return player_sound_tmp_path(remote_player, sound);
    }
    if !is_safe_component(sound) {
        return Vec::new();
    }
    join(&[local_sound_dir, sound])
}

/// What `BuildNetworkCustomRadioMenuText` decodes from the code page: the name without its extension. `None` for an
/// empty name, for which C++ decodes nothing.
pub fn custom_radio_menu_name(sound: &[u8]) -> Option<&[u8]> {
    if sound.is_empty() {
        return None;
    }
    Some(match sound.iter().rposition(|&c| c == b'.') {
        Some(dot) => &sound[..dot],
        None => sound,
    })
}

/// `BuildNetworkTransferredAssetProbeTmpPath`.
pub fn probe_tmp_path(kind: &[u8], owner: &[u8], name: &[u8]) -> Vec<u8> {
    let is = |what: &[u8]| eq_ignore_case(kind, what);
    if is(b"player") || is(b"playerFace") {
        player_asset_tmp_path(owner, name)
    } else if is(b"playerSound") || is(b"sound") {
        player_sound_tmp_path(owner, name)
    } else if is(b"squad") || is(b"squadPicture") {
        squad_picture_tmp_path(owner, name)
    } else {
        Vec::new()
    }
}

/// `IsSafeNetworkTransferredAssetPath`: a path that one of the builders above makes, and nothing else.
pub fn is_safe_transferred_asset_path(path: &[u8]) -> bool {
    if let Some(name) = path.strip_prefix(b"tmp/players/") {
        let Some(slash) = name.iter().position(|&c| c == b'/') else { return false };
        let (player, relative) = (&name[..slash], &name[slash + 1..]);
        return match relative.strip_prefix(b"sound/") {
            Some(sound) => player_sound_tmp_path(player, sound) == path,
            None => player_asset_tmp_path(player, relative) == path,
        };
    }
    if let Some(nick) = path.strip_prefix(b"tmp/squads/") {
        let Some(slash) = nick.iter().position(|&c| c == b'/') else { return false };
        return squad_picture_tmp_path(&nick[..slash], &nick[slash + 1..]) == path;
    }
    false
}

/// `IsNetworkSquadTransferredAssetPath`.
pub fn is_squad_transferred_asset_path(path: &[u8]) -> bool {
    path.starts_with(b"tmp/squads/") && is_safe_transferred_asset_path(path)
}

/// `NetworkTransferredAssetMaxSize`.
pub fn transferred_asset_max_size(path: &[u8], max_custom_file_size: usize) -> usize {
    if is_squad_transferred_asset_path(path) {
        SQUAD_FILE_MAX_SIZE
    } else {
        max_custom_file_size
    }
}

/// `ShouldAcceptNetworkTransferredAsset`.
pub fn should_accept_transferred_asset(
    path: &[u8],
    size: usize,
    max_custom_file_size: usize,
) -> bool {
    is_safe_transferred_asset_path(path)
        && size <= transferred_asset_max_size(path, max_custom_file_size)
}

/// Where a path names the folder of the player for `is_safe_server_player_upload_path` and
/// `normalize_server_player_upload_path`: after the upload folder, or after `/players/<id>/` that is neither at the
/// start nor at the end.
enum UploadPlace {
    /// After the upload folder of the server.
    Server(usize),
    /// After the `/` that starts `/players/<id>/`, at this offset.
    Player(usize),
}

fn upload_place(normalized: &[u8], server_tmp_dir: &[u8], player_id: i32) -> Option<UploadPlace> {
    let prefix = server_player_upload_dir(server_tmp_dir, player_id);
    if prefix.is_empty() {
        return None;
    }
    if starts_with_ignore_case(normalized, &prefix) {
        return Some(UploadPlace::Server(prefix.len()));
    }
    let prefix = join(&[b"/", &player_asset_relative_dir(&storage_key(player_id))]);
    let at = find(normalized, &prefix)?;
    if at == 0 || at + prefix.len() == normalized.len() {
        return None;
    }
    Some(UploadPlace::Player(at))
}

/// `IsSafeNetworkServerPlayerUploadPath`: a file that a player sends to the server, which must be one of his own.
pub fn is_safe_server_player_upload_path(
    path: &[u8],
    server_tmp_dir: &[u8],
    player_id: i32,
) -> bool {
    let normalized = normalize_separators(path);
    let relative = match upload_place(&normalized, server_tmp_dir, player_id) {
        None => return false,
        Some(UploadPlace::Server(end)) => &normalized[end..],
        Some(UploadPlace::Player(at)) => {
            let prefix_len = 1 + player_asset_relative_dir(&storage_key(player_id)).len();
            &normalized[at + prefix_len..]
        }
    };
    is_safe_transferred_asset_path(&join(&[
        b"tmp/players/",
        &storage_key(player_id),
        b"/",
        relative,
    ]))
}

/// `NormalizeNetworkServerPlayerUploadPath`: where the server keeps such a file, or empty if it is refused.
pub fn normalize_server_player_upload_path(
    path: &[u8],
    server_tmp_dir: &[u8],
    player_id: i32,
) -> Vec<u8> {
    if !is_safe_server_player_upload_path(path, server_tmp_dir, player_id) {
        return Vec::new();
    }
    let normalized = normalize_separators(path);
    match upload_place(&normalized, server_tmp_dir, player_id) {
        Some(UploadPlace::Server(_)) => normalized,
        // The check above passed, so the place is one of these two; C++ looks again and finds the same.
        Some(UploadPlace::Player(at)) => server_upload_path(server_tmp_dir, &normalized[at + 1..]),
        None => Vec::new(),
    }
}

/// `GetRelUploadPath` of the server: the path after the upload folder of the player, or all of it.
pub fn relative_upload_path<'a>(path: &'a [u8], server_tmp_dir: &[u8], player_id: i32) -> &'a [u8] {
    let prefix = server_player_upload_dir(server_tmp_dir, player_id);
    if prefix.is_empty() || !starts_with_ignore_case(path, &prefix) {
        path
    } else {
        &path[prefix.len()..]
    }
}

/// `IsRelativePath` of `Filenames.hpp`.
fn is_relative_path(path: &[u8]) -> bool {
    path.first() != Some(&b'\\')
        && path.first() != Some(&b'/')
        && find(path, b"..").is_none()
        && !path.contains(&b':')
}

/// `IsSafeNetworkMissionFileName`: a name of a mission from the server that can be used in the cache.
pub fn is_safe_mission_file_name(name: &[u8]) -> bool {
    !name.is_empty() && is_relative_path(name) && !name.contains(&b'/') && !name.contains(&b'\\')
}

/// `BuildNetworkMissionTransferCacheBasePath`. `cache_folder` is what C++ puts before the name:
/// `CacheDir() + MPMissionsCachePath()`.
pub fn mission_cache_base_path(cache_folder: &[u8], mission_file_name: &[u8]) -> Vec<u8> {
    if !is_safe_mission_file_name(mission_file_name) {
        return Vec::new();
    }
    join(&[cache_folder, mission_file_name])
}

/// `BuildNetworkMissionTransferCachePboPath`.
pub fn mission_cache_pbo_path(cache_folder: &[u8], mission_file_name: &[u8]) -> Vec<u8> {
    let base = mission_cache_base_path(cache_folder, mission_file_name);
    if base.is_empty() {
        base
    } else {
        join(&[&base, b".pbo"])
    }
}

/// `GetFilenameExt` of `Filenames.hpp`.
fn file_name_ext(path: &[u8]) -> &[u8] {
    match last_separator(path) {
        Some(at) => &path[at + 1..],
        None if path.len() >= 2 && path[1] == b':' => &path[2..],
        None => path,
    }
}

/// `BuildNetworkMissionTransferCachePboPathFromTransferPath`: the same from the last part of a path the server sent,
/// which has to end in `.pbo`.
pub fn mission_cache_pbo_path_from_transfer(cache_folder: &[u8], transfer_path: &[u8]) -> Vec<u8> {
    let name = file_name_ext(transfer_path);
    match name.iter().rposition(|&c| c == b'.') {
        Some(dot) if eq_ignore_case(&name[dot..], b".pbo") => {
            mission_cache_pbo_path(cache_folder, &name[..dot])
        }
        _ => Vec::new(),
    }
}
