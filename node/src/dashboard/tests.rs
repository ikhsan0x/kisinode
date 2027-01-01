//! The dashboard as a browser sees it, on a small network with one validator.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
};

use kisi_chain::{ChainView, Storage};
use kisi_core::{
    Address, ChainSpec, Genesis, Rules, Upgrade,
    crypto::{Hash, SecretKey},
    staking::StakingRules,
    wallet::{Account, SeedPhrase},
};
use kisi_net::Chain;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use super::{actions::Action, auth::PAGE_HEADER, passkey::vectors, *};
use crate::{Node, Store};

fn account() -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0)
}

struct Settings {
    period: u64,
    /// Validators needed for an election. With 2, the appointed one stays.
    min_validators: u16,
}

const APPOINTED: Settings = Settings {
    period: 10,
    min_validators: 2,
};

struct Server {
    app: App,
    /// The appointed validator, another machine. It makes the blocks until the
    /// wallet of the dashboard is elected.
    producer: Node,
    address: SocketAddr,
    dir: tempfile::TempDir,
    cookie: String,
    slot: u64,
    _runtime: Runtime,
}

struct Answer {
    status: u16,
    /// Names in lower case.
    headers: Vec<(String, String)>,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> &str {
        let mut all = self.headers.iter();
        all.find(|(n, _)| n == name).map_or("", |(_, value)| value)
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

impl Server {
    fn start(settings: Settings, with_wallet: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let genesis = Genesis {
            chain_id: 5_494,
            start_time: 1_800_000_000,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![appointed().public_key()],
            balances: vec![(account().address(), "1000".parse().unwrap())],
            nonces: vec![],
        };
        let upgrade = Upgrade {
            slot: 1,
            contracts: true,
            staking: Some(StakingRules {
                period_slots: settings.period,
                max_validators: 4,
                min_stake: "10".parse().unwrap(),
                unbonding_periods: 1,
                min_total_stake: "10".parse().unwrap(),
                min_validators: settings.min_validators,
                faucet: None,
            }),
            ..Upgrade::default()
        };
        let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
        let store = Store::open(&dir.path().join("chain.sqlite")).unwrap();
        let mut node = Node::with_store(spec.clone(), store).unwrap();
        node.vote_with(account().into_key(), [0; 32]).unwrap();
        let mut producer = Node::with_store(spec, Store::in_memory().unwrap()).unwrap();
        producer.vote_with(appointed(), [1; 32]).unwrap();
        let wallet = with_wallet.then(account);
        let app = App::new(SharedNode::new(node), dir.path().into(), wallet).unwrap();
        let runtime = Runtime::new().unwrap();
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let address = listener.local_addr().unwrap();
        let service = router(app.clone());
        runtime.spawn(async move { axum::serve(listener, service).await.unwrap() });
        Self {
            app,
            producer,
            address,
            dir,
            cookie: String::new(),
            slot: 0,
            _runtime: runtime,
        }
    }

    fn logged_in(settings: Settings) -> Self {
        let mut server = Self::start(settings, true);
        let code = make_code(server.dir.path()).unwrap();
        let answer = server.post("/api/login", &json!({ "code": code }));
        assert_eq!(answer.status, 204, "{}", answer.body);
        let cookie = answer.header("set-cookie");
        server.cookie = cookie.split(';').next().unwrap().to_owned();
        server
    }

    /// Sends exactly these headers, so that tests can lie.
    fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            request += &format!("{name}: {value}\r\n");
            // Like the page, which was told so when it logged in
            if let Some(token) = value.strip_prefix("kisi_session=") {
                let secret = self.app.0.auth.page_secret(token);
                request += &format!("{PAGE_HEADER}: {secret}\r\n");
            }
        }
        request += &format!("Content-Length: {}\r\n\r\n{body}", body.len());
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        // A refused large body may end with a reset, after the answer
        let _ = stream.read_to_string(&mut answer);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let mut lines = head.lines();
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let headers = lines.map(|line| line.split_once(": ").unwrap());
        Answer {
            status: status.parse().unwrap(),
            headers: headers
                .map(|(n, v)| (n.to_ascii_lowercase(), v.to_owned()))
                .collect(),
            body: body.to_owned(),
        }
    }

    fn get(&self, path: &str) -> Answer {
        let headers = [("Host", "localhost"), ("Cookie", &self.cookie)];
        self.raw("GET", path, &headers, "")
    }

