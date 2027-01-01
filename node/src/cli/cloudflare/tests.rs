//! Against a pretended Cloudflare and a pretended server.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::{Result, bail};
use serde_json::{Value, json};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;

const TOKEN_VALUE: &str = "cf-api-token-that-must-never-show-up";
const TUNNEL_TOKEN: &str = "secret-of-the-tunnel";
const BINARY: &[u8] = b"pretended cloudflared";
const NAME: &str = "validator.example.com";

/// How a request goes wrong.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    /// Refused, and nothing happens.
    Refused,
    /// It happens, but the answer is an error.
    Lost,
}

struct World {
    zones: Vec<(String, String)>,
    records: Vec<Value>,
    apps: Vec<Value>,
    tunnels: Vec<Value>,
    providers: Vec<Value>,
    zero_trust: bool,
    next: u32,
    /// "METHOD path?query" of every request.
    log: Vec<String>,
    bodies: Vec<String>,
    /// Which requests fail, counted from 0.
    fault_at: Option<(usize, Fault)>,
    /// All requests that start like this fail.
    fault_on: Option<(String, Fault)>,
}

impl World {
    fn new() -> Self {
        Self {
            zones: vec![("example.com".into(), "zone1".into())],
            records: Vec::new(),
            apps: Vec::new(),
            tunnels: Vec::new(),
            providers: vec![json!({"id": "cf-idp", "type": "cloudflare"})],
            zero_trust: true,
            next: 0,
            log: Vec::new(),
            bodies: Vec::new(),
            fault_at: None,
            fault_on: None,
        }
    }

    /// What exists, without what was there from the start.
    fn made(&self) -> Vec<String> {
        let pins = self.providers.iter().filter(|p| p["type"] == "onetimepin");
        let all = self.records.iter().chain(&self.apps).chain(&self.tunnels);
        all.chain(pins).map(Value::to_string).collect()
    }

    fn handle(&mut self, method: &str, target: &str, body: &str) -> (u16, Value) {
        let number = self.log.len();
        self.log.push(format!("{method} {target}"));
        self.bodies.push(body.to_owned());
        // Repeats the token, as a careless server might
        let message = format!("broken near {TOKEN_VALUE}");
        let refused = (
            500,
            json!({"success": false, "errors": [{"code": 1, "message": message}]}),
        );
        let line = format!("{method} {target}");
        let fault = match (&self.fault_at, &self.fault_on) {
            (Some((at, fault)), _) if *at == number => Some(*fault),
            (_, Some((start, fault))) if line.starts_with(start.as_str()) => Some(*fault),
            _ => None,
        };
        if fault == Some(Fault::Refused) {
            return refused;
        }
        let answer = self.apply(method, target, body);
        if fault == Some(Fault::Lost) {
            return refused;
        }
        answer
    }

