//! A page for the operator of a validator, to watch it and to manage its stake.
//!
//! It has its own port, on this machine only, and offers nothing of the API of the
//! node. Nobody can send KISI to another address or see a secret through it.

mod actions;
mod auth;
mod machine;
mod page;
mod passkey;
mod state;
#[cfg(test)]
mod tests;

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use kisi_core::{Amount, crypto::Hash, wallet::Account};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub use auth::{make_code, set_stop_wish, wants_to_stop, write_host};

use crate::{SharedNode, rpc::listener::PublicListener, unix_time};
use actions::{Action, Refusal};
use auth::{Auth, Denied, Host, Named};
use passkey::{Assertion, Challenges, Expected, Passkeys, Purpose, Registration};

/// The whole page in one file, so that the program needs nothing beside it.
const PAGE: &[u8] = include_bytes!("../../../dashboard/dist/index.html");
/// No request of the page comes near this.
const MAX_REQUEST_LEN: usize = 4 * 1024;
/// Of browsers at the same time.
const MAX_CONNECTIONS: usize = 50;
/// Several open tabs do not read everything several times.
const CACHE: Duration = Duration::from_secs(2);

#[derive(Clone)]
struct App(Arc<Inner>);

struct Inner {
    node: SharedNode,
    dir: PathBuf,
    /// The wallet of the validator, if the node has one.
    account: Option<Account>,
    auth: Auth,
    passkeys: Passkeys,
    challenges: Challenges,
    policy: HeaderValue,
    /// Locked before the node, never while the node is locked.
    cache: Mutex<Option<(Instant, Arc<state::Dashboard>)>>,
    /// Locked after the node, if both are.
    last: Mutex<Option<actions::Last>>,
    machine: Mutex<machine::Sampler>,
}

impl App {
    fn new(node: SharedNode, dir: PathBuf, account: Option<Account>) -> Result<Self> {
        let page = std::str::from_utf8(PAGE).context("the page of the dashboard is damaged")?;
        let policy = HeaderValue::from_str(&page::security_policy(page))?;
        Ok(Self(Arc::new(Inner {
            node,
            auth: Auth::new(dir.clone()),
            passkeys: Passkeys::new(dir.clone()),
            challenges: Challenges::default(),
            machine: Mutex::new(machine::Sampler::new(dir.clone())),
            dir,
            account,
            policy,
            cache: Mutex::default(),
            last: Mutex::default(),
        })))
    }
}

/// What these locks protect is replaced as a whole, so a panic leaves nothing half done.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Serves the dashboard until the program ends. Run it as a task of its own: whatever
/// goes wrong here must not stop the node.
pub async fn serve(node: SharedNode, dir: PathBuf, account: Option<Account>, address: SocketAddr) {
    let result: Result<()> = async {
        let listener = tokio::net::TcpListener::bind(address).await;
        let listener = listener.with_context(|| format!("cannot use the address {address}"))?;
        let address = listener.local_addr()?;
        let has_code = auth::has_code(&dir);
        let hint = dir.display().to_string();
        let app = App::new(node, dir, account)?;
        println!("Dashboard: http://{address}");
        if !has_code {
            println!("To log in there, make a code with: kisinode dashboard code {hint}");
        }
        // Here are only the operator and a proxy, and the node needs the other files
        let listener = PublicListener::with_room_for(MAX_CONNECTIONS, listener);
        Ok(axum::serve(listener, router(app)).await?)
    }
    .await;
    if let Err(error) = result {
        eprintln!("The dashboard does not run: {error:#}. The node goes on without it.");
    }
}

fn router(app: App) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/state", get(read_state))
        .route("/api/quote", post(quote))
        .route("/api/action", post(act))
        .route("/api/passkey/challenge", post(challenge))
        .route("/api/passkey/add", post(add_passkey))
        .route("/api/passkey/remove", post(remove_passkey))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_LEN))
        // Around everything, so that also refusals carry the headers
        .layer(middleware::from_fn_with_state(app.clone(), protect))
        .with_state(app)
}

async fn protect(State(app): State<App>, request: Request, next: Next) -> Response {
    let mut response = match refusal(&app, &request) {
        Some(status) => status.into_response(),
        None => next.run(request).await,
    };
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, app.0.policy.clone());
    let fixed = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Why a request is turned away before anything looks at it.
