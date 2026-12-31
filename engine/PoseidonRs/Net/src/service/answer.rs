//! What the master server answers.
//!
//! A value that is missing or of another type gets a default. What should be an object and is
//! not is left out of its list.

use super::json::{self, Value};

/// `MasterServerServiceSession`: a game server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub app: Vec<u8>,
    pub address: Vec<u8>,
    pub port: i32,
    pub host_name: Vec<u8>,
    pub mission: Vec<u8>,
    pub transport: Vec<u8>,
    pub actual_version: i32,
    pub required_version: i32,
    pub version_tag: Vec<u8>,
    pub password: bool,
    pub game_state: i32,
    pub ping: i32,
    pub players: i32,
    pub max_players: i32,
    /// Minutes, 15 if unknown.
    pub time_left: i32,
    pub state_elapsed_seconds: i32,
    pub mods: Vec<u8>,
    /// Id and revision.
    pub mod_packages: Vec<(Vec<u8>, i64)>,
    pub equal_mod_required: bool,
}

/// `MasterServerServiceModCatalogEntry`: a modification that can be downloaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mod {
    pub id: Vec<u8>,
    pub app: Vec<u8>,
    pub actual_version: i32,
    pub version_tag: Vec<u8>,
    pub compatible: bool,
    pub name: Vec<u8>,
    pub version: Vec<u8>,
    pub package_revision: i64,
    pub sha256: Vec<u8>,
    pub published_unix_ms: i64,
    pub folder_name: Vec<u8>,
    pub description: Vec<u8>,
    pub authors: Vec<Vec<u8>>,
    pub homepage_url: Vec<u8>,
    pub download_url: Vec<u8>,
    pub size_bytes: i64,
}

/// `MasterServerServiceServerDetail`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerDetail {
    pub server: Session,
    pub players: Vec<Player>,
    pub mods: Vec<ModReference>,
    pub player_history: Vec<PopulationSample>,
    pub recent_sessions: Vec<RecentSession>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    pub name: Vec<u8>,
    pub role: Vec<u8>,
}

/// A modification that a game server uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModReference {
    pub id: Vec<u8>,
    pub name: Vec<u8>,
    pub known: bool,
    pub version: Vec<u8>,
    pub description: Vec<u8>,
    pub homepage_url: Vec<u8>,
    pub download_url: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PopulationSample {
    pub observed_unix_ms: i64,
    pub players: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentSession {
    pub mission: Vec<u8>,
    pub label: Vec<u8>,
    pub played_minutes: i32,
    pub peak_players: i32,
    pub ended_unix_ms: i64,
}

/// `MasterServerServiceModUsageServer`: a game server that uses a modification.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModUser {
    pub server_id: Vec<u8>,
    pub host_name: Vec<u8>,
    pub mission: Vec<u8>,
    pub players: i32,
    pub max_players: i32,
    pub password: bool,
}

/// `SanitizeMasterServerServiceError`: the start of an answer, as one line for the log.
pub fn for_log(text: &[u8], limit: usize) -> Vec<u8> {
    let start = text.iter().take(limit);
    start.map(|&byte| if byte < b' ' || byte == 0x7f { b' ' } else { byte }).collect()
}

/// `ParseMasterServerServiceListResponse`. `None` if the text is no list.
pub fn sessions(text: &[u8]) -> Option<Vec<Session>> {
    list(text, session)
}

/// `ParseMasterServerServiceModListResponse`
pub fn mods(text: &[u8]) -> Option<Vec<Mod>> {
    list(text, mod_entry)
}

/// `ParseMasterServerServiceModDetailResponse`
pub fn mod_detail(text: &[u8]) -> Option<Mod> {
    Object::new(&json::parse(text)?).map(mod_entry)
}

/// `ParseMasterServerServiceModUsageResponse`
pub fn mod_users(text: &[u8]) -> Option<Vec<ModUser>> {
    list(text, mod_user)
}

