//! What is asked of the master server: URLs, and the description of a game server as JSON.

use poseidon_core::text::until_nul;

use super::json::Value;

/// This build.
#[derive(Clone, Copy, Debug)]
pub struct App<'a> {
    /// `APP_NAME_SHORT`
    pub name: &'a [u8],
    /// `APP_VERSION_NUM`
    pub version: i32,
    /// `GetVersionTag()`
    pub tag: &'a [u8],
}

impl App<'_> {
    /// `BuildMasterServerServiceUserAgent`. Without a role, the tag is left out as well.
    pub fn user_agent(&self, role: &[u8]) -> Vec<u8> {
        let role = until_nul(role);
        let mut agent = [self.name, format!("/{}", self.version).as_bytes()].concat();
        if !role.is_empty() {
            agent.extend([b" (tag=", until_nul(self.tag), b"; role=", role, b")"].concat());
        }
        agent
    }
}

/// `MasterServerBrowserFilter`. An empty name or a limit of 0 filters nothing.
#[derive(Clone, Copy, Debug)]
pub struct Filter<'a> {
    pub server_name: &'a [u8],
    pub mission_name: &'a [u8],
    pub min_players: i32,
    pub max_players: i32,
    pub include_full_servers: bool,
}

/// `BuildMasterServerServiceResourceUrl`: `path` on the master server, by HTTPS unless `host`
/// says otherwise. Empty without a host.
pub fn resource_url(host: &[u8], path: &[u8]) -> Vec<u8> {
    let host = until_nul(host);
    if host.is_empty() {
        return Vec::new();
    }
    let has_scheme = host.windows(3).any(|part| part == b"://");
    let scheme: &[u8] = if has_scheme { b"" } else { b"https://" };
    // Only one slash. A host that is just that becomes "https://".
    let host = host.strip_suffix(b"/").unwrap_or(host);
    [scheme, host, until_nul(path)].concat()
}

/// A page of the master server about one server or modification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Also for taking the server off the list.
    Server,
    Mod,
    ModVersions,
    ModServers,
}

/// `BuildMasterServerService{ServerDetail,Unregister,ModDetail,ModVersions,ModServers}Url`
pub fn page_url(host: &[u8], page: Page, id: &[u8]) -> Vec<u8> {
    let (folder, rest): (&[u8], &[u8]) = match page {
        Page::Server => (b"/v1/servers/", b""),
        Page::Mod => (b"/v1/mods/", b""),
        Page::ModVersions => (b"/v1/mods/", b"/versions"),
        Page::ModServers => (b"/v1/mods/", b"/servers"),
    };
    let mut url = resource_url(host, folder);
    if !url.is_empty() {
        percent_encode(id, &mut url);
        url.extend(rest);
    }
    url
}

/// `BuildMasterServerServiceListUrl`: the servers that pass the filter.
pub fn list_url(app: &App, host: &[u8], filter: &Filter) -> Vec<u8> {
    let mut url = resource_url(host, b"/v1/servers");
    if url.is_empty() {
        return url;
    }
    let limit = |players: i32| if players > 0 { players.to_string() } else { String::new() };
    let full_servers: &[u8] = if filter.include_full_servers { b"" } else { b"false" };
    Query::new(&mut url)
        .text("app", app.name)
        // Hidden unless asked for, but the game shows them with a lock.
        .text("includePasswordedServers", b"true")
        .text("hostname", filter.server_name)
        .text("gametype", filter.mission_name)
        .text("minplayers", limit(filter.min_players).as_bytes())
        .text("maxplayers", limit(filter.max_players).as_bytes())
        .text("includeFullServers", full_servers);
    url
}

/// `BuildMasterServerServiceModListUrl`: modifications for this build, with these words.
pub fn mod_list_url(app: &App, host: &[u8], words: &[u8]) -> Vec<u8> {
    let mut url = resource_url(host, b"/v1/mods");
    if url.is_empty() {
        return url;
    }
    Query::new(&mut url)
        .text("app", app.name)
        .text("actver", app.version.to_string().as_bytes())
        .text("vertag", app.tag)
        .text("q", words);
    url
}

/// `AppendMasterServerServiceQueryParameter`: parameters without a value are left out.
struct Query<'a> {
    url: &'a mut Vec<u8>,
    separator: u8,
}

impl<'a> Query<'a> {
    fn new(url: &'a mut Vec<u8>) -> Self {
        Self { url, separator: b'?' }
    }