    fn apply(&mut self, method: &str, target: &str, body: &str) -> (u16, Value) {
        let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let query: HashMap<&str, String> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k, v.replace("%20", " ")))
            .collect();
        let ok = |result: Value| {
            (
                200,
                json!({"success": true, "errors": [], "result": result}),
            )
        };
        let gone = (
            404,
            json!({"success": false, "errors": [{"code": 2, "message": "not found"}]}),
        );
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        self.next += 1;
        let id = format!("id{}", self.next);
        let remove = |list: &mut Vec<Value>, wanted: &str| {
            let before = list.len();
            list.retain(|item| item["id"] != wanted);
            list.len() != before
        };
        match (method, parts.as_slice()) {
            ("GET", ["zones"]) => {
                // Answers more than was asked for, so that the choice is not left to it
                let found = self.zones.iter();
                let found = found
                    .map(|(name, id)| json!({"id": id, "name": name, "account": {"id": "acc"}}));
                ok(found.collect())
            }
            ("GET", ["zones", _, "dns_records"]) => {
                let found = self
                    .records
                    .iter()
                    .filter(|r| r["name"] == query["name.exact"]);
                ok(found.cloned().collect())
            }
            ("POST", ["zones", _, "dns_records"]) => {
                let mut record = body;
                record["id"] = json!(id);
                self.records.push(record.clone());
                ok(record)
            }
            ("DELETE", ["zones", _, "dns_records", wanted]) => {
                if remove(&mut self.records, wanted) {
                    // As the real one, without "success"
                    (200, json!({"result": {"id": wanted}}))
                } else {
                    gone
                }
            }
            ("GET", ["accounts", _, "access", "organizations"]) => {
                if self.zero_trust {
                    ok(json!({"auth_domain": "myteam.cloudflareaccess.com"}))
                } else {
                    (
                        404,
                        json!({"success": false, "errors": [{"code": 9999, "message": "access.api.error.not_enabled"}]}),
                    )
                }
            }
            ("GET", ["accounts", _, "access", "identity_providers"]) => {
                ok(self.providers.clone().into())
            }
            ("POST", ["accounts", _, "access", "identity_providers"]) => {
                let mut provider = body;
                provider["id"] = json!(id);
                self.providers.push(provider.clone());
                ok(provider)
            }
            ("DELETE", ["accounts", _, "access", "identity_providers", wanted]) => {
                remove(&mut self.providers, wanted);
                ok(json!({"id": wanted}))
            }
            ("GET", ["accounts", _, "access", "apps"]) => {
                let found = self.apps.iter().filter(|a| a["domain"] == query["domain"]);
                ok(found.cloned().collect())
            }
            ("POST", ["accounts", _, "access", "apps"]) => {
                let mut app = body;
                app["id"] = json!(id);
                app["aud"] = json!(format!("aud-{id}"));
                self.apps.push(app.clone());
                ok(app)
            }
            ("PUT", ["accounts", _, "access", "apps", wanted]) => {
                let Some(app) = self.apps.iter_mut().find(|a| a["id"] == *wanted) else {
                    return gone;
                };
                let (id, aud) = (app["id"].clone(), app["aud"].clone());
                *app = body;
                (app["id"], app["aud"]) = (id, aud);
                ok(app.clone())
            }
            ("POST", ["accounts", _, "access", "apps", wanted, "revoke_tokens"]) => {
                if self.apps.iter().any(|a| a["id"] == *wanted) {
                    ok(Value::Null)
                } else {
                    gone
                }
            }
            ("DELETE", ["accounts", _, "access", "apps", wanted]) => {
                if remove(&mut self.apps, wanted) {
                    ok(json!({"id": wanted}))
                } else {
                    gone
                }
            }
            ("GET", ["accounts", _, "cfd_tunnel"]) => {
                let found = self.tunnels.iter().filter(|t| t["name"] == query["name"]);
                ok(found.cloned().collect())
            }
            ("POST", ["accounts", _, "cfd_tunnel"]) => {
                let mut tunnel = body;
                tunnel["id"] = json!(id);
                self.tunnels.push(tunnel.clone());
                ok(tunnel)
            }
            ("PUT", ["accounts", _, "cfd_tunnel", _, "configurations"]) => ok(body),
            ("GET", ["accounts", _, "cfd_tunnel", _, "token"]) => ok(json!(TUNNEL_TOKEN)),
            ("DELETE", ["accounts", _, "cfd_tunnel", _, "connections"]) => ok(Value::Null),
            ("DELETE", ["accounts", _, "cfd_tunnel", wanted]) => {
                remove(&mut self.tunnels, wanted);
                ok(json!({"id": wanted}))
            }
            _ => (
                400,
                json!({"success": false, "errors": [{"code": 3, "message": "no route"}]}),
            ),
        }
    }
}

/// A server of HTTP that is just enough for one client.
fn serve(world: Arc<Mutex<World>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).unwrap_or(0) == 0 {
                continue;
            }
            let mut length = 0;
            let mut authorized = false;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let Some((name, value)) = line.trim().split_once(':') else {
                    break;
                };
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap();
                }
                if name.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == format!("Bearer {TOKEN_VALUE}");
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let mut parts = first.split(' ');
            let (method, target) = (parts.next().unwrap(), parts.next().unwrap());
            let (status, answer) = if authorized {
                let body = String::from_utf8(body).unwrap();
                world.lock().unwrap().handle(method, target, &body)
            } else {
                (403, json!({"success": false}))
            };
            let answer = answer.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    format!("http://{address}")
}

/// What a pretended server does and shows.
#[derive(Default)]
struct Machine {
    output: Vec<String>,
    token: String,
    emails: String,
    calls: Vec<String>,
    enabled: bool,
    running: bool,
    /// The systemctl command that fails.
    broken: Option<&'static str>,
    download: Option<Vec<u8>>,
    never_connects: bool,
    /// How much the API had seen when the service was started.
    started_after: Option<usize>,
    world: Option<Arc<Mutex<World>>>,
}

impl System for Machine {
    fn say(&mut self, text: &str) {
        self.output.push(text.to_owned());
    }