    fn post(&self, path: &str, body: &Value) -> Answer {
        let headers = [
            ("Host", "localhost:9000"),
            ("Origin", "http://localhost:9000"),
            ("Content-Type", "application/json"),
            ("Cookie", &self.cookie),
        ];
        self.raw("POST", path, &headers, &body.to_string())
    }

    /// Like the page: the price first, if there is one, then the order with it.
    fn order(&self, action: &Value) -> Answer {
        let quote = self.post("/api/quote", action);
        let mut order = json!({ "action": action });
        if quote.status == 200 {
            order["fee"] = quote.json()["fee"].clone();
        }
        self.post("/api/action", &order)
    }

    fn state(&self) -> Value {
        *lock(&self.app.0.cache) = None;
        let answer = self.get("/api/state");
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.json()
    }

    fn phase(&self) -> String {
        self.state()["phase"].as_str().unwrap().to_owned()
    }

    /// Lets one slot pass on both machines, and passes on what they have.
    fn tick(&mut self) {
        self.slot += 1;
        let mut node = self.app.0.node.lock();
        for id in node.waiting_ids() {
            let tx = node.waiting_transaction(&id).unwrap().clone();
            // It knows it already, more often than not
            let _ = self.producer.submit(tx);
        }
        let time = node.genesis().slot_time(self.slot);
        for one in [&mut self.producer, &mut *node] {
            ChainView::at(one, time).tick(false, true).unwrap();
        }
        for id in node.waiting_ids() {
            let tx = node.waiting_transaction(&id).unwrap().clone();
            let _ = self.producer.submit(tx);
        }
        copy_blocks(&self.producer, &mut node);
        copy_blocks(&node, &mut self.producer);
    }

    fn tick_until(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) {
        for _ in 0..200 {
            if done(self) {
                return;
            }
            self.tick();
        }
        panic!("never: {what}");
    }

    /// Does an action and waits for its block.
    fn act(&mut self, action: Value) -> Value {
        let answer = self.order(&action);
        assert_eq!(answer.status, 202, "{action}: {}", answer.body);
        self.tick_until("included", |s| s.state()["last"]["state"] != "waiting");
        let state = self.state();
        assert_eq!(state["last"]["state"], "done", "{state}");
        assert_eq!(state["last"]["kind"], action["kind"]);
        assert!(state["last"]["height"].as_u64().unwrap() > 0);
        state
    }

    fn refused(&self, action: Value) -> String {
        let answer = self.order(&action);
        assert_eq!(answer.status, 422, "{action}: {}", answer.body);
        answer.json()["message"].as_str().unwrap().to_owned()
    }
}

fn appointed() -> SecretKey {
    SecretKey::ml_dsa_44(&[0xaa; 32])
}

fn copy_blocks(from: &Node, to: &mut Node) {
    while to.tip().height < from.tip().height {
        let block = from.store().block(to.tip().height + 1).unwrap().unwrap();
        to.import(&block, None).unwrap();
    }
}

/// KISI in the smallest unit.
fn kisi(amount: u128) -> String {
    (amount * 1_000_000_000_000_000_000).to_string()
}

fn units(value: &Value) -> u128 {
    value.as_str().unwrap().parse().unwrap()
}

fn assert_guarded(answer: &Answer) {
    let policy = answer.header("content-security-policy");
    for part in [
        "default-src 'none'; script-src 'sha256-",
        "style-src 'sha256-",
        "connect-src 'self' https://kisiscan.kevincode.space https://kisinode.kevincode.space;",
        "img-src data:;",
        "font-src data:;",
        "base-uri 'none';",
        "form-action 'none';",
        "frame-ancestors 'none'",
    ] {
        // The real page may need the looser rule for styles
        let looser = part.starts_with("style") && policy.contains("style-src 'unsafe-inline'");
        assert!(policy.contains(part) || looser, "{part} in {policy:?}");
    }
    assert_eq!(answer.header("x-content-type-options"), "nosniff");
    assert_eq!(answer.header("referrer-policy"), "no-referrer");
    assert_eq!(answer.header("cache-control"), "no-store");
    assert_eq!(answer.header("cross-origin-opener-policy"), "same-origin");
    assert_eq!(answer.header("cross-origin-resource-policy"), "same-origin");
}