    fn text(mut self, key: &str, value: &[u8]) -> Self {
        if !until_nul(value).is_empty() {
            self.url.push(self.separator);
            self.separator = b'&';
            self.url.extend(key.bytes());
            self.url.push(b'=');
            percent_encode(value, self.url);
        }
        self
    }
}

/// `UrlEncodeMasterServerServiceValue`
fn percent_encode(value: &[u8], url: &mut Vec<u8>) {
    for &byte in until_nul(value) {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            url.push(byte);
        } else {
            url.extend(format!("%{byte:02X}").bytes());
        }
    }
}

/// `MasterServerServiceRegistration`: what the master server is told about a game server. The
/// names are those in the JSON, where they are not clear.
#[derive(Clone, Debug, Default)]
pub struct Registration<'a> {
    pub app: &'a [u8],
    pub server_id: &'a [u8],
    pub address: &'a [u8],
    pub port: i32,
    pub host_name: &'a [u8],
    /// `gametype`
    pub mission: &'a [u8],
    /// `impl`
    pub transport: &'a [u8],
    /// `actver`
    pub actual_version: i32,
    /// `reqver`
    pub required_version: i32,
    /// `vertag`
    pub version_tag: &'a [u8],
    pub password: bool,
    /// `state`
    pub game_state: i32,
    pub players: i32,
    pub max_players: i32,
    pub time_left: i32,
    pub state_elapsed_seconds: i32,
    /// `mod`
    pub mods: &'a [u8],
    /// Id and revision.
    pub mod_packages: Vec<(&'a [u8], i64)>,
    pub equal_mod_required: bool,
    pub platform: &'a [u8],
    /// `mapname`
    pub island: &'a [u8],
    pub cadet_mode: bool,
    /// A bit for every setting.
    pub difficulty: i32,
    /// `jip`
    pub join_in_progress: bool,
    pub disabled_ai: bool,
    pub respawn: i32,
    pub respawn_delay: i32,
    pub locked: bool,
    pub dedicated: bool,
    pub description: &'a [u8],
    pub param1: &'a [u8],
    pub param2: &'a [u8],
    pub required_addons: &'a [u8],
}

impl Registration<'_> {
    /// `BuildMasterServerServiceRegistrationJson`. `app` stands in for a missing [`Self::app`].
    pub fn to_json(&self, app: &[u8]) -> Vec<u8> {
        let app = if self.app.is_empty() { app } else { self.app };
        let packages = self.mod_packages.iter().map(|&(id, revision)| {
            // Numbers are doubles, so large ones are rounded.
            object(vec![("modId", text(id)), ("packageRevision", Value::Number(revision as f64))])
        });
        object(vec![
            ("app", text(app)),
            ("serverId", text(self.server_id)),
            ("address", text(self.address)),
            ("hostport", int(self.port)),
            ("hostname", text(self.host_name)),
            ("gametype", text(self.mission)),
            ("actver", int(self.actual_version)),
            ("reqver", int(self.required_version)),
            ("vertag", text(self.version_tag)),
            ("state", int(self.game_state)),
            ("timeleft", int(self.time_left)),
            ("stateElapsedSeconds", int(self.state_elapsed_seconds)),
            ("numplayers", int(self.players)),
            ("maxplayers", int(self.max_players)),
            ("password", Value::Bool(self.password)),
            ("mod", text(self.mods)),
            ("modPackages", Value::Array(packages.collect())),
            ("equalModRequired", Value::Bool(self.equal_mod_required)),
            ("impl", text(self.transport)),
            ("platform", text(self.platform)),
            ("mapname", text(self.island)),
            ("cadet", Value::Bool(self.cadet_mode)),
            ("difficulty", int(self.difficulty)),
            ("jip", Value::Bool(self.join_in_progress)),
            ("disabledAI", Value::Bool(self.disabled_ai)),
            ("respawn", int(self.respawn)),
            ("respawnDelay", int(self.respawn_delay)),
            ("locked", Value::Bool(self.locked)),
            ("dedicated", Value::Bool(self.dedicated)),
            ("description", text(self.description)),
            ("param1", text(self.param1)),
            ("param2", text(self.param2)),
            ("requiredAddons", text(self.required_addons)),
        ])
        .to_text()
    }
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(key, value)| (key.into(), value)).collect())
}

fn text(text: &[u8]) -> Value {
    Value::String(text.to_vec())
}