    fn ask(&mut self, question: &str, secret: bool) -> Result<Zeroizing<String>> {
        self.output.push(question.to_owned());
        let answer = if secret { &self.token } else { &self.emails };
        Ok(Zeroizing::new(answer.clone()))
    }

    fn check(&mut self) -> Result<()> {
        Ok(())
    }

    fn systemctl(&mut self, arguments: &[&str]) -> Result<()> {
        let call = arguments.join(" ");
        self.calls.push(call.clone());
        if self.broken.is_some_and(|broken| call.starts_with(broken)) {
            bail!("systemctl {call} failed");
        }
        if call.ends_with(SERVICE) {
            match arguments[0] {
                "enable" => self.enabled = true,
                "restart" => {
                    self.running = true;
                    self.started_after = self.world.as_ref().map(|w| w.lock().unwrap().log.len());
                }
                "disable" => (self.enabled, self.running) = (false, false),
                "is-enabled" if !self.enabled => bail!("disabled"),
                _ => {}
            }
        }
        Ok(())
    }

    fn download(&mut self, url: &str) -> Result<Vec<u8>> {
        self.calls.push(format!("download {url}"));
        match &self.download {
            Some(bytes) => Ok(bytes.clone()),
            None => bail!("no network"),
        }
    }

    fn tunnel_connected(&mut self) -> bool {
        self.running && !self.never_connects
    }

    fn wait(&mut self) {}
}

struct Lab {
    folder: TempDir,
    world: Arc<Mutex<World>>,
    api: String,
    machine: Machine,
}

impl Lab {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        for name in ["data", "etc", "units"] {
            fs::create_dir(folder.path().join(name)).unwrap();
        }
        let world = Arc::new(Mutex::new(World::new()));
        let api = serve(world.clone());
        let machine = Machine {
            token: TOKEN_VALUE.into(),
            emails: "Owner@Example.org".into(),
            download: Some(BINARY.to_vec()),
            world: Some(world.clone()),
            ..Machine::default()
        };
        Self {
            folder,
            world,
            api,
            machine,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn setup(&mut self) -> Setup<'_> {
        let paths = Paths {
            etc: self.path("etc"),
            lib: self.path("lib"),
            units: self.path("units"),
        };
        Setup {
            paths,
            api: self.api.clone(),
            release: Release {
                url: "https://example.invalid/cloudflared".into(),
                sha256: Box::leak(sha256(BINARY).into_boxed_str()),
            },
            system: &mut self.machine,
        }
    }

    fn connect(&mut self, name: &str) -> Result<()> {
        let data = self.path("data");
        self.setup().connect(name, &data)
    }

    fn disconnect(&mut self, local_only: bool) -> Result<()> {
        self.setup().disconnect(None, local_only)
    }

    fn files(&self) -> Vec<String> {
        let mut found = Vec::new();
        for folder in ["data", "etc", "units", "lib"] {
            for entry in fs::read_dir(self.path(folder)).into_iter().flatten() {
                found.push(format!(
                    "{folder}/{}",
                    entry.unwrap().file_name().to_str().unwrap()
                ));
            }
        }
        found.sort();
        found
    }

    fn assert_nothing_left(&self, context: &str) {
        let world = self.world.lock().unwrap();
        assert_eq!(world.made(), Vec::<String>::new(), "{context}");
        assert_eq!(self.files(), Vec::<String>::new(), "{context}");
        assert!(!self.machine.running && !self.machine.enabled, "{context}");
    }

    /// The token is nowhere but in the header of the requests.
    fn assert_token_hidden(&self) {
        for text in &self.machine.output {
            assert!(
                !text.contains(TOKEN_VALUE) && !text.contains(TUNNEL_TOKEN),
                "{text}"
            );
        }
        for file in self.files() {
            let content =
                String::from_utf8_lossy(&fs::read(self.path(&file)).unwrap()).into_owned();
            assert!(!content.contains(TOKEN_VALUE), "{file}");
            // The tunnel's own token has one file
            assert!(
                file == "etc/tunnel-token" || !content.contains(TUNNEL_TOKEN),
                "{file}"
            );
        }
        let world = self.world.lock().unwrap();
        for line in world.log.iter().chain(&world.bodies) {
            assert!(!line.contains(TOKEN_VALUE), "{line}");
        }
        for call in &self.machine.calls {
            assert!(
                !call.contains(TOKEN_VALUE) && !call.contains(TUNNEL_TOKEN),
                "{call}"
            );
        }
    }