#[test]
fn every_answer_is_guarded_and_the_node_is_not_reachable() {
    let server = Server::start(APPOINTED, true);
    let page = server.get("/");
    assert_eq!(page.status, 200);
    assert_eq!(page.body.as_bytes(), PAGE);
    assert_guarded(&page);
    for path in ["/rpc", "/status", "/transactions", "/transactions/00"] {
        for answer in [server.get(path), server.post(path, &json!({}))] {
            assert_eq!(answer.status, 404, "{path}");
            assert_guarded(&answer);
        }
    }
    let state = server.get("/api/state");
    assert_eq!(state.status, 401);
    assert_guarded(&state);
    let stranger = server.raw("GET", "/", &[("Host", "evil.example")], "");
    assert_guarded(&stranger);
    let forged = server.raw("POST", "/api/login", &[("Host", "localhost")], "{}");
    assert_guarded(&forged);
}

#[test]
fn only_known_names_are_answered() {
    let server = Server::start(APPOINTED, true);
    let status = |host: &str| server.raw("GET", "/", &[("Host", host)], "").status;
    for host in ["localhost", "127.0.0.1:8080", "[::1]:5476", "LocalHost:1"] {
        assert_eq!(status(host), 200, "{host}");
    }
    for host in [
        "evil.example",
        "localhost.evil.example",
        "127.0.0.2",
        "val.example.com",
    ] {
        assert_eq!(status(host), 421, "{host}");
    }
    assert_eq!(server.raw("GET", "/", &[], "").status, 421);
    let twice = [("Host", "localhost"), ("Host", "evil.example")];
    assert_eq!(server.raw("GET", "/", &twice, "").status, 421);
    write_host(server.dir.path(), Some("val.example.com")).unwrap();
    assert_eq!(status("val.example.com"), 200);
    assert_eq!(status("Val.Example.com:443"), 200);
    assert_eq!(status("evil.example"), 421);
    write_host(server.dir.path(), None).unwrap();
    assert_eq!(status("val.example.com"), 421);
}

#[test]
fn posts_need_their_own_origin_and_json() {
    let server = Server::start(APPOINTED, true);
    let status = |origin: Option<&str>, kind: Option<&str>| {
        let mut headers = vec![("Host", "localhost:9000")];
        headers.extend(origin.map(|origin| ("Origin", origin)));
        headers.extend(kind.map(|kind| ("Content-Type", kind)));
        let answer = server.raw("POST", "/api/logout", &headers, "{}");
        answer.status
    };
    let (own, json) = (Some("http://localhost:9000"), Some("application/json"));
    assert_eq!(status(own, json), 204);
    assert_eq!(status(own, Some("application/json; charset=utf-8")), 204);
    for origin in [
        None,
        Some("null"),
        Some("http://localhost:9001"),
        Some("http://evil.example"),
        Some("localhost:9000"),
    ] {
        assert_eq!(status(origin, json), 403, "{origin:?}");
    }
    for kind in [
        None,
        Some("text/plain"),
        Some("application/x-www-form-urlencoded"),
    ] {
        assert_eq!(status(own, kind), 403, "{kind:?}");
    }
}

#[test]
fn large_requests_are_refused() {
    let server = Server::start(APPOINTED, true);
    let body = json!({"code": "a".repeat(4 * 1024)});
    let answer = server.post("/api/login", &body);
    assert_eq!(answer.status, 413);
    assert_guarded(&answer);
}

#[test]
fn a_login_opens_a_session_that_logout_ends() {
    let mut server = Server::start(APPOINTED, true);
    let code = make_code(server.dir.path()).unwrap();
    let stop = json!({"kind": "stop"});
    assert_eq!(server.post("/api/quote", &stop).status, 401);
    assert_eq!(server.order(&stop).status, 401);
    assert!(!wants_to_stop(server.dir.path()));
    let login = |server: &Server, host: &str, code: &str| {
        let origin = format!("https://{host}");
        let headers = [
            ("Host", host),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ];
        let body = json!({ "code": code }).to_string();
        server.raw("POST", "/api/login", &headers, &body)
    };
    let answer = login(&server, "localhost", &code);
    assert_eq!(answer.status, 204);
    let cookie = answer.header("set-cookie").to_owned();
    assert!(
        cookie.ends_with("; HttpOnly; SameSite=Strict; Path=/"),
        "{cookie}"
    );
    server.cookie = cookie.split(';').next().unwrap().to_owned();
    let token = server.cookie.strip_prefix("kisi_session=").unwrap();
    let secret = server.app.0.auth.page_secret(token);
    assert_eq!(answer.header(PAGE_HEADER), secret);
    assert_eq!(server.get("/api/state").status, 200);
    assert_eq!(server.post("/api/logout", &json!({})).status, 204);
    assert_eq!(server.get("/api/state").status, 401);

    write_host(server.dir.path(), Some("val.example.com")).unwrap();
    let answer = login(&server, "val.example.com", &code);
    assert!(answer.header("set-cookie").ends_with("; Secure"));
    for _ in 0..5 {
        assert_eq!(login(&server, "localhost", "nonsense").status, 401);
    }
    assert_eq!(login(&server, "localhost", "nonsense").status, 429);
    // Strangers must not be able to lock the operator out
    assert_eq!(login(&server, "localhost", &code).status, 204);
}