fn refusal(app: &App, request: &Request) -> Option<StatusCode> {
    let headers = request.headers();
    // A website could point its own name at this machine, so only known names count
    let Some(Named { host, .. }) = auth::host_of(headers, &app.0.dir) else {
        return Some(StatusCode::MISDIRECTED_REQUEST);
    };
    let changes = !matches!(*request.method(), Method::GET | Method::HEAD);
    // Other websites may send requests here, but cannot fake these two
    (changes && !(auth::is_same_origin(headers, host) && is_json(headers)))
        .then_some(StatusCode::FORBIDDEN)
}

fn is_json(headers: &HeaderMap) -> bool {
    let value = headers.get(header::CONTENT_TYPE);
    let value = value.and_then(|value| value.to_str().ok()).unwrap_or("");
    let essence = value.split(';').next().unwrap_or("");
    essence.trim().eq_ignore_ascii_case("application/json")
}

async fn index() -> Response {
    let kind = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];
    (kind, PAGE).into_response()
}

/// How somebody shows who they are.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Proof {
    Code(String),
    Passkey(Assertion),
}

fn read<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, Response> {
    let value = serde_json::from_slice(body);
    value.map_err(|_| StatusCode::BAD_REQUEST.into_response())
}

/// The name of a request, which [`protect`] has checked already.
fn named<'a>(app: &App, headers: &'a HeaderMap) -> Result<Named<'a>, Response> {
    let named = auth::host_of(headers, &app.0.dir);
    named.ok_or_else(|| StatusCode::MISDIRECTED_REQUEST.into_response())
}

/// The session of somebody who has logged in.
fn session(app: &App, headers: &HeaderMap) -> Result<Hash, Response> {
    let named = named(app, headers)?;
    let session = app.0.auth.session(headers, &named.name, Instant::now());
    session.ok_or_else(|| StatusCode::UNAUTHORIZED.into_response())
}

/// Whether the assertion signs a challenge that was made for `purpose`, with a
/// passkey of this name.
fn is_signed(
    app: &App,
    named: &Named,
    purpose: Purpose,
    assertion: &Assertion,
    code: &Hash,
) -> bool {
    let Ok(challenge) = passkey::challenge_of(&assertion.client_data) else {
        return false;
    };
    let (challenges, now) = (&app.0.challenges, Instant::now());
    if !named.takes_passkeys() || !challenges.take(&challenge, purpose, &named.name, now) {
        return false;
    }
    let expected = Expected {
        challenge,
        origin: named.origin(),
        name: named.name.clone(),
    };
    let is_right = app.0.passkeys.check(code, assertion, &expected).is_ok();
    if is_right && purpose == Purpose::Login {
        challenges.use_up(&challenge, now);
    }
    is_right
}

async fn login(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let done = || {
        let proof: Proof = read(&body)?;
        let named = named(&app, &headers)?;
        let now = Instant::now();
        let code = app.0.auth.attempt(now, |code| {
            let right = match &proof {
                Proof::Code(typed) => auth::is_same(code, &auth::code_hash(typed)),
                Proof::Passkey(assertion) => {
                    is_signed(&app, &named, Purpose::Login, assertion, code)
                }
            };
            right.then_some(*code)
        });
        let code = code.map_err(|denied| match denied {
            Denied::Wrong => StatusCode::UNAUTHORIZED.into_response(),
            Denied::TooMany => StatusCode::TOO_MANY_REQUESTS.into_response(),
        })?;
        let token = app.0.auth.open_session(code, &named.name, now);
        let cookie = auth::cookie(&token, named.kind == Host::Public);
        let headers = [
            (header::SET_COOKIE, cookie),
            (
                HeaderName::from_static(auth::PAGE_HEADER),
                app.0.auth.page_secret(&token),
            ),
        ];
        Ok((StatusCode::NO_CONTENT, headers))
    };
    let done: Result<_, Response> = done();
    done.into_response()
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Response {
    app.0.auth.logout(&headers);
    let cookie = auth::cookie("", false) + "; Max-Age=0";
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
}

/// Runs `work` where it may block.
async fn blocking<T: Send + 'static>(
    app: App,
    work: impl FnOnce(&App) -> Result<T, Refusal> + Send + 'static,
) -> Result<T, Response> {
    let done = tokio::task::spawn_blocking(move || work(&app)).await;
    done.unwrap_or(Err(Refusal::Internal))
        .map_err(IntoResponse::into_response)
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Message(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
            Self::Busy => {
                let message = "Another action still waits for a block.".into();
                (StatusCode::CONFLICT, message)
            }
            Self::Confirm => (StatusCode::FORBIDDEN, "confirm".into()),
            // The page says it in the language of the operator, and asks again
            Self::Dearer => (StatusCode::CONFLICT, "fee".into()),
            Self::TooMany => {
                let message = "Too many wrong tries. Wait a minute.".into();
                (StatusCode::TOO_MANY_REQUESTS, message)
            }
            Self::Internal => {
                let message = "Something went wrong inside the node.".into();
                (StatusCode::INTERNAL_SERVER_ERROR, message)
            }
        };
        (status, Json(json!({ "message": message }))).into_response()
    }
}

