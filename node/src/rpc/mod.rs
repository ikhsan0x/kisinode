//! JSON-RPC in the format of Ethereum nodes, so that its tools can read this chain.
//!
//! Transactions in the format of Ethereum are refused, because their signatures
//! are not safe from quantum computers. `kisi_sendTransaction` takes the native
//! ones instead. Messages are in English like those of all other nodes, since some
//! tools look for certain words in them.

mod debug;
mod filters;
pub(crate) mod limit;
pub(crate) mod listener;
mod methods;
mod params;
mod simulate;
mod socket;
#[cfg(test)]
mod tests;
mod views;

use std::{
    convert::Infallible,
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::Result;
use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{
        ConnectInfo, DefaultBodyLimit, State, WebSocketUpgrade,
        ws::rejection::WebSocketUpgradeRejection,
    },
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::stream;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::{SharedNode, network::address_in, shared::waited};
use filters::Filters;
use limit::{Limiter, Place, Places};
use listener::{Caller, PublicListener};

/// Room for a batch, or for the largest transaction as hexadecimal text.
const MAX_REQUEST_LEN: usize = 512 * 1024;
/// ethers sends up to this many at once.
const MAX_BATCH: usize = 100;
/// Requests of all visitors that may wait for the node at the same time.
const MAX_WAITING: usize = 32;
/// The same for one visitor. Browsers open six connections to a website.
const MAX_WAITING_EACH: usize = 8;
/// Length of all answers to one batch together. Whoever asks for more only gets the first
/// ones, because the whole answer has to fit into the memory of a small server.
const MAX_ANSWER_LEN: usize = 10_000_000;
/// Bytes of finished answers that may wait until visitors have taken them.
const MAX_UNSENT: usize = 120_000_000;
/// The same for one visitor. Enough for the longest answer, whose text can be twice as long
/// as what was counted.
const MAX_UNSENT_EACH: usize = 30_000_000;
/// An answer leaves in pieces of this length.
const PIECE: usize = 64 * 1024;
/// Time that sending one byte counts like, so that long answers use up a budget too.
const BYTE: Duration = Duration::from_nanos(50);

const PARSE_ERROR: i64 = -32_700;
const INVALID_REQUEST: i64 = -32_600;
const UNKNOWN_METHOD: i64 = -32_601;
const INVALID_PARAMS: i64 = -32_602;
const INTERNAL_ERROR: i64 = -32_603;
const SERVER_ERROR: i64 = -32_000;
/// Counts as the visitor if only programs on the same machine can ask.
const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const LIMIT_EXCEEDED: i64 = -32_005;
/// What geth answers if a contract refuses a call.
const REVERTED: i64 = 3;

#[derive(Debug)]
struct RpcError {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// Storage errors. The cause goes to the log of the node, not to the client.
impl From<anyhow::Error> for RpcError {
    fn from(error: anyhow::Error) -> Self {
        eprintln!("storage error: {error:?}");
        Self::new(INTERNAL_ERROR, "internal error")
    }
}

#[derive(Clone)]
struct Server {
    node: SharedNode,
    /// Only for visitors from the internet.
    guard: Option<Arc<Guard>>,
    filters: Arc<Filters>,
}

struct Guard {
    limiter: Mutex<Limiter>,
    waiting: Arc<Places>,
    /// For the bytes of answers that are on their way.
    unsent: Arc<Places>,
    /// For WebSockets, which stay open.
    connections: Arc<Places>,
    started: Instant,
    proxy_header: Option<HeaderName>,
}

/// For programs on the same machine, without any limits. Websites cannot read the
/// answers.
pub fn local_router(node: SharedNode) -> Router {
    Router::new()
        .route("/rpc", get(greet).post(answer_local))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_LEN))
        .with_state(Server {
            node,
            guard: None,
            filters: Arc::default(),
        })
}

/// Answers everybody, websites included, until the listener fails. If a proxy names
/// the real address of its visitors, it does so in `proxy_header`.
pub async fn serve_public(
    node: SharedNode,
    listener: TcpListener,
    proxy_header: Option<HeaderName>,
) -> Result<()> {
    let server = Server {
        node,
        guard: Some(Arc::new(Guard::new(proxy_header))),
        filters: Arc::default(),
    };
    serve(server, listener).await
}

