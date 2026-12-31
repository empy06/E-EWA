//! The registration of a game server, its token, and the list of servers in the menu.
//!
//! What C++ keeps, such as the requests and the thread, is done here in the same order. The
//! network, the clock and the user's folder are played by the script.

use std::fs;
use std::path::{Path, PathBuf};

use poseidon_core::path::to_bytes;
use poseidon_net::service::address::server_id;
use poseidon_net::service::answer::{self, Session};
use poseidon_net::service::browser::{Browser, Finished};
use poseidon_net::service::publisher::Publisher;
use poseidon_net::service::request::{
    list_url, mod_list_url, page_url, resource_url, App, Filter, Page, Registration,
};
use poseidon_net::service::token;

use super::request::app;
use super::script::Script;
use crate::dump::Dump;

const HOSTS: [&str; 3] = ["https://m", "", "m/"];
const BODIES: [&str; 11] = [
    "",
    "{}",
    "{\"token\":\"first\"}",
    "{\"token\":\"second \"}",
    "{\"token\":\"two\\nlines\"}",
    "{\"token\":\"\"}",
    "{\"token\":5}",
    "[\"token\"]",
    "<html>",
    "[{\"address\":\"1.2.3.4\",\"hostport\":2302}]",
    "[{\"address\":\"a\"},{\"address\":\"b\"},7]",
];
const TOKEN_FILES: [&str; 6] = ["", "saved", "saved \r\n", "one\ntwo", " \n", "  a b  "];

struct Request<'a> {
    method: &'a str,
    url: &'a [u8],
    role: &'a [u8],
    token: &'a [u8],
    body: &'a [u8],
}

struct World<'a> {
    app: App<'static>,
    connects: bool,
    status: i32,
    body: &'static str,
    download: Option<&'static str>,
    now: u64,
    out: &'a mut Dump,
}

impl World<'_> {
    fn send(&mut self, request: &Request) -> Option<&'static str> {
        self.out.text("method", request.method.as_bytes());
        self.out.text("url", request.url);
        self.out.text("agent", &self.app.user_agent(request.role));
        self.out.text("token", request.token);
        self.out.text("body", request.body);
        (self.connects && (200..300).contains(&self.status)).then_some(self.body)
    }

    fn read(&mut self, url: &[u8]) -> Option<&'static str> {
        if url.is_empty() {
            return None;
        }
        let request = Request { method: "GET", url, role: b"client", token: b"", body: b"" };
        self.send(&request).or_else(|| {
            self.out.text("download", url);
            self.download
        })
    }
}

#[derive(Default)]
struct Server {
    host: &'static str,
    started: bool,
    publisher: Publisher,
}

#[derive(Default)]
struct Token {
    path: Vec<u8>,
    value: Vec<u8>,
}

struct Game {
    known: bool,
    id: &'static str,
    address: &'static str,
    port: i32,
}

impl Game {
    fn publish(&self, server: &mut Server, token: &mut Token, world: &mut World) -> bool {
        if !server.started || !self.known {
            return false;
        }
        let id = match self.id {
            "" => server_id(self.address.as_bytes(), self.port),
            id => id.into(),
        };
        if id.is_empty() {
            return false;
        }
        let registration = Registration {
            server_id: &id,
            address: self.address.as_bytes(),
            port: self.port,
            ..Default::default()
        };
        let (path, role): (&[u8], &[u8]) = if server.publisher.is_registered() {
            (b"/v1/servers/heartbeat", b"server-heartbeat")
        } else {
            (b"/v1/servers/register", b"server")
        };
        let url = resource_url(server.host.as_bytes(), path);
        let answer = if url.is_empty() {
            None
        } else {
            world.send(&Request {
                method: "POST",
                url: &url,
                role,
                token: &token.value,
                body: &registration.to_json(world.app.name),
            })
        };
        if let Some(issued) = answer.and_then(|answer| token::issued(answer.as_bytes())) {
            token::store(&token.path, &issued);
            token.value = issued;
        }
        server.publisher.sent(&id, answer.is_some(), world.now);
        answer.is_some()
    }
}

fn stop(server: &mut Server, token: &Token, world: &mut World) {
    if server.publisher.is_registered() {
        let url = page_url(server.host.as_bytes(), Page::Server, server.publisher.published());
        if !url.is_empty() {
            let request = Request {
                method: "DELETE",
                url: &url,
                role: b"server",
                token: &token.value,
                body: b"",
            };
            world.send(&request);
        }
    }
    *server = Server::default();
}

/// The menu's list with the thread that fetches it.
#[derive(Default)]
struct Menu {
    browser: Browser,
    sessions: Vec<Session>,
    /// What the thread asks for, until it has done so.
    fetching: Option<Vec<u8>>,
    fetched: Option<Vec<Session>>,
}

impl Menu {
    fn finish_fetch(&mut self, world: &mut World) {
        let Some(url) = self.fetching.take() else { return };
        let answer = world.read(&url);
        let sessions = answer.and_then(|answer| answer::sessions(answer.as_bytes()));
        self.fetched = Some(sessions.unwrap_or_default());
    }

    fn think(&mut self) {
        match self.browser.think(self.fetched.is_some()) {
            None => {}
            Some(Finished::Show) => self.sessions = self.fetched.take().unwrap_or_default(),
            Some(Finished::Discard) => {
                self.fetched = None;
                self.sessions.clear();
            }
        }
    }
}