/// `ParseMasterServerServiceServerDetailResponse`. `None` without an object `server`.
pub fn server_detail(text: &[u8]) -> Option<ServerDetail> {
    let root = json::parse(text)?;
    let server = session(Object::new(root.get("server")?)?);
    Some(ServerDetail {
        server,
        players: objects(root.get("players"), |object| Player {
            name: object.text("name"),
            role: object.text("role"),
        }),
        mods: objects(root.get("mods"), |object| ModReference {
            id: object.text("modId"),
            name: object.text("name"),
            known: object.flag("known"),
            version: object.text("version"),
            description: object.text("description"),
            homepage_url: object.text("homepageUrl"),
            download_url: object.text("downloadUrl"),
        }),
        player_history: objects(root.get("playerHistory"), |object| PopulationSample {
            observed_unix_ms: object.int64("observedUnixMs", 0),
            players: object.int("players"),
        }),
        recent_sessions: objects(root.get("recentSessions"), |object| RecentSession {
            mission: object.text("mission"),
            label: object.text("label"),
            played_minutes: object.int("playedMinutes"),
            peak_players: object.int("peakPlayers"),
            ended_unix_ms: object.int64("endedUnixMs", 0),
        }),
    })
}

fn session(object: Object) -> Session {
    let packages = objects(object.0.get("modPackages"), package);
    Session {
        app: object.text("app"),
        address: object.text("address"),
        port: object.int("hostport"),
        host_name: object.text("hostname"),
        mission: object.text("gametype"),
        transport: object.text("impl"),
        actual_version: object.int("actver"),
        required_version: object.int("reqver"),
        version_tag: object.text("vertag"),
        password: object.flag("password"),
        game_state: object.int("state"),
        ping: object.int("ping"),
        players: object.int("numplayers"),
        max_players: object.int("maxplayers"),
        time_left: object.0.get("timeleft").and_then(Value::int).unwrap_or(15),
        state_elapsed_seconds: object.int("stateElapsedSeconds"),
        mods: object.text("mod"),
        mod_packages: packages.into_iter().filter(|(id, _)| !id.is_empty()).collect(),
        equal_mod_required: object.flag("equalModRequired"),
    }
}

fn package(object: Object) -> (Vec<u8>, i64) {
    (object.text("modId"), object.int64("packageRevision", 1))
}

fn mod_entry(object: Object) -> Mod {
    let authors = object.0.get("authors").and_then(Value::array).unwrap_or_default();
    Mod {
        id: object.text("modId"),
        app: object.text("app"),
        actual_version: object.int("actver"),
        version_tag: object.text("vertag"),
        compatible: object.flag("compatible"),
        name: object.text("name"),
        version: object.text("version"),
        package_revision: object.int64("packageRevision", 1),
        sha256: object.text("sha256"),
        published_unix_ms: object.int64("publishedUnixMs", 0),
        folder_name: object.text("folderName"),
        description: object.text("description"),
        authors: authors.iter().filter_map(Value::string).map(Into::into).collect(),
        homepage_url: object.text("homepageUrl"),
        download_url: object.text("downloadUrl"),
        size_bytes: object.int64("sizeBytes", 0),
    }
}

fn mod_user(object: Object) -> ModUser {
    ModUser {
        server_id: object.text("serverId"),
        host_name: object.text("hostname"),
        mission: object.text("gametype"),
        players: object.int("players"),
        max_players: object.int("maxPlayers"),
        password: object.flag("password"),
    }
}

fn list<T>(text: &[u8], read: impl FnMut(Object) -> T) -> Option<Vec<T>> {
    let root = json::parse(text)?;
    root.array()?;
    Some(objects(Some(&root), read))
}

/// The objects in an array. Nothing if it is no array.
fn objects<T>(array: Option<&Value>, read: impl FnMut(Object) -> T) -> Vec<T> {
    let items = array.and_then(Value::array).unwrap_or_default();
    items.iter().filter_map(Object::new).map(read).collect()
}

#[derive(Clone, Copy)]
struct Object<'a>(&'a Value);

impl<'a> Object<'a> {
    fn new(value: &'a Value) -> Option<Self> {
        matches!(value, Value::Object(_)).then_some(Self(value))
    }

    fn text(self, key: &str) -> Vec<u8> {
        self.0.get(key).and_then(Value::string).unwrap_or_default().to_vec()
    }