async fn serve(server: Server, listener: TcpListener) -> Result<()> {
    let guard = server.guard.as_ref();
    let behind_proxy = guard.is_some_and(|guard| guard.proxy_header.is_some());
    let listener = PublicListener::new(listener, behind_proxy);
    let router = Router::new()
        .route("/", get(greet).post(answer_visitor).options(preflight))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_LEN))
        .with_state(server);
    let service = router.into_make_service_with_connect_info::<Caller>();
    Ok(axum::serve(listener, service).await?)
}

/// Opens a WebSocket, or tells people what this address is for.
async fn greet(
    State(server): State<Server>,
    connection: Option<Extension<ConnectInfo<Caller>>>,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let Ok(upgrade) = upgrade else {
        let text = "Kisinode JSON-RPC. Send requests with POST, or open a WebSocket. \
                    Guide: https://github.com/ikhsan0x/kisinode\n";
        return text.into_response();
    };
    let address = connection.map(|Extension(ConnectInfo(Caller(address)))| address.ip());
    let visitor = match (&server.guard, address) {
        (Some(guard), Some(address)) => guard.visitor(&headers, address),
        // Websites may open WebSockets to any computer, also to the one that they run on.
        // Nobody else sends this header
        (None, _) if is_website(&headers) => {
            return StatusCode::FORBIDDEN.into_response();
        }
        _ => LOCAL,
    };
    let place = match &server.guard {
        Some(guard) => match guard.connections.take(visitor) {
            Some(place) => Some(place),
            None => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
        None => None,
    };
    upgrade
        .max_message_size(MAX_REQUEST_LEN)
        .on_upgrade(move |socket| socket::serve(socket, server, visitor, place))
}

/// Whether a page of a website wants something. Extensions of the browser may ask, since the
/// user has installed them.
fn is_website(headers: &HeaderMap) -> bool {
    let origin = headers.get(header::ORIGIN);
    origin.is_some_and(|origin| {
        let origin = origin.as_bytes();
        !(origin.starts_with(b"chrome-extension://") || origin.starts_with(b"moz-extension://"))
    })
}

async fn answer_local(State(server): State<Server>, headers: HeaderMap, body: Bytes) -> Response {
    // They cannot read the answer, but it would use up the time of the node
    if is_website(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let reply = tokio::task::spawn_blocking(move || answer(&server, LOCAL, &body, || Ok(()))).await;
    match reply {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The place is given back once almost all of the answer has left.
fn json_response(text: String, place: Place) -> Response {
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        ),
        (header::CONTENT_LENGTH, HeaderValue::from(text.len())),
    ];
    let rest = (Bytes::from(text), place);
    let pieces = stream::unfold(rest, |(mut rest, place)| async move {
        let piece = rest.split_to(rest.len().min(PIECE));
        (!piece.is_empty()).then(|| (Ok::<_, Infallible>(piece), (rest, place)))
    });
    (headers, Body::from_stream(pieces)).into_response()
}

/// Lets websites use this node.
fn allow_websites(mut response: Response) -> Response {
    let any = HeaderValue::from_static("*");
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, any);
    response
}

async fn preflight() -> Response {
    let headers = [
        (header::ACCESS_CONTROL_ALLOW_METHODS, "POST, GET, OPTIONS"),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "*"),
        (header::ACCESS_CONTROL_MAX_AGE, "86400"),
    ];
    allow_websites((StatusCode::NO_CONTENT, headers).into_response())
}