#[test]
fn the_stake_can_be_managed() {
    let mut server = Server::logged_in(APPOINTED);
    let state = server.state();
    assert_eq!(state["wallet"]["address"], account().address().to_string());
    assert_eq!(units(&state["wallet"]["balance"]).to_string(), kisi(1000));
    assert_eq!(state["validator"], Value::Null);
    assert_eq!(state["staking"]["minStake"], kisi(10));
    assert_eq!(state["staking"]["registrationFee"], kisi(10));
    assert_eq!(state["staking"]["periodSeconds"], 60);
    assert_eq!(state["staking"]["unbondingSeconds"], 60);
    assert_eq!(state["node"]["slotSeconds"], 6);
    assert_eq!(state["last"], Value::Null);
    assert_eq!(state["phase"], "none");

    let register = json!({"kind": "register", "amount": kisi(100), "commission": 7});
    let quote = server.post("/api/quote", &register);
    assert_eq!(quote.status, 200, "{}", quote.body);
    assert!(units(&quote.json()["fee"]) > 0);
    assert_eq!(server.state()["last"], Value::Null, "a quote sends nothing");
    let stop = server.post("/api/quote", &json!({"kind": "stop"}));
    assert_eq!(stop.json()["fee"], "0");

    let add = json!({"kind": "add", "amount": kisi(1)});
    assert!(server.refused(add.clone()).contains("no validator"));
    let claim = json!({"kind": "claim"});
    assert!(server.refused(claim.clone()).contains("waiting"));
    let too_much = json!({"kind": "register", "amount": kisi(995), "commission": 7});
    assert!(server.refused(too_much).contains("balance"));
    for amount in ["1.5", "-1", "+1", ""] {
        let wrong = json!({"kind": "add", "amount": amount});
        assert!(server.refused(wrong).contains("not a number"), "{amount}");
    }
    let send = json!({"kind": "send", "amount": kisi(1), "to": "0x00"});
    assert!(server.refused(send).contains("not an action"));
    let greedy = json!({"kind": "register", "amount": kisi(100), "commission": 51});
    assert!(server.refused(greedy).contains("50%"));
    let quote = server.post("/api/quote", &claim);
    assert_eq!(quote.status, 422);

    let answer = server.order(&register);
    assert_eq!(answer.status, 202, "{}", answer.body);
    let waiting = server.state();
    assert_eq!(waiting["last"]["state"], "waiting", "{waiting}");
    assert_eq!(waiting["last"]["id"].as_str().unwrap().len(), 64);
    let second = server.order(&add);
    assert_eq!(second.status, 409, "{}", second.body);
    server.tick_until("registered", |s| s.state()["last"]["state"] == "done");
    let state = server.state();
    assert_eq!(state["validator"]["stake"], kisi(100));
    assert_eq!(state["validator"]["own"], kisi(100));
    assert_eq!(state["validator"]["commission"], 7);
    assert!(server.refused(register).contains("already"));

    let state = server.act(add);
    assert_eq!(state["validator"]["own"], kisi(101));
    let state = server.act(json!({"kind": "withdraw", "amount": kisi(1)}));
    assert_eq!(state["validator"]["own"], kisi(100));
    assert_eq!(state["unbonding"][0]["amount"], kisi(1));
    assert!(state["unbonding"][0]["ready"].as_u64() > state["now"].as_u64());
    server.tick_until("ready", |s| {
        let state = s.state();
        state["unbonding"][0]["ready"].as_u64() <= state["now"].as_u64()
    });
    let state = server.act(claim);
    assert_eq!(state["unbonding"], json!([]));
    let state = server.act(json!({"kind": "withdraw", "amount": null}));
    assert_eq!(state["validator"]["own"], "0");
}

