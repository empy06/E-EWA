//! What is sent to the master server, and small texts.

use std::path::Path;

use poseidon_core::text::until_nul;
use poseidon_net::service::address;
use poseidon_net::service::answer::for_log;
use poseidon_net::service::request::{
    list_url, mod_list_url, page_url, resource_url, App, Filter, Page, Registration,
};

use super::script::Script;
use crate::dump::Dump;

/// This build, but for its tag.
pub fn app(tag: &[u8]) -> App<'_> {
    let header = include_str!("../../../../../Poseidon/Foundation/Platform/VersionNo.h");
    let number = |name: &str| -> i32 {
        let line = header.lines().find_map(|line| line.strip_prefix(&format!("#define {name} ")));
        line.expect("in the header").trim().parse().expect("a number")
    };
    let version = number("APP_VERSION_MAJOR") * 100 + number("APP_VERSION_MINOR");
    App { name: b"CWR", version, tag }
}

pub fn request(_: &Path, data: &[u8], out: &mut Dump) {
    let mut script = Script(data);
    let mut tag = b"dev".to_vec();
    while !script.done() {
        let app = app(&tag);
        let step = script.below(12);
        out.int("step", step);
        match step {
            0 => {
                let url = script.text();
                let (address, port) = address::split(&url);
                out.int("usable", address::is_usable(address, port));
                out.text("address", address);
                out.int("port", port);
            }
            1 => {
                let address = script.text();
                out.text("id", &address::server_id(&address, script.int()));
            }
            2 => tag = until_nul(&script.text()).to_vec(),
            3 => out.text("agent", &app.user_agent(&script.text())),
            4 => {
                let host = script.text();
                out.text("url", &resource_url(&host, &script.text()));
            }
            5 => {
                let (host, id) = (script.text(), script.text());
                for page in
                    [Page::Server, Page::Server, Page::Mod, Page::ModVersions, Page::ModServers]
                {
                    out.text("page", &page_url(&host, page, &id));
                }
            }
            6 | 7 => {
                let (host, server_name, mission_name) =
                    (script.text(), script.text(), script.text());
                let filter = Filter {
                    server_name: &server_name,
                    mission_name: &mission_name,
                    min_players: script.int(),
                    max_players: script.int(),
                    include_full_servers: script.flag(),
                };
                out.text("list", &list_url(&app, &host, &filter));
            }
            8 => {
                let host = script.text();
                out.text("mods", &mod_list_url(&app, &host, &script.text()));
            }
            9 => {
                let texts: Vec<_> = (0..14).map(|_| script.text()).collect();
                let packages: Vec<_> =
                    (0..script.below(4)).map(|_| (script.text(), script.long())).collect();
                let ints: Vec<_> = (0..11).map(|_| script.int()).collect();
                let flags: Vec<_> = (0..7).map(|_| script.flag()).collect();
                let registration = Registration {
                    app: &texts[0],
                    server_id: &texts[1],
                    address: &texts[2],
                    host_name: &texts[3],
                    mission: &texts[4],
                    transport: &texts[5],
                    version_tag: &texts[6],
                    mods: &texts[7],
                    platform: &texts[8],
                    island: &texts[9],
                    description: &texts[10],
                    param1: &texts[11],
                    param2: &texts[12],
                    required_addons: &texts[13],
                    mod_packages: packages
                        .iter()
                        .map(|(id, revision)| (&id[..], *revision))
                        .collect(),
                    port: ints[0],
                    actual_version: ints[1],
                    required_version: ints[2],
                    game_state: ints[3],
                    players: ints[4],
                    max_players: ints[5],
                    time_left: ints[6],
                    state_elapsed_seconds: ints[7],
                    difficulty: ints[8],
                    respawn: ints[9],
                    respawn_delay: ints[10],
                    password: flags[0],
                    equal_mod_required: flags[1],
                    cadet_mode: flags[2],
                    join_in_progress: flags[3],
                    disabled_ai: flags[4],
                    locked: flags[5],
                    dedicated: flags[6],
                };
                out.text("json", &registration.to_json(app.name));
            }
            10 => {
                let text = script.text();
                out.text("error", &for_log(&text, 512));
                out.text("error", &for_log(&text, script.below(20) as usize));
            }
            _ => out.text("attribution", &address::attribution(&script.text())),
        }
    }
}