    fn requests(&self) -> Vec<String> {
        self.world.lock().unwrap().log.clone()
    }
}

/// Where in the log the first request that makes something of this kind is.
fn first(log: &[String], start: &str, part: &str) -> usize {
    let found = log
        .iter()
        .position(|l| l.starts_with(start) && l.contains(part));
    found.unwrap_or_else(|| panic!("no {start} {part} in {log:?}"))
}

#[test]
fn connects_and_disconnects() {
    let mut lab = Lab::new();
    lab.connect("Validator.Example.com").unwrap();
    {
        let world = lab.world.lock().unwrap();
        let app = &world.apps[0];
        assert_eq!(app["domain"], NAME);
        assert_eq!(app["session_duration"], "24h");
        let pin = world
            .providers
            .iter()
            .find(|p| p["type"] == "onetimepin")
            .unwrap();
        assert_eq!(app["allowed_idps"], json!([pin["id"]]));
        assert_eq!(app["policies"][0]["decision"], "allow");
        assert_eq!(
            app["policies"][0]["include"],
            json!([{"email": {"email": "owner@example.org"}}])
        );
        let record = &world.records[0];
        assert_eq!(record["name"], NAME);
        assert_eq!(record["proxied"], true);
        assert_eq!(record["comment"], "Kisinode dashboard");
        let tunnel = &world.tunnels[0];
        assert_eq!(tunnel["config_src"], "cloudflare");
        assert_eq!(tunnel["name"], format!("kisinode {NAME}"));
        let target = format!("{}.cfargotunnel.com", tunnel["id"].as_str().unwrap());
        assert_eq!(record["content"], target);

        let config = world
            .log
            .iter()
            .position(|l| l.ends_with("/configurations"))
            .unwrap();
        let config: Value = serde_json::from_str(&world.bodies[config]).unwrap();
        assert_eq!(
            config["config"]["ingress"],
            json!([
                {"hostname": NAME, "service": "http://127.0.0.1:5476", "originRequest": {"access":
                    {"required": true, "teamName": "myteam", "audTag": [app["aud"]]}}},
                {"service": "http_status:404"},
            ])
        );

        // The guard before the tunnel, the name last and only once it is connected
        let log = &world.log;
        let app = first(log, "POST", "/access/apps");
        let tunnel = first(log, "POST", "/cfd_tunnel");
        let record = first(log, "POST", "/dns_records");
        assert!(app < tunnel && tunnel < record, "{log:?}");
        assert!(lab.machine.started_after.unwrap() <= record);
        assert_eq!(record, log.len() - 1);
    }
    assert_eq!(read_host(&lab.path("data")).as_deref(), Some(NAME));
    assert_eq!(
        fs::read(lab.path("etc/tunnel-token")).unwrap(),
        TUNNEL_TOKEN.as_bytes()
    );
    assert_eq!(fs::read(lab.path("lib/cloudflared")).unwrap(), BINARY);
    #[cfg(unix)]
    for (file, mode) in [
        ("etc/tunnel-token", 0o600),
        ("etc/cloudflare.json", 0o600),
        ("lib/cloudflared", 0o755),
        ("units/kisinode-tunnel.service", 0o644),
    ] {
        use std::os::unix::fs::PermissionsExt;
        let got = fs::metadata(lab.path(file)).unwrap().permissions().mode() & 0o777;
        assert_eq!(got, mode, "{file}");
    }
    lab.assert_token_hidden();

    lab.disconnect(false).unwrap();
    let log = lab.requests();
    let record = first(&log, "DELETE", "/dns_records/");
    let connections = first(&log, "DELETE", "/connections");
    let app = first(&log, "DELETE", "/access/apps/");
    assert!(record < connections && connections < app, "{log:?}");
    // The login method stays, as other applications may use it
    lab.world
        .lock()
        .unwrap()
        .providers
        .retain(|p| p["type"] != "onetimepin");
    fs::remove_file(lab.path("data/dashboard-host")).unwrap_err();
    lab.assert_nothing_left("after disconnect");
    lab.assert_token_hidden();
}