#[test]
fn stopping_and_starting_are_remembered() {
    let mut server = Server::logged_in(APPOINTED);
    server.act(json!({"kind": "register", "amount": kisi(100), "commission": 5}));
    server.tick_until("checked in", |s| s.phase() == "waits");
    assert_eq!(server.order(&json!({"kind": "stop"})).status, 202);
    assert!(wants_to_stop(server.dir.path()));
    assert!(server.app.0.node.lock().duty().unwrap().unwrap().leaving);
    assert_eq!(server.phase(), "leaving");
    assert_eq!(server.order(&json!({"kind": "start"})).status, 202);
    assert!(!wants_to_stop(server.dir.path()));
    assert!(!server.app.0.node.lock().duty().unwrap().unwrap().leaving);
    assert_eq!(server.phase(), "waits");
}

/// The first election makes a validator listen before it votes.
#[test]
fn the_phase_follows_the_validator() {
    let mut server = Server::logged_in(Settings {
        period: 40,
        min_validators: 1,
    });
    server.tick();
    assert_eq!(server.phase(), "none");
    server.act(json!({"kind": "register", "amount": kisi(100), "commission": 5}));
    server.tick_until("elected", |s| s.phase() == "listening");
    let state = server.state();
    assert_eq!(state["validator"]["votesPercent"], 100.0);
    assert_eq!(state["staking"]["activeStake"], state["validator"]["stake"]);
    server.tick_until("votes", |s| s.phase() == "votes");
    server.app.0.node.lock().stop_voting().unwrap();
    assert_eq!(server.phase(), "sameKey");
}

#[test]
fn a_node_without_a_wallet_only_shows() {
    let mut server = Server::start(APPOINTED, false);
    let code = make_code(server.dir.path()).unwrap();
    let answer = server.post("/api/login", &json!({ "code": code }));
    server.cookie = answer
        .header("set-cookie")
        .split(';')
        .next()
        .unwrap()
        .into();
    let state = server.state();
    assert_eq!(state["wallet"], Value::Null);
    assert_eq!(state["phase"], "none");
    assert!(server.refused(json!({"kind": "stop"})).contains("wallet"));
    assert!(!wants_to_stop(server.dir.path()));
}

#[test]
fn tabs_share_one_reading_for_a_moment() {
    let mut server = Server::logged_in(APPOINTED);
    let before = server.state()["node"]["height"].as_u64().unwrap();
    let register = json!({"kind": "register", "amount": kisi(100), "commission": 5});
    assert_eq!(server.order(&register).status, 202);
    // The action has emptied the cache
    server.get("/api/state");
    server.tick_until("a block", |s| s.app.0.node.lock().tip().height > before);
    let cached = server.get("/api/state").json();
    assert_eq!(cached["node"]["height"].as_u64().unwrap(), before);
    std::thread::sleep(CACHE);
    let fresh = server.get("/api/state").json();
    assert!(fresh["node"]["height"].as_u64().unwrap() > before);
}

#[test]
fn a_panic_while_reading_does_not_stop_the_node() {
    let server = Server::start(APPOINTED, true);
    let shared = &server.app.0.node;
    let node = shared.lock();
    let result = actions::reading(|| -> Result<(), Refusal> { panic!("on purpose") });
    assert!(matches!(result, Err(Refusal::Internal)));
    drop(node);
    assert_eq!(shared.lock().tip().height, 0);
    assert!(shared.lock().store().tip().unwrap().is_some());
}

/// The host under which the recorded passkey was made.
const HOST: &str = "localhost:5476";

impl Server {
    fn post_as(&self, host: &str, path: &str, body: &Value) -> Answer {
        let origin = format!("http://{host}");
        let headers = [
            ("Host", host),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
            ("Cookie", &self.cookie),
        ];
        self.raw("POST", path, &headers, &body.to_string())
    }

    fn here(&self, path: &str, body: Value) -> Answer {
        self.post_as(HOST, path, &body)
    }

    /// Lets the server expect a challenge that was recorded.
    fn expect(&self, challenge: &str, purpose: Purpose) {
        let value = vectors::challenge(challenge);
        let challenges = &self.app.0.challenges;
        challenges.forget_all();
        challenges.keep(value, purpose, "localhost", Instant::now());
    }

