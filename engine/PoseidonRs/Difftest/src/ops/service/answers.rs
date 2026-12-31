//! What is read from the answers of the master server.

use std::path::Path;

use poseidon_net::service::answer::{self, Mod, Session};

use super::json::random_string;
use super::pick;
use crate::dump::Dump;
use crate::mutate::Rng;

/// Every name that is looked for.
const KEYS: [&str; 56] = [
    "app",
    "address",
    "hostport",
    "hostname",
    "gametype",
    "impl",
    "actver",
    "reqver",
    "vertag",
    "password",
    "state",
    "ping",
    "numplayers",
    "maxplayers",
    "timeleft",
    "stateElapsedSeconds",
    "mod",
    "modPackages",
    "equalModRequired",
    "modId",
    "packageRevision",
    "compatible",
    "name",
    "version",
    "sha256",
    "publishedUnixMs",
    "folderName",
    "description",
    "authors",
    "homepageUrl",
    "downloadUrl",
    "sizeBytes",
    "server",
    "players",
    "mods",
    "playerHistory",
    "recentSessions",
    "role",
    "known",
    "observedUnixMs",
    "mission",
    "label",
    "playedMinutes",
    "peakPlayers",
    "endedUnixMs",
    "serverId",
    "maxPlayers",
    "App",
    "Hostname",
    "",
    "x",
    "modid",
    "hostport",
    "modPackages",
    "authors",
    "players",
];
const LISTS: [&str; 6] =
    ["modPackages", "authors", "players", "mods", "playerHistory", "recentSessions"];

/// Mostly the right type.
fn random_member(rng: &mut Rng, key: &str, depth: usize, out: &mut Vec<u8>) {
    let kind = if rng.below(8) == 0 {
        rng.below(5)
    } else if LISTS.contains(&key) {
        4
    } else if ["password", "equalModRequired", "compatible", "known"].contains(&key) {
        2
    } else if [
        "port", "ver", "ayers", "Ms", "Bytes", "Minutes", "state", "ping", "time", "Revision",
    ]
    .iter()
    .any(|part| key.contains(part))
        && !["version", "server"].contains(&key)
    {
        1
    } else {
        usize::from(key == "server") * 3
    };
    match kind {
        0 => random_string(rng, 100, out),
        1 => out.extend(
            pick(rng, &["0", "1", "-5", "2302", "12.9", "1234567890123", "1e99", "-1e10", "305"])
                .bytes(),
        ),
        2 => out.extend(pick(rng, &["true", "false", "null"]).bytes()),
        3 => random_object(rng, depth + 1, out),
        _ => random_list(rng, depth + 1, out),
    }
}

fn random_object(rng: &mut Rng, depth: usize, out: &mut Vec<u8>) {
    let everything = rng.below(3) == 0;
    out.push(b'{');
    let mut first = true;
    for key in KEYS {
        if !everything && rng.below(4) != 0 {
            continue;
        }
        if !std::mem::take(&mut first) {
            out.push(b',');
        }
        let key = if everything { key } else { *pick(rng, &KEYS.each_ref()) };
        out.extend(format!("\"{key}\":").bytes());
        if depth > 2 {
            out.extend(pick(rng, &["1", "\"a\"", "true", "[]", "7"]).bytes());
        } else {
            random_member(rng, key, depth, out);
        }
    }
    out.push(b'}');
}

fn random_list(rng: &mut Rng, depth: usize, out: &mut Vec<u8>) {
    out.push(b'[');
    for i in 0..rng.below(4) {
        if i > 0 {
            out.push(b',');
        }
        match rng.below(6) {
            0 => out.extend(pick(rng, &["1", "null", "[]", "{}"]).bytes()),
            1 => random_string(rng, 100, out),
            _ => random_object(rng, depth, out),
        }
    }
    out.push(b']');
}

pub fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut seeds: Vec<Vec<u8>> = [
        &b""[..],
        b"[]",
        b"{}",
        b"[{}]",
        b"[{},5,{}]",
        b"{\"server\":{}}",
        b"{\"server\":[]}",
        b"{\"server\":{},\"players\":{\"a\":{}}}",
        b"[{\"modPackages\":[{\"modId\":\"\"},{\"modId\":5},{},{\"modId\":\"a\"}]}]",
        b"[{\"timeleft\":\"3\"}, {\"timeleft\":3}] x",
    ]
    .map(Into::into)
    .into();
    let mut rng = Rng::new(0xa25);
    for i in 0..30 {
        let mut text = Vec::new();
        match i % 3 {
            0 => random_list(&mut rng, 0, &mut text),
            1 => random_object(&mut rng, 0, &mut text),
            _ => {
                text.extend(b"{\"server\":");
                random_object(&mut rng, 1, &mut text);
                for key in ["players", "mods", "playerHistory", "recentSessions"] {
                    text.extend(format!(",\"{key}\":").bytes());
                    random_list(&mut rng, 1, &mut text);
                }
                text.push(b'}');
            }
        }
        seeds.push(text);
    }
    Ok(seeds)
}