#[test]
fn every_failing_request_leaves_nothing_behind() {
    let mut lab = Lab::new();
    lab.connect(NAME).unwrap();
    let count = lab.requests().len();
    assert!(count > 10, "{count}");
    for fault in [Fault::Refused, Fault::Lost] {
        for at in 0..count {
            let mut lab = Lab::new();
            lab.world.lock().unwrap().fault_at = Some((at, fault));
            let line = format!("request {at} {fault:?}");
            let error = lab.connect(NAME).expect_err(&line);
            let error = format!("{error:#}");
            assert!(!error.contains("could NOT"), "{line}: {error}");
            assert!(!error.contains(TOKEN_VALUE), "{error}");
            lab.assert_nothing_left(&format!("{line}: {error}"));
            lab.assert_token_hidden();
        }
    }
}

type Break = (&'static str, fn(&mut Lab));

#[test]
fn every_failing_step_on_the_server_leaves_nothing_behind() {
    let breaks: [Break; 7] = [
        ("download", |lab| lab.machine.download = None),
        ("wrong hash", |lab| {
            lab.machine.download = Some(b"something else".to_vec())
        }),
        ("daemon-reload", |lab| {
            lab.machine.broken = Some("daemon-reload")
        }),
        ("enable", |lab| lab.machine.broken = Some("enable")),
        ("restart", |lab| lab.machine.broken = Some("restart")),
        ("never connects", |lab| lab.machine.never_connects = true),
        // A folder in its place, so that it cannot be written
        ("host file", |lab| {
            fs::create_dir(lab.path("data/dashboard-host")).unwrap()
        }),
    ];
    for (what, broken) in breaks {
        let mut lab = Lab::new();
        broken(&mut lab);
        let error = format!("{:#}", lab.connect(NAME).expect_err(what));
        if what == "host file" {
            fs::remove_dir(lab.path("data/dashboard-host")).unwrap();
        }
        // daemon-reload also fails while it is removed, which has to be said
        if what == "daemon-reload" {
            assert!(
                error.contains("could NOT") && error.contains(SERVICE),
                "{error}"
            );
            assert_eq!(
                lab.world.lock().unwrap().made(),
                Vec::<String>::new(),
                "{what}"
            );
            continue;
        }
        assert!(!error.contains("could NOT"), "{what}: {error}");
        lab.assert_nothing_left(&format!("{what}: {error}"));
        lab.assert_token_hidden();
    }
}

#[test]
fn what_cannot_be_removed_is_said_and_stays_noted() {
    let mut lab = Lab::new();
    lab.world.lock().unwrap().fault_on =
        Some(("DELETE /accounts/acc/cfd_tunnel".into(), Fault::Refused));
    lab.machine.never_connects = true;
    let error = format!("{:#}", lab.connect(NAME).unwrap_err());
    assert!(
        error.contains("could NOT") && error.contains("tunnel \"kisinode"),
        "{error}"
    );
    assert_eq!(lab.files(), ["etc/cloudflare.json"]);
    assert_eq!(lab.world.lock().unwrap().tunnels.len(), 1);
    assert!(lab.world.lock().unwrap().apps.is_empty());

    // Later it works, and disconnect finds it in the note
    lab.world.lock().unwrap().fault_on = None;
    lab.disconnect(false).unwrap();
    lab.world
        .lock()
        .unwrap()
        .providers
        .retain(|p| p["type"] != "onetimepin");
    lab.assert_nothing_left("after disconnect");
}

#[test]
fn the_guard_stays_while_the_name_cannot_be_removed() {
    let mut lab = Lab::new();
    // The record is made, but its answer and its removal fail
    lab.world.lock().unwrap().fault_on = Some(("POST /zones".into(), Fault::Lost));
    let mut other = Lab::new();
    other.world.lock().unwrap().fault_on = Some(("POST /zones".into(), Fault::Lost));
    other.connect(NAME).unwrap_err();
    let count = other.requests().len();
    let cleanup = other.requests()[first(&other.requests(), "POST", "/dns_records") + 1..].to_vec();
    assert!(
        cleanup.len() < count && cleanup[0].starts_with("GET /zones/zone1/dns_records"),
        "{cleanup:?}"
    );
    let delete = first(&other.requests(), "DELETE", "/dns_records/");
    lab.world.lock().unwrap().fault_at = Some((delete, Fault::Refused));

    let error = format!("{:#}", lab.connect(NAME).unwrap_err());
    assert!(error.contains("kept, because its DNS record"), "{error}");
    let world = lab.world.lock().unwrap();
    assert_eq!((world.records.len(), world.apps.len()), (1, 1), "{error}");
    drop(world);

    lab.world.lock().unwrap().fault_on = None;
    lab.disconnect(false).unwrap();
    assert!(lab.world.lock().unwrap().records.is_empty());
    assert!(lab.world.lock().unwrap().apps.is_empty());
}

#[test]
fn a_record_that_is_there_is_never_touched() {
    for kind in ["A", "CNAME"] {
        let mut lab = Lab::new();
        let theirs = json!({"id": "theirs", "name": NAME, "type": kind, "content": "elsewhere.cfargotunnel.com", "comment": "Kisinode dashboard"});
        lab.world.lock().unwrap().records.push(theirs.clone());
        let error = format!("{:#}", lab.connect(NAME).unwrap_err());
        assert!(error.contains("DNS record already"), "{error}");
        assert_eq!(lab.world.lock().unwrap().records, [theirs]);
        assert!(
            lab.requests().iter().all(|l| l.starts_with("GET")),
            "{:?}",
            lab.requests()
        );
        assert_eq!(lab.files(), Vec::<String>::new());
    }
}

#[test]
fn others_applications_and_tunnels_are_left_alone() {
    for taken in ["app", "tunnel"] {
        let mut lab = Lab::new();
        {
            let mut world = lab.world.lock().unwrap();
            if taken == "app" {
                world
                    .apps
                    .push(json!({"id": "theirs", "name": "Wiki", "domain": NAME}));
            } else {
                world
                    .tunnels
                    .push(json!({"id": "theirs", "name": format!("kisinode {NAME}")}));
            }
        }
        lab.connect(NAME).expect_err(taken);
        assert!(
            lab.requests().iter().all(|l| l.starts_with("GET")),
            "{:?}",
            lab.requests()
        );
        assert_eq!(lab.files(), Vec::<String>::new());
    }
}

#[test]
fn without_zero_trust_nothing_is_made() {
    let mut lab = Lab::new();
    lab.world.lock().unwrap().zero_trust = false;
    let error = format!("{:#}", lab.connect(NAME).unwrap_err());
    assert!(
        error.contains("Zero Trust is not set up") && error.contains("one.dash.cloudflare.com"),
        "{error}"
    );
    lab.assert_nothing_left("no Zero Trust");
    assert!(lab.requests().iter().all(|l| l.starts_with("GET")));
}

#[test]
fn zones_match_whole_labels_only() {
    let mut lab = Lab::new();
    lab.world.lock().unwrap().zones = vec![("example.com".into(), "zone1".into())];
    for wrong in [
        "evilexample.com",
        "a.evilexample.com",
        "example.com.evil.net",
    ] {
        let error = format!("{:#}", lab.connect(wrong).unwrap_err());
        assert!(error.contains("no zone"), "{wrong}: {error}");
    }
    // The longest one that fits
    lab.world
        .lock()
        .unwrap()
        .zones
        .push(("sub.example.com".into(), "zone2".into()));
    lab.connect("a.sub.example.com").unwrap();
    assert!(
        lab.requests()
            .iter()
            .any(|l| l.starts_with("POST /zones/zone2/dns_records"))
    );
}

#[test]
fn connecting_again_repairs_and_another_name_is_refused() {
    let mut lab = Lab::new();
    lab.connect(NAME).unwrap();
    let error = format!("{:#}", lab.connect("other.example.com").unwrap_err());
    assert!(error.contains("disconnect"), "{error}");

    let before = lab.world.lock().unwrap().made();
    let ended = |lab: &Lab| {
        let log = lab.world.lock().unwrap().log.clone();
        log.iter().filter(|l| l.contains("revoke_tokens")).count()
    };
    assert_eq!(ended(&lab), 0);
    lab.connect(NAME).unwrap();
    assert_eq!(lab.world.lock().unwrap().made().len(), before.len());
    assert_eq!(ended(&lab), 1, "somebody may be off the list now");

    // Parts that somebody removed at Cloudflare come back, with a new name to lead to
    lab.world.lock().unwrap().tunnels.clear();
    lab.machine.emails = "new@example.org".into();
    lab.connect(NAME).unwrap();
    let world = lab.world.lock().unwrap();
    assert_eq!(
        (world.apps.len(), world.tunnels.len(), world.records.len()),
        (1, 1, 1)
    );
    let target = format!(
        "{}.cfargotunnel.com",
        world.tunnels[0]["id"].as_str().unwrap()
    );
    assert_eq!(world.records[0]["content"], target);
    assert_eq!(
        world.apps[0]["policies"][0]["include"][0]["email"]["email"],
        "new@example.org"
    );
}

/// The user that runs the node owns the folder above, and root writes here.
#[cfg(target_os = "linux")]
#[test]
fn the_name_is_not_written_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let [real, link] = ["real", "link"].map(|name| dir.path().join(name));
    fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    write_host(&link, Some(NAME)).unwrap_err();
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
    write_host(&real, Some(NAME)).unwrap();
    assert_eq!(read_host(&real).as_deref(), Some(NAME));
    write_host(&real, None).unwrap();
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
}