fn dump_files(root: &Path, out: &mut Dump) {
    fn collect(folder: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(&path, paths);
            }
            paths.push(path);
        }
    }
    let mut paths = Vec::new();
    collect(root, &mut paths);
    paths.sort_by_key(|path| to_bytes(path));
    for path in paths {
        out.text("file", &to_bytes(path.strip_prefix(root).unwrap()));
        if path.is_file() {
            out.text("holds", &fs::read(path).unwrap());
        }
    }
}

pub fn master(input: &Path, data: &[u8], out: &mut Dump) {
    let mut root = input.as_os_str().to_owned();
    root.push(".rust.d");
    let root = PathBuf::from(root);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("user")).unwrap();

    let mut world = World {
        app: app(b"dev"),
        connects: true,
        status: 200,
        body: "",
        download: None,
        now: 0,
        out,
    };
    let mut server = Server::default();
    let mut token = Token::default();
    let mut game = Game { known: true, id: "", address: "10.0.0.5", port: 2302 };
    let mut menu = Menu::default();

    let mut script = Script(data);
    while !script.done() {
        let step = script.below(18);
        world.out.int("step", step);
        match step {
            0 => {
                let folder = ["/user", "/user/", "/user/a\\", "/missing"][script.below(4) as usize];
                let host = HOSTS[script.below(3) as usize];
                let folder = [&to_bytes(&root), folder.as_bytes()].concat();
                token.path = token::path(&folder, script.below(3));
                token.value = token::load(&token.path);
                server = Server { host, started: true, publisher: Publisher::default() };
                let ok = game.publish(&mut server, &mut token, &mut world);
                world.out.int("ok", ok);
            }
            1 => stop(&mut server, &token, &mut world),
            2..=4 => {
                if server.publisher.is_due(world.now) {
                    game.publish(&mut server, &mut token, &mut world);
                }
            }
            5 => {
                game.publish(&mut server, &mut token, &mut world);
            }
            6 | 7 => {
                world.now +=
                    [1, 4999, 5000, 5001, 29999, 30000, 30001, 100][script.below(8) as usize];
            }
            8 | 9 => {
                world.connects = script.below(5) != 0;
                world.status = [200, 200, 200, 299, 300, 404, 500, 199][script.below(8) as usize];
                world.body = BODIES[script.below(11) as usize];
                world.download =
                    if script.flag() { Some(BODIES[script.below(11) as usize]) } else { None };
            }
            10 => {
                game.known = script.below(5) != 0;
                game.id = ["", "own:1", "own/2"][script.below(3) as usize];
                game.address = ["10.0.0.5", "", "[::1]"][script.below(3) as usize];
                game.port = [2302, 0, -1][script.below(3) as usize];
            }
            11 => {
                let path = root.join(format!("user/papabear_token_{}", script.below(3)));
                let _ = fs::remove_dir_all(&path);
                let _ = fs::remove_file(&path);
                match script.below(8) as usize {
                    kind @ 0..=5 => fs::write(path, TOKEN_FILES[kind]).unwrap(),
                    6 => {
                        fs::create_dir(&path).unwrap();
                        fs::write(path.join("full"), "x").unwrap();
                    }
                    _ => {}
                }
            }
            12 => {
                let filter = Filter {
                    server_name: [&b""[..], b"a b"][script.below(2) as usize],
                    mission_name: b"",
                    min_players: script.below(2),
                    max_players: 0,
                    include_full_servers: true,
                };
                if menu.browser.update() {
                    menu.finish_fetch(&mut world);
                    menu.fetched = None;
                    menu.fetching = Some(list_url(&world.app, HOSTS[0].as_bytes(), &filter));
                }
            }
            13 => menu.finish_fetch(&mut world),
            14 => menu.think(),
            15 => menu.browser.halt(),
            16 => {
                menu.browser.clear();
                menu.sessions.clear();
            }
            _ => {
                let host = HOSTS[script.below(3) as usize].as_bytes();
                let list = |out: &mut Dump, name: &str, count: Option<usize>| {
                    out.int(name, count.is_some());
                    out.int("count", count.unwrap_or(0) as i64);
                };
                match script.below(5) {
                    0 => {
                        let answer = world.read(&page_url(host, Page::Server, b"a:1"));
                        let detail = answer.and_then(|text| answer::server_detail(text.as_bytes()));
                        world.out.int("server", detail.is_some());
                    }
                    1 => {
                        let answer = world.read(&mod_list_url(&world.app, host, b"words"));
                        let mods = answer.and_then(|text| answer::mods(text.as_bytes()));
                        list(world.out, "mods", mods.map(|mods| mods.len()));
                    }
                    2 => {
                        let answer = world.read(&page_url(host, Page::Mod, b"id"));
                        let detail = answer.and_then(|text| answer::mod_detail(text.as_bytes()));
                        world.out.int("mod", detail.is_some());
                    }
                    3 => {
                        let answer = world.read(&page_url(host, Page::ModVersions, b"id"));
                        let mods = answer.and_then(|text| answer::mods(text.as_bytes()));
                        list(world.out, "versions", mods.map(|mods| mods.len()));
                    }
                    _ => {
                        let answer = world.read(&page_url(host, Page::ModServers, b"id"));
                        let users = answer.and_then(|text| answer::mod_users(text.as_bytes()));
                        list(world.out, "users", users.map(|users| users.len()));
                    }
                }
            }
        }
        world.out.int("state", menu.browser.state() as i32);
        world.out.int("count", menu.sessions.len() as i64);
        menu.sessions.iter().for_each(|session| world.out.text("address", &session.address));
        dump_files(&root, world.out);
    }
    menu.finish_fetch(&mut world);
    stop(&mut server, &token, &mut world);
    fs::remove_dir_all(&root).unwrap();
}