    fn int(self, key: &str) -> i32 {
        self.0.get(key).and_then(Value::int).unwrap_or(0)
    }

    fn int64(self, key: &str, default: i64) -> i64 {
        self.0.get(key).and_then(Value::int64).unwrap_or(default)
    }

    fn flag(self, key: &str) -> bool {
        self.0.get(key).and_then(Value::bool).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_list() {
        let text = br#"[{"address":"10.0.0.5","hostport":2302,"hostname":"Tagged Server",
            "gametype":"coop","app":"CWR","actver":196,"reqver":196,"vertag":"rc1","state":14,
            "numplayers":1,"maxplayers":8,"password":true,"mod":"cwr","equalModRequired":false,
            "impl":"papa-bear","modPackages":[{"modId":"a","packageRevision":4},{"modId":""},
            {"modId":"b"},5]}, 7, {"hostport":"2302","password":1,"timeleft":3}]"#;
        let first = Session {
            app: b"CWR".to_vec(),
            address: b"10.0.0.5".to_vec(),
            port: 2302,
            host_name: b"Tagged Server".to_vec(),
            mission: b"coop".to_vec(),
            transport: b"papa-bear".to_vec(),
            actual_version: 196,
            required_version: 196,
            version_tag: b"rc1".to_vec(),
            password: true,
            game_state: 14,
            players: 1,
            max_players: 8,
            time_left: 15,
            mods: b"cwr".to_vec(),
            mod_packages: vec![(b"a".to_vec(), 4), (b"b".to_vec(), 1)],
            ..Default::default()
        };
        let second = Session { time_left: 3, ..Default::default() };
        assert_eq!(sessions(text), Some(vec![first, second]));
        assert_eq!(sessions(b"{}"), None);
        assert_eq!(sessions(b"[] x"), Some(vec![]));
        assert_eq!(sessions(b"[]"), Some(vec![]));
    }

    #[test]
    fn mod_catalog() {
        let text = br#"{"modId":"effects-pack","app":"CWR","actver":305,"vertag":"dev",
            "compatible":true,"name":"Effects Pack","version":"1.0","packageRevision":4,
            "sha256":"abcd","publishedUnixMs":1234567890123,"description":"fx",
            "authors":["author",1,"other"],"sizeBytes":42}"#;
        let entry = mod_detail(text).unwrap();
        assert_eq!((entry.actual_version, entry.compatible), (305, true));
        assert_eq!((entry.package_revision, entry.published_unix_ms), (4, 1_234_567_890_123));
        assert_eq!(entry.authors, [b"author".to_vec(), b"other".to_vec()]);
        let legacy = mod_detail(br#"{"modId":"legacy"}"#).unwrap();
        assert_eq!((legacy.package_revision, legacy.size_bytes), (1, 0));
        assert_eq!(mods(br#"[{"modId":"legacy"},null]"#), Some(vec![legacy]));
        assert_eq!(mod_detail(b"[]"), None);
    }

    #[test]
    fn details() {
        let text = br#"{"server":{"address":"a"},"players":[{"name":"n","role":"r"},{}],
            "mods":{},"playerHistory":[{"observedUnixMs":5,"players":2}],"recentSessions":[{}]}"#;
        let detail = server_detail(text).unwrap();
        assert_eq!(detail.players.len(), 2);
        assert!(detail.mods.is_empty());
        assert_eq!(detail.player_history, [PopulationSample { observed_unix_ms: 5, players: 2 }]);
        assert_eq!(detail.recent_sessions, [RecentSession::default()]);
        assert_eq!(server_detail(br#"{"server":[]}"#), None);
        assert_eq!(server_detail(b"{}"), None);
    }

    #[test]
    fn errors() {
        assert_eq!(for_log(b"no\r\nway\0\x7f\xff", 512), b"no  way  \xff");
        assert_eq!(for_log(&[b'x'; 600], 512).len(), 512);
    }

    #[test]
    fn users_of_a_mod() {
        let users = mod_users(br#"[{"serverId":"s","players":3,"maxPlayers":-1}]"#).unwrap();
        let want =
            ModUser { server_id: b"s".to_vec(), players: 3, max_players: -1, ..Default::default() };
        assert_eq!(users, [want]);
    }
}