#[test]
fn a_failed_repair_keeps_what_worked() {
    let mut lab = Lab::new();
    lab.connect(NAME).unwrap();
    let (before, files) = (lab.world.lock().unwrap().made(), lab.files());
    let note = fs::read(lab.path("etc/cloudflare.json")).unwrap();
    lab.machine.never_connects = true;
    lab.connect(NAME).unwrap_err();
    assert_eq!(lab.world.lock().unwrap().made().len(), before.len());
    assert_eq!(lab.files(), files);
    assert_eq!(fs::read(lab.path("etc/cloudflare.json")).unwrap(), note);
}

#[test]
fn a_name_of_before_comes_back() {
    let mut lab = Lab::new();
    dashboard::write_host(&lab.path("data"), Some("old.example.net")).unwrap();
    lab.connect(NAME).unwrap();
    lab.disconnect(false).unwrap();
    assert_eq!(
        read_host(&lab.path("data")).as_deref(),
        Some("old.example.net")
    );
}

#[test]
fn local_only_needs_no_token() {
    let mut lab = Lab::new();
    lab.connect(NAME).unwrap();
    let requests = lab.requests().len();
    lab.machine.token = String::new();
    lab.machine.output.clear();
    lab.disconnect(true).unwrap();
    assert_eq!(lab.requests().len(), requests);
    assert_eq!(lab.files(), Vec::<String>::new());
    assert!(!lab.machine.running);
    let said = lab.machine.output.join("\n");
    assert!(!said.contains("API token"), "{said}");
    for stays in [
        NAME,
        "kisinode validator.example.com",
        "Kisinode dashboard validator.example.com",
    ] {
        assert!(said.contains(stays), "{said}");
    }
}