    fn session_hash(&self) -> Hash {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, self.cookie.parse().unwrap());
        let token = self.cookie.strip_prefix("kisi_session=").unwrap();
        let secret = self.app.0.auth.page_secret(token);
        headers.insert(PAGE_HEADER, secret.parse().unwrap());
        let session = self
            .app
            .0
            .auth
            .session(&headers, "localhost", Instant::now());
        session.unwrap()
    }

    fn add_passkey(&self, code: &str) -> Answer {
        let registration = json!({
            "name": " finger ",
            "code": code,
            "clientData": vectors::REGISTRATION_CLIENT,
            "authenticatorData": vectors::REGISTRATION_DATA,
            "publicKey": vectors::PUBLIC_KEY,
        });
        self.here("/api/passkey/add", registration)
    }

    fn listed(&self, host: &str) -> Value {
        let headers = [("Host", host), ("Cookie", &self.cookie)];
        let answer = self.raw("GET", "/api/state", &headers, "");
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.json()["passkeys"].clone()
    }

    /// A server with a session and the recorded passkey.
    fn with_passkey() -> (Self, String) {
        let mut server = Self::start(APPOINTED, true);
        let code = make_code(server.dir.path()).unwrap();
        server.cookie = cookie_of(&server.here("/api/login", json!({ "code": code })));
        let session = server.session_hash();
        server.expect(vectors::REGISTRATION_CHALLENGE, Purpose::Add { session });
        let answer = server.add_passkey(&code);
        assert_eq!(answer.status, 204, "{}", answer.body);
        (server, code)
    }
}

fn cookie_of(answer: &Answer) -> String {
    assert_eq!(answer.status, 204, "{}", answer.body);
    let cookie = answer.header("set-cookie");
    cookie.split(';').next().unwrap().to_owned()
}

fn proof(assertion: Assertion) -> Value {
    json!({
        "id": assertion.id,
        "clientData": assertion.client_data,
        "authenticatorData": assertion.authenticator_data,
        "signature": assertion.signature,
    })
}

#[test]
fn adding_a_passkey_needs_the_session_and_the_code() {
    let mut server = Server::start(APPOINTED, true);
    let code = make_code(server.dir.path()).unwrap();
    assert_eq!(server.add_passkey(&code).status, 401);
    server.cookie = cookie_of(&server.here("/api/login", json!({ "code": code })));
    assert_eq!(server.listed(HOST), json!([]));
    let session = server.session_hash();
    let add = Purpose::Add { session };
    let refused = |purpose, code: &str| {
        server.expect(vectors::REGISTRATION_CHALLENGE, purpose);
        let answer = server.add_passkey(code);
        assert_eq!(answer.status, 422, "{}", answer.body);
        assert_eq!(server.listed(HOST), json!([]));
    };
    refused(add, "wrong");
    refused(Purpose::Login, &code);
    refused(Purpose::Add { session: [0; 32] }, &code);
    server.expect(vectors::REGISTRATION_CHALLENGE, add);
    assert_eq!(server.add_passkey(&code).status, 204);
    let listed = server.listed(HOST);
    assert_eq!(listed[0]["id"], vectors::ID);
    assert_eq!(listed[0]["name"], "finger");
    assert!(listed[0]["added"].as_u64().unwrap() > 0);
    // Only for this name, and not at all for an address
    let token = server.cookie.clone();
    write_host(server.dir.path(), Some("val.example.com")).unwrap();
    for (host, listed) in [
        ("val.example.com", json!([])),
        ("127.0.0.1:5476", Value::Null),
    ] {
        server.cookie = cookie_of(&server.post_as(host, "/api/login", &json!({"code": code})));
        assert_eq!(server.listed(host), listed, "{host}");
    }
    server.cookie = token;
    // The code has the same limit here
    for _ in 0..5 {
        server.add_passkey("wrong");
    }
    assert_eq!(server.add_passkey("wrong").status, 429);
}

#[test]
fn a_session_works_only_under_the_name_it_was_opened_for() {
    let (server, _) = Server::with_passkey();
    let headers = [("Host", "127.0.0.1:5476"), ("Cookie", &server.cookie)];
    assert_eq!(server.raw("GET", "/api/state", &headers, "").status, 401);
}

#[test]
fn a_passkey_logs_in() {
    let (mut server, _) = Server::with_passkey();
    server.cookie.clear();
    let login = json!({"passkey": proof(vectors::login())});
    let status = |server: &Server| server.here("/api/login", login.clone()).status;
    assert_eq!(status(&server), 401, "no challenge");
    server.expect(vectors::LOGIN_CHALLENGE, Purpose::Add { session: [0; 32] });
    assert_eq!(status(&server), 401, "made for something else");
    server.expect(vectors::LOGIN_CHALLENGE, Purpose::Login);
    server.cookie = cookie_of(&server.here("/api/login", login.clone()));
    assert_eq!(server.listed(HOST)[0]["id"], vectors::ID);
    // The counter is on disk, so even with its challenge it does not pass again
    server.expect(vectors::LOGIN_CHALLENGE, Purpose::Login);
    assert_eq!(status(&server), 401);
}