async fn answer_visitor(
    State(server): State<Server>,
    ConnectInfo(Caller(address)): ConnectInfo<Caller>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(guard) = server.guard.clone() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let visitor = guard.visitor(&headers, address.ip());
    let too_much = |message: &str| {
        let reply = failure(&Value::Null, RpcError::new(LIMIT_EXCEEDED, message));
        allow_websites((StatusCode::TOO_MANY_REQUESTS, Json(reply)).into_response())
    };
    let Some(_place) = guard.waiting.take(visitor) else {
        return too_much("the node is busy, try again later");
    };
    if !guard.may_ask(visitor) {
        return too_much("rate limit exceeded, try again later");
    }
    let payer = Guard::payer(Some(&guard), visitor);
    let unsent = guard.unsent.clone();
    let reply = tokio::task::spawn_blocking(move || {
        let mut pay = payer;
        let reply = answer(&server, visitor, &body, &mut pay).to_string();
        let _ = pay();
        guard.charge(visitor, sending(&reply));
        reply
    });
    match reply.await {
        Ok(reply) => match unsent.take_many(visitor, reply.len()) {
            Some(place) => allow_websites(json_response(reply, place)),
            None => too_much("read the other answers first"),
        },
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

impl Guard {
    fn new(proxy_header: Option<HeaderName>) -> Self {
        Self {
            limiter: Mutex::new(Limiter::default()),
            waiting: Places::new(MAX_WAITING, MAX_WAITING_EACH),
            unsent: Places::new(MAX_UNSENT, MAX_UNSENT_EACH),
            connections: Places::new(socket::MAX_CONNECTIONS, socket::MAX_CONNECTIONS_EACH),
            started: Instant::now(),
            proxy_header,
        }
    }

    fn visitor(&self, headers: &HeaderMap, address: IpAddr) -> IpAddr {
        let named = self.proxy_header.as_ref();
        let named = named.and_then(|name| address_in(headers, name));
        named.unwrap_or(address)
    }

    /// Has to be called before every request, in the same thread, and pays for the one before
    /// it. Programs on
    /// the same machine pay nothing.
    fn payer(
        guard: Option<&Arc<Self>>,
        visitor: IpAddr,
    ) -> impl FnMut() -> Result<(), RpcError> + use<> {
        let guard = guard.cloned();
        let mut before: Option<(Instant, Duration)> = None;
        move || {
            let Some(guard) = &guard else {
                return Ok(());
            };
            if let Some((began, waited_before)) = before.replace((Instant::now(), waited())) {
                // Only the one who keeps others waiting pays for that time
                let waited = waited().saturating_sub(waited_before);
                guard.charge(visitor, began.elapsed().saturating_sub(waited));
            }
            if guard.may_ask(visitor) {
                Ok(())
            } else {
                let message = "rate limit exceeded, try again later";
                Err(RpcError::new(LIMIT_EXCEEDED, message))
            }
        }
    }

    fn may_ask(&self, visitor: IpAddr) -> bool {
        self.limiter().may_ask(visitor, self.started.elapsed())
    }

    fn charge(&self, visitor: IpAddr, spent: Duration) {
        let now = self.started.elapsed();
        self.limiter().charge(visitor, spent, now);
    }

    fn limiter(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.limiter.lock().expect("the limiter does not panic")
    }
}

/// What the length of an answer costs.
fn sending(reply: &str) -> Duration {
    BYTE * u32::try_from(reply.len()).unwrap_or(u32::MAX)
}

/// About the length of its text.
fn length_of(value: &Value) -> usize {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => 5,
        Value::String(text) => text.len() + 2,
        Value::Array(values) => values.iter().map(|value| length_of(value) + 1).sum(),
        Value::Object(fields) => {
            let fields = fields.iter();
            fields
                .map(|(name, value)| name.len() + length_of(value) + 4)
                .sum()
        }
    }
}

/// Answers one request or a batch. `may_go_on` decides before each request.
fn answer(
    server: &Server,
    visitor: IpAddr,
    body: &[u8],
    mut may_go_on: impl FnMut() -> Result<(), RpcError>,
) -> Value {
    let Ok(request) = serde_json::from_slice(body) else {
        let error = RpcError::new(PARSE_ERROR, "the request is not JSON");
        return failure(&Value::Null, error);
    };
    let mut total = 0;
    let filters = server.filters.of(visitor);
    let mut one = |request: &Value| {
        let id = &request["id"];
        let result = may_go_on().and_then(|()| {
            if total >= MAX_ANSWER_LEN {
                let message = "the answers to this batch are too long, ask for less at once";
                return Err(RpcError::new(LIMIT_EXCEEDED, message));
            }
            let method = request["method"].as_str();
            let method = method.ok_or(RpcError::new(INVALID_REQUEST, "the method is missing"))?;
            methods::call(&server.node, &filters, method, &request["params"])
        });
        let reply = match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => failure(id, error),
        };
        total += length_of(&reply);
        reply
    };
    match &request {
        Value::Array(batch) if batch.is_empty() || batch.len() > MAX_BATCH => {
            let message = format!("a batch must have 1 to {MAX_BATCH} requests");
            failure(&Value::Null, RpcError::new(INVALID_REQUEST, message))
        }
        Value::Array(batch) => batch.iter().map(one).collect(),
        request => one(request),
    }
}

fn failure(id: &Value, error: RpcError) -> Value {
    let mut details = json!({"code": error.code, "message": error.message});
    if let Some(data) = error.data {
        details["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": details})
}