/// The passkeys of this name, or `None` where there can be none.
fn passkeys_of(app: &App, named: &Named) -> Option<Vec<passkey::Passkey>> {
    let code = auth::stored_code(&app.0.dir)?;
    let takes = named.takes_passkeys();
    takes.then(|| app.0.passkeys.list(&code, &named.name))
}

#[derive(Serialize)]
struct Listed {
    id: String,
    name: String,
    added: u64,
}

/// The state, and what depends on the name under which it is asked for.
#[derive(Serialize)]
struct Reply<'a> {
    #[serde(flatten)]
    state: &'a state::Dashboard,
    passkeys: Option<Vec<Listed>>,
}

async fn read_state(State(app): State<App>, headers: HeaderMap) -> Response {
    if let Err(response) = session(&app, &headers) {
        return response;
    }
    let passkeys = match named(&app, &headers) {
        Ok(named) => passkeys_of(&app, &named),
        Err(response) => return response,
    };
    let passkeys = passkeys.map(|keys| {
        let listed = keys.into_iter().map(|key| Listed {
            id: key.id,
            name: key.name,
            added: key.added,
        });
        listed.collect()
    });
    let state = blocking(app, |app| {
        let mut cache = lock(&app.0.cache);
        if let Some((read, state)) = &*cache
            && read.elapsed() < CACHE
        {
            return Ok(state.clone());
        }
        let state = Arc::new(state::read(app)?);
        *cache = Some((Instant::now(), state.clone()));
        Ok(state)
    });
    match state.await {
        Ok(state) => Json(Reply {
            state: &state,
            passkeys,
        })
        .into_response(),
        Err(response) => response,
    }
}

fn parse(body: &[u8]) -> Result<Action, Refusal> {
    let action = serde_json::from_slice(body);
    action.map_err(|_| Refusal::Message("This is not an action.".into()))
}

async fn quote(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(response) = session(&app, &headers) {
        return response;
    }
    let fee = blocking(app, move |app| actions::quote(app, parse(&body)?));
    match fee.await {
        Ok(fee) => Json(json!({ "fee": fee.units().to_string() })).into_response(),
        Err(response) => response,
    }
}

#[derive(Deserialize)]
struct Order {
    action: Action,
    proof: Option<Proof>,
    /// The highest fee that the operator has seen, in the smallest unit.
    fee: Option<String>,
}

/// Once there is a passkey for this name, a session alone must not move the stake, and
/// not remove the passkey either, or it could move the stake afterwards.
fn confirm(
    app: &App,
    named: &Named,
    purpose: Purpose,
    proof: Option<Proof>,
) -> Result<(), Refusal> {
    if passkeys_of(app, named).is_none_or(|keys| keys.is_empty()) {
        return Ok(());
    }
    let proof = proof.ok_or(Refusal::Confirm)?;
    let checked = app.0.auth.attempt(Instant::now(), |code| {
        let right = match &proof {
            Proof::Code(typed) => auth::is_same(code, &auth::code_hash(typed)),
            Proof::Passkey(assertion) => is_signed(app, named, purpose, assertion, code),
        };
        right.then_some(())
    });
    checked.map_err(|denied| match denied {
        Denied::Wrong => Refusal::Confirm,
        Denied::TooMany => Refusal::TooMany,
    })
}

async fn act(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let session = match session(&app, &headers) {
        Ok(session) => session,
        Err(response) => return response,
    };
    let done = blocking(app, move |app| {
        let order = serde_json::from_slice::<Order>(&body);
        let Order { action, proof, fee } =
            order.map_err(|_| Refusal::Message("This is not an action.".into()))?;
        // Without one, nothing that costs a fee is sent
        let shown = fee.as_deref().map(actions::units).transpose()?;
        let named = auth::host_of(&headers, &app.0.dir).ok_or(Refusal::Internal)?;
        let purpose = Purpose::Action {
            session,
            action: actions::hash_of(&action),
        };
        confirm(app, &named, purpose, proof)?;
        actions::act(app, action, shown.unwrap_or(Amount::ZERO))?;
        // The next state shows what has just happened
        *lock(&app.0.cache) = None;
        Ok(())
    });
    match done.await {
        Ok(()) => (StatusCode::ACCEPTED, Json(json!({}))).into_response(),
        Err(response) => response,
    }
}