fn describe_session(session: &Session, out: &mut Dump) {
    out.text("app", &session.app);
    out.text("address", &session.address);
    out.int("port", session.port);
    out.text("hostName", &session.host_name);
    out.text("mission", &session.mission);
    out.text("transport", &session.transport);
    out.int("actualVersion", session.actual_version);
    out.int("requiredVersion", session.required_version);
    out.text("versionTag", &session.version_tag);
    out.int("password", session.password);
    out.int("gameState", session.game_state);
    out.int("ping", session.ping);
    out.int("players", session.players);
    out.int("maxPlayers", session.max_players);
    out.int("timeLeft", session.time_left);
    out.int("stateElapsedSeconds", session.state_elapsed_seconds);
    out.text("mods", &session.mods);
    for (id, revision) in &session.mod_packages {
        out.text("package", id);
        out.int("revision", *revision);
    }
    out.int("equalModRequired", session.equal_mod_required);
}

fn describe_mod(entry: &Mod, out: &mut Dump) {
    out.text("id", &entry.id);
    out.text("app", &entry.app);
    out.int("actualVersion", entry.actual_version);
    out.text("versionTag", &entry.version_tag);
    out.int("compatible", entry.compatible);
    out.text("name", &entry.name);
    out.text("version", &entry.version);
    out.int("packageRevision", entry.package_revision);
    out.text("sha256", &entry.sha256);
    out.int("publishedUnixMs", entry.published_unix_ms);
    out.text("folderName", &entry.folder_name);
    out.text("description", &entry.description);
    entry.authors.iter().for_each(|author| out.text("author", author));
    out.text("homepageUrl", &entry.homepage_url);
    out.text("downloadUrl", &entry.download_url);
    out.int("sizeBytes", entry.size_bytes);
}

pub fn answers(_: &Path, data: &[u8], out: &mut Dump) {
    let sessions = answer::sessions(data);
    out.int("sessions", sessions.as_ref().map_or(-1, |list| list.len() as i64));
    sessions.iter().flatten().for_each(|session| describe_session(session, out));

    let mods = answer::mods(data);
    out.int("mods", mods.as_ref().map_or(-1, |list| list.len() as i64));
    mods.iter().flatten().for_each(|entry| describe_mod(entry, out));

    let entry = answer::mod_detail(data);
    out.int("mod", entry.is_some());
    match &entry {
        Some(entry) => describe_mod(entry, out),
        None => out.int("cleared", true),
    }

    let users = answer::mod_users(data);
    out.int("users", users.as_ref().map_or(-1, |list| list.len() as i64));
    for user in users.iter().flatten() {
        out.text("serverId", &user.server_id);
        out.text("hostName", &user.host_name);
        out.text("mission", &user.mission);
        out.int("players", user.players);
        out.int("maxPlayers", user.max_players);
        out.int("password", user.password);
    }

    let detail = answer::server_detail(data);
    out.int("detail", detail.is_some());
    let Some(detail) = detail else { return out.int("cleared", true) };
    describe_session(&detail.server, out);
    for player in &detail.players {
        out.text("player", &player.name);
        out.text("role", &player.role);
    }
    for reference in &detail.mods {
        out.text("id", &reference.id);
        out.text("name", &reference.name);
        out.int("known", reference.known);
        out.text("version", &reference.version);
        out.text("description", &reference.description);
        out.text("homepageUrl", &reference.homepage_url);
        out.text("downloadUrl", &reference.download_url);
    }
    for sample in &detail.player_history {
        out.int("observedUnixMs", sample.observed_unix_ms);
        out.int("players", sample.players);
    }
    for session in &detail.recent_sessions {
        out.text("mission", &session.mission);
        out.text("label", &session.label);
        out.int("playedMinutes", session.played_minutes);
        out.int("peakPlayers", session.peak_players);
        out.int("endedUnixMs", session.ended_unix_ms);
    }
}