#[test]
fn a_failing_disconnect_keeps_the_guard_and_can_run_again() {
    let mut lab = Lab::new();
    lab.connect(NAME).unwrap();
    lab.world.lock().unwrap().fault_on = Some(("DELETE /zones".into(), Fault::Refused));
    lab.disconnect(false).unwrap_err();
    assert_eq!(lab.world.lock().unwrap().apps.len(), 1);
    assert!(lab.machine.running);
    lab.world.lock().unwrap().fault_on = None;
    lab.disconnect(false).unwrap();
    assert!(lab.world.lock().unwrap().apps.is_empty());
}

#[test]
fn repair_updates_cloudflared_without_a_token() {
    let mut lab = Lab::new();
    lab.setup().repair().unwrap();
    assert!(lab.machine.calls.is_empty());
    lab.connect(NAME).unwrap();
    lab.machine.token = String::new();
    let requests = lab.requests().len();

    lab.machine.calls.clear();
    lab.setup().repair().unwrap();
    assert!(
        !lab.machine.calls.iter().any(|c| c.starts_with("restart")),
        "{:?}",
        lab.machine.calls
    );

    // As after an update that pins another version
    fs::write(lab.path("lib/cloudflared"), "older").unwrap();
    lab.setup().repair().unwrap();
    assert_eq!(fs::read(lab.path("lib/cloudflared")).unwrap(), BINARY);
    assert!(lab.machine.calls.iter().any(|c| c.starts_with("restart")));

    // Switched off on purpose
    lab.machine.enabled = false;
    lab.machine.calls.clear();
    fs::write(lab.path("lib/cloudflared"), "older").unwrap();
    lab.setup().repair().unwrap();
    assert!(
        !lab.machine
            .calls
            .iter()
            .any(|c| c.starts_with("restart") || c.starts_with("enable"))
    );

    // After an uninstall the service is made again
    fs::remove_file(lab.path("units/kisinode-tunnel.service")).unwrap();
    lab.setup().repair().unwrap();
    assert!(lab.machine.enabled && lab.machine.running);
    assert_eq!(lab.requests().len(), requests);
}