#[derive(Deserialize)]
#[serde(tag = "for", rename_all = "lowercase")]
enum Wanted {
    Login,
    /// Checked before the browser makes a passkey. One that is refused only afterwards
    /// would stay on the device, and be offered at the next login.
    Add {
        code: String,
    },
    Action {
        action: Action,
    },
    Remove {
        id: String,
    },
}

fn refused(message: &str) -> Response {
    Refusal::Message(message.into()).into_response()
}

/// A stolen session must not be able to add a passkey of its own.
fn check_code(app: &App, code: &str) -> Result<Hash, Response> {
    let checked = app.0.auth.check_code(code, Instant::now());
    checked.map_err(|denied| match denied {
        Denied::Wrong => refused("The login code is wrong."),
        Denied::TooMany => Refusal::TooMany.into_response(),
    })
}

async fn challenge(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let done = || {
        let wanted: Wanted = read(&body)?;
        let named = named(&app, &headers)?;
        let purpose = match wanted {
            Wanted::Login => Purpose::Login,
            Wanted::Add { code } => {
                let session = session(&app, &headers)?;
                check_code(&app, &code)?;
                Purpose::Add { session }
            }
            Wanted::Action { action } => Purpose::Action {
                session: session(&app, &headers)?,
                action: actions::hash_of(&action),
            },
            Wanted::Remove { id } => Purpose::Remove {
                session: session(&app, &headers)?,
                id: passkey::hash_of(&id),
            },
        };
        if !named.takes_passkeys() {
            return Err(refused(
                "Passkeys need a name: open the dashboard as localhost.",
            ));
        }
        let challenges = &app.0.challenges;
        let challenge = challenges.make(purpose, &named.name, Instant::now());
        Ok(Json(json!({ "challenge": passkey::encode(&challenge) })))
    };
    let done: Result<_, Response> = done();
    done.into_response()
}

#[derive(Deserialize)]
struct NewPasskey {
    name: String,
    code: String,
    #[serde(flatten)]
    registration: Registration,
}

async fn add_passkey(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let done = || {
        let session = session(&app, &headers)?;
        let new: NewPasskey = read(&body)?;
        let named = named(&app, &headers)?;
        let now = Instant::now();
        let code = check_code(&app, &new.code)?;
        let wrong = || refused("This passkey could not be checked. Try again.");
        let challenge = passkey::challenge_of(&new.registration.client_data);
        let challenge = challenge.map_err(|_| wrong())?;
        let purpose = Purpose::Add { session };
        let challenges = &app.0.challenges;
        if !named.takes_passkeys() || !challenges.take(&challenge, purpose, &named.name, now) {
            return Err(wrong());
        }
        let expected = Expected {
            challenge,
            origin: named.origin(),
            name: named.name.clone(),
        };
        let key = passkey::verify_registration(&new.registration, &expected);
        let key = key.map_err(|_| wrong())?;
        let name = new.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(refused("Give the passkey a name of at most 64 characters."));
        }
        // Not whatever code there is now, which may be a new one to keep this one out
        let added = unix_time().as_secs();
        let stored = app.0.passkeys.add(&code, &named.name, name, &key, added);
        let stored = stored.map_err(|error| Refusal::from(error).into_response())?;
        stored.map_err(refused)?;
        Ok(StatusCode::NO_CONTENT)
    };
    let done: Result<_, Response> = done();
    done.into_response()
}

#[derive(Deserialize)]
struct Removed {
    id: String,
    proof: Option<Proof>,
}

async fn remove_passkey(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let done = || {
        let session = session(&app, &headers)?;
        let Removed { id, proof } = read(&body)?;
        let named = named(&app, &headers)?;
        let purpose = Purpose::Remove {
            session,
            id: passkey::hash_of(&id),
        };
        confirm(&app, &named, purpose, proof).map_err(IntoResponse::into_response)?;
        if let Some(code) = auth::stored_code(&app.0.dir) {
            let removed = app.0.passkeys.remove(&code, &named.name, &id);
            let removed = removed.map_err(|error| Refusal::from(error).into_response())?;
            // Whoever logged in with it must not stay, or have more rights than before
            if removed {
                app.0.auth.end_others(&session);
            }
        }
        Ok(StatusCode::NO_CONTENT)
    };
    let done: Result<_, Response> = done();
    done.into_response()
}