#[test]
fn a_new_code_ends_all_passkeys() {
    let (mut server, _) = Server::with_passkey();
    let code = make_code(server.dir.path()).unwrap();
    server.cookie = cookie_of(&server.here("/api/login", json!({ "code": code })));
    assert_eq!(server.listed(HOST), json!([]));
    server.expect(vectors::LOGIN_CHALLENGE, Purpose::Login);
    let login = json!({"passkey": proof(vectors::login())});
    assert_eq!(server.here("/api/login", login).status, 401);
}

#[test]
fn with_a_passkey_actions_need_a_proof() {
    let (server, code) = Server::with_passkey();
    let session = server.session_hash();
    let stop = json!({"kind": "stop"});
    let order = |proof: Option<Value>| {
        let mut body = json!({"action": stop});
        if let Some(proof) = proof {
            body["proof"] = proof;
        }
        server.here("/api/action", body)
    };
    let refused = |proof| {
        let answer = order(proof);
        assert_eq!(answer.status, 403, "{}", answer.body);
        assert_eq!(answer.json()["message"], "confirm");
        assert!(!wants_to_stop(server.dir.path()));
    };
    // A quote moves nothing
    assert_eq!(server.here("/api/quote", stop.clone()).status, 200);
    refused(None);
    refused(Some(json!({"code": "wrong"})));
    let signed = json!({"passkey": proof(vectors::action())});
    // For another action, for another session, and without any challenge
    let other = actions::hash_of(&Action::Start);
    let this = actions::hash_of(&Action::Stop);
    server.expect(
        vectors::ACTION_CHALLENGE,
        Purpose::Action {
            session,
            action: other,
        },
    );
    refused(Some(signed.clone()));
    server.expect(
        vectors::ACTION_CHALLENGE,
        Purpose::Action {
            session: [0; 32],
            action: this,
        },
    );
    refused(Some(signed.clone()));
    server.expect(
        vectors::ACTION_CHALLENGE,
        Purpose::Action {
            session,
            action: this,
        },
    );
    assert_eq!(order(Some(signed.clone())).status, 202);
    assert!(wants_to_stop(server.dir.path()));
    set_stop_wish(server.dir.path(), false).unwrap();
    refused(Some(signed));
    assert_eq!(order(Some(json!({"code": code}))).status, 202);
    set_stop_wish(server.dir.path(), false).unwrap();
    // Wrong proofs count like wrong codes: there were four
    refused(Some(json!({"code": "wrong"})));
    assert_eq!(order(Some(json!({"code": "wrong"}))).status, 429);
    assert!(!wants_to_stop(server.dir.path()));
    assert_eq!(order(Some(json!({"code": code}))).status, 202);
}

#[test]
fn without_passkeys_a_session_is_enough() {
    let (server, code) = Server::with_passkey();
    let stop = json!({"action": {"kind": "stop"}});
    assert_eq!(server.here("/api/action", stop.clone()).status, 403);
    let remove = json!({"id": vectors::ID, "proof": {"code": code}});
    assert_eq!(server.here("/api/passkey/remove", remove).status, 204);
    assert_eq!(server.listed(HOST), json!([]));
    assert_eq!(server.here("/api/action", stop).status, 202);
}

/// Or whoever has stolen a session would remove the passkey first, and then need no proof.
#[test]
fn removing_a_passkey_needs_a_proof() {
    let (server, _) = Server::with_passkey();
    let session = server.session_hash();
    let signed = json!({"passkey": proof(vectors::action())});
    let remove = |proof: Option<&Value>| {
        let mut body = json!({"id": vectors::ID});
        if let Some(proof) = proof {
            body["proof"] = proof.clone();
        }
        server.here("/api/passkey/remove", body).status
    };
    assert_eq!(remove(None), 403);
    assert_eq!(remove(Some(&json!({"code": "wrong"}))), 403);
    // Signed for an action, and for the removal of another one
    let action = actions::hash_of(&Action::Stop);
    server.expect(
        vectors::ACTION_CHALLENGE,
        Purpose::Action { session, action },
    );
    assert_eq!(remove(Some(&signed)), 403);
    let of = |id: &str| Purpose::Remove {
        session,
        id: passkey::hash_of(id),
    };
    server.expect(vectors::ACTION_CHALLENGE, of("another"));
    assert_eq!(remove(Some(&signed)), 403);
    assert_eq!(server.listed(HOST)[0]["id"], vectors::ID);
    server.expect(vectors::ACTION_CHALLENGE, of(vectors::ID));
    assert_eq!(remove(Some(&signed)), 204);
    assert_eq!(server.listed(HOST), json!([]));
}