#[test]
fn the_token_is_only_sent_safely() {
    for fine in [
        "https://api.cloudflare.com/client/v4",
        "http://127.0.0.1:80",
        "http://[::1]:5",
    ] {
        api::check_base(fine).unwrap();
    }
    for wrong in [
        "http://api.cloudflare.com/client/v4",
        "http://localhost.example.com",
        "http://127.0.0.1@example.com",
        "ftp://127.0.0.1",
        "example.com",
    ] {
        assert!(api::check_base(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn only_names_of_hosts_and_addresses_are_taken() {
    for wrong in [
        "com", "a..com", "-a.com", "a_b.com", "1.2.3.4", "a.com/x", "a.com?x", "*.a.com", "",
    ] {
        assert!(host_name(wrong).is_err(), "{wrong}");
    }
    assert_eq!(host_name("Val.Example.com").unwrap(), "val.example.com");
    assert_eq!(email_list("a@b.co, C@d.io").unwrap(), ["a@b.co", "c@d.io"]);
    for wrong in ["", "a", "a@b", "@b.co", "a@b@c.co"] {
        assert!(email_list(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_link_fills_in_the_permissions() {
    let link = token_link();
    assert!(link.starts_with(
        "https://dash.cloudflare.com/profile/api-tokens?permissionGroupKeys=%5B%7B%22"
    ));
    assert!(link.ends_with("&accountId=*&zoneId=all&name=Kisinode%20dashboard"));
    for key in ["argotunnel", "access", "access_acct", "dns", "zone"] {
        assert!(link.contains(&format!("%22{key}%22")), "{key}");
    }
}

/// Windows writes paths with backslashes, and has no systemd to read them.
#[cfg(unix)]
#[test]
fn the_unit_keeps_the_token_off_the_command_line() {
    let text = unit_text(&Paths::default());
    assert!(text.contains("LoadCredential=token:/etc/kisinode/tunnel-token"));
    let start = text.lines().find(|l| l.starts_with("ExecStart=")).unwrap();
    assert!(
        start.ends_with("--token-file /run/credentials/kisinode-tunnel.service/token"),
        "{start}"
    );
    assert!(start.contains("--no-autoupdate") && start.contains("--metrics 127.0.0.1:"));
}

#[cfg(unix)]
#[test]
fn only_a_short_plain_file_with_a_name_is_read_from_the_folder_of_the_node() {
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path();
    let file = dir.join("dashboard-host");
    assert_eq!(read_host(dir), None);
    fs::write(&file, "Old.Example.com\n").unwrap();
    assert_eq!(read_host(dir).as_deref(), Some("old.example.com"));
    for content in [
        "",
        "a:b",
        "single",
        &format!("a.example{}", " ".repeat(300)),
    ] {
        fs::write(&file, content).unwrap();
        assert_eq!(read_host(dir), None, "{content:?}");
    }
    fs::remove_file(&file).unwrap();
    fs::write(dir.join("elsewhere"), "other.example.com").unwrap();
    std::os::unix::fs::symlink(dir.join("elsewhere"), &file).unwrap();
    assert_eq!(read_host(dir), None, "a link");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert_eq!(read_host(dir), None, "a folder");
    fs::remove_dir(&file).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&file).status();
    assert!(made.unwrap().success());
    // Returns at once, although nobody writes
    assert_eq!(read_host(dir), None, "a pipe");
    // A name waits in it, which stays there as long as somebody has it open
    let mut reading = fs::OpenOptions::new();
    let flags = rustix::fs::OFlags::NONBLOCK.bits().cast_signed();
    std::os::unix::fs::OpenOptionsExt::custom_flags(reading.read(true), flags);
    let _kept = reading.open(&file).unwrap();
    let mut writer = fs::OpenOptions::new().write(true).open(&file).unwrap();
    writer.write_all(b"other.example.com").unwrap();
    drop(writer);
    assert_eq!(read_host(dir), None, "a pipe with a name in it");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_folder_of_the_node_is_not_copied() {
    let mut lab = Lab::new();
    let elsewhere = lab.path("elsewhere");
    fs::write(&elsewhere, "other.example.com").unwrap();
    let file = lab.path("data").join("dashboard-host");
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    lab.connect(NAME).unwrap();
    lab.disconnect(false).unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read_to_string(elsewhere).unwrap(), "other.example.com");
}

#[test]
fn only_a_name_is_put_back() {
    let folder = tempfile::tempdir().unwrap();
    dashboard::write_host(folder.path(), Some(NAME)).unwrap();
    let note = Note {
        name: NAME.into(),
        dir: folder.path().into(),
        previous_host: Some("not-a-name".into()),
        ..Note::default()
    };
    restore_host(&note).unwrap();
    assert!(!folder.path().join("dashboard-host").exists());
}