fn int(value: i32) -> Value {
    Value::Number(value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: App = App { name: b"CWR", version: 305, tag: b"rc 1" };
    const ALL: Filter = Filter {
        server_name: b"",
        mission_name: b"",
        min_players: 0,
        max_players: 0,
        include_full_servers: true,
    };

    #[track_caller]
    fn same(bytes: Vec<u8>, want: &str) {
        assert_eq!(String::from_utf8_lossy(&bytes), want);
    }

    #[test]
    fn hosts() {
        for (host, want) in [
            ("master.example", "https://master.example/x"),
            ("https://master.example/", "https://master.example/x"),
            ("http://master.example/a//", "http://master.example/a//x"),
            ("/", "https:///x"),
            ("", ""),
        ] {
            same(resource_url(host.as_bytes(), b"/x"), want);
        }
    }

    #[test]
    fn list_url_filters_by_app_only() {
        same(
            list_url(&APP, b"https://m", &ALL),
            "https://m/v1/servers?app=CWR&includePasswordedServers=true",
        );
        let filter = Filter {
            server_name: b"a b&\xe9~",
            mission_name: b"coop",
            min_players: 1,
            max_players: 8,
            include_full_servers: false,
        };
        same(
            list_url(&APP, b"m", &filter),
            "https://m/v1/servers?app=CWR&includePasswordedServers=true&hostname=a%20b%26%E9~\
             &gametype=coop&minplayers=1&maxplayers=8&includeFullServers=false",
        );
        let no_limits = Filter { min_players: -1, max_players: -5, ..ALL };
        assert_eq!(list_url(&APP, b"m", &no_limits), list_url(&APP, b"m", &ALL));
        same(list_url(&APP, b"", &filter), "");
    }

    #[test]
    fn mod_urls() {
        same(
            mod_list_url(&APP, b"https://m", b"effects"),
            "https://m/v1/mods?app=CWR&actver=305&vertag=rc%201&q=effects",
        );
        same(
            mod_list_url(&App { tag: b"", ..APP }, b"m", b""),
            "https://m/v1/mods?app=CWR&actver=305",
        );
        same(page_url(b"m", Page::ModVersions, b"a/b"), "https://m/v1/mods/a%2Fb/versions");
        same(page_url(b"m", Page::ModServers, b""), "https://m/v1/mods//servers");
        same(page_url(b"m", Page::Server, b"1.2.3.4:5"), "https://m/v1/servers/1.2.3.4%3A5");
        same(page_url(b"", Page::Mod, b"a"), "");
    }

    #[test]
    fn user_agent() {
        same(APP.user_agent(b""), "CWR/305");
        same(APP.user_agent(b"client"), "CWR/305 (tag=rc 1; role=client)");
    }

    #[test]
    fn registration() {
        let registration = Registration {
            address: b"10.0.0.5",
            port: 2302,
            version_tag: b"rc1",
            mods: b"effects-pack",
            mod_packages: vec![(b"effects-pack", 4), (b"\"", i64::MAX)],
            locked: true,
            ..Default::default()
        };
        same(
            registration.to_json(b"CWR"),
            "{\"app\":\"CWR\",\"serverId\":\"\",\"address\":\"10.0.0.5\",\"hostport\":2302,\
             \"hostname\":\"\",\"gametype\":\"\",\"actver\":0,\"reqver\":0,\"vertag\":\"rc1\",\
             \"state\":0,\"timeleft\":0,\"stateElapsedSeconds\":0,\"numplayers\":0,\
             \"maxplayers\":0,\"password\":false,\"mod\":\"effects-pack\",\"modPackages\":[\
             {\"modId\":\"effects-pack\",\"packageRevision\":4},\
             {\"modId\":\"\\\"\",\"packageRevision\":9.2233720368547758e+18}],\
             \"equalModRequired\":false,\"impl\":\"\",\"platform\":\"\",\"mapname\":\"\",\
             \"cadet\":false,\"difficulty\":0,\"jip\":false,\"disabledAI\":false,\"respawn\":0,\
             \"respawnDelay\":0,\"locked\":true,\"dedicated\":false,\"description\":\"\",\
             \"param1\":\"\",\"param2\":\"\",\"requiredAddons\":\"\"}",
        );
        let named = Registration { app: b"Other", ..Default::default() };
        assert!(named.to_json(b"CWR").starts_with(b"{\"app\":\"Other\""));
    }
}