#[test]
fn challenges_are_handed_out_to_those_who_may_use_them() {
    let (mut server, code) = Server::with_passkey();
    // Or the browser would make a passkey that is refused only afterwards
    let wrong = json!({"for": "add", "code": "wrong"});
    let answer = server.here("/api/passkey/challenge", wrong);
    assert_eq!(answer.status, 422);
    assert_eq!(answer.json()["message"], "The login code is wrong.");
    let wanted = [
        json!({"for": "add", "code": code}),
        json!({"for": "action", "action": {"kind": "stop"}}),
        json!({"for": "remove", "id": vectors::ID}),
    ];
    for body in &wanted {
        let answer = server.here("/api/passkey/challenge", body.clone());
        assert_eq!(answer.status, 200, "{}", answer.body);
        let challenge = answer.json()["challenge"].as_str().unwrap().to_owned();
        assert_eq!(passkey::decode(&challenge).unwrap().len(), 32);
    }
    let cookie = std::mem::take(&mut server.cookie);
    for body in &wanted {
        assert_eq!(
            server.here("/api/passkey/challenge", body.clone()).status,
            401
        );
    }
    let remove = json!({"id": vectors::ID});
    assert_eq!(server.here("/api/passkey/remove", remove).status, 401);
    let login = json!({"for": "login"});
    assert_eq!(
        server.here("/api/passkey/challenge", login.clone()).status,
        200
    );
    let address = server.post_as("127.0.0.1:5476", "/api/passkey/challenge", &login);
    assert_eq!(address.status, 422);
    server.cookie = cookie;
    assert_eq!(server.listed(HOST)[0]["id"], vectors::ID);
}

#[test]
fn nothing_is_signed_with_a_higher_fee_than_the_one_shown() {
    let server = Server::logged_in(APPOINTED);
    let action = json!({"kind": "register", "amount": kisi(20), "commission": 5});
    let quote = server.post("/api/quote", &action);
    assert_eq!(quote.status, 200, "{}", quote.body);
    let fee = units(&quote.json()["fee"]);
    for shown in [None, Some((fee - 1).to_string())] {
        let mut order = json!({ "action": action });
        if let Some(shown) = shown {
            order["fee"] = json!(shown);
        }
        let answer = server.post("/api/action", &order);
        assert_eq!(answer.status, 409, "{}", answer.body);
        assert_eq!(answer.json()["message"], "fee");
        assert!(server.app.0.node.lock().waiting_ids().is_empty());
    }
    let order = json!({ "action": action, "fee": fee.to_string() });
    let answer = server.post("/api/action", &order);
    assert_eq!(answer.status, 202, "{}", answer.body);
}

#[test]
fn removing_a_passkey_ends_every_other_session() {
    let (mut server, code) = Server::with_passkey();
    let owner = server.cookie.clone();
    server.expect(vectors::LOGIN_CHALLENGE, Purpose::Login);
    let by_passkey = json!({ "passkey": proof(vectors::login()) });
    let other = cookie_of(&server.here("/api/login", by_passkey));
    let status = |server: &mut Server, cookie: &str| {
        server.cookie = cookie.to_owned();
        let headers = [("Host", HOST), ("Cookie", cookie)];
        server.raw("GET", "/api/state", &headers, "").status
    };
    // Nothing of that name is there, so nothing changes
    server.cookie = owner.clone();
    let body = json!({ "id": "unknown", "proof": { "code": code } });
    assert_eq!(server.here("/api/passkey/remove", body).status, 204);
    assert_eq!(status(&mut server, &other), 200);

    server.cookie = owner.clone();
    let body = json!({ "id": vectors::ID, "proof": { "code": code } });
    assert_eq!(server.here("/api/passkey/remove", body).status, 204);
    assert_eq!(status(&mut server, &other), 401);
    assert_eq!(status(&mut server, &owner), 200);
}
