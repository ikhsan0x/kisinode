//! JSON-RPC over a WebSocket, which also tells clients about news by itself.

use std::{net::IpAddr, time::Duration};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use kisi_chain::hex;
use serde_json::{Value, json};
use tokio::time::timeout;

use super::{
    Guard, INTERNAL_ERROR, LIMIT_EXCEEDED, RpcError, Server, answer, failure,
    filters::{Topic, Watch, topic_of},
    limit::Place,
    params::Params,
    sending,
};
use crate::random;

/// A visitor without any subscriptions has to say something from time to time.
const PING_EVERY: Duration = Duration::from_secs(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_SUBSCRIPTIONS: usize = 20;

struct Subscription {
    id: String,
    watch: Watch,
}

/// Serves one connection until either side closes it. `_place` is given back then.
pub async fn serve(socket: WebSocket, server: Server, visitor: IpAddr, _place: Option<Place>) {
    let (mut sink, mut stream) = socket.split();
    let mut changes = server.node.changes();
    let mut subscriptions: Vec<Subscription> = Vec::new();
    let mut ping = tokio::time::interval(PING_EVERY);
    let mut answered = true;
    loop {
        let messages = tokio::select! {
            message = stream.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    answered = true;
                    let text = text.as_str().as_bytes().to_vec();
                    let (server, before) = (server.clone(), std::mem::take(&mut subscriptions));
                    let work = move || respond(&server, visitor, &text, before);
                    let Ok((reply, after)) = tokio::task::spawn_blocking(work).await else {
                        break;
                    };
                    subscriptions = after;
                    vec![reply]
                }
                Some(Ok(Message::Pong(_) | Message::Ping(_))) => {
                    answered = true;
                    continue;
                }
                Some(Ok(Message::Binary(_) | Message::Close(_)) | Err(_)) | None => break,
            },
            changed = changes.changed(), if !subscriptions.is_empty() => {
                if changed.is_err() {
                    break;
                }
                let (server, before) = (server.clone(), std::mem::take(&mut subscriptions));
                let work = move || news(&server, visitor, before);
                let Ok((news, after)) = tokio::task::spawn_blocking(work).await else {
                    break;
                };
                subscriptions = after;
                news
            }
            _ = ping.tick() => {
                if !answered {
                    break;
                }
                answered = false;
                let sent = timeout(WRITE_TIMEOUT, sink.send(Message::Ping(Vec::new().into())));
                if !matches!(sent.await, Ok(Ok(()))) {
                    break;
                }
                continue;
            }
        };
        for message in messages {
            let message = message.to_string();
            if let Some(guard) = &server.guard {
                guard.charge(visitor, sending(&message));
            }
            let message = Message::Text(message.into());
            // Whoever reads too slowly must not fill up the memory of the node
            if !matches!(timeout(WRITE_TIMEOUT, sink.send(message)).await, Ok(Ok(()))) {
                return;
            }
        }
    }
    let _ = timeout(Duration::from_secs(1), sink.close()).await;
}

/// Answers one message, which may change the subscriptions of this connection.
fn respond(
    server: &Server,
    visitor: IpAddr,
    text: &[u8],
    mut subscriptions: Vec<Subscription>,
) -> (Value, Vec<Subscription>) {
    let guard = server.guard.as_ref();
    let mut pay = Guard::payer(guard, visitor);
    if let Err(error) = pay() {
        return (failure(&Value::Null, error), subscriptions);
    }
    let request: Value = serde_json::from_slice(text).unwrap_or_default();
    let params = Params(&request["params"]);
    let result = match request["method"].as_str() {
        Some("eth_subscribe") => subscribe(server, &params, &mut subscriptions),
        Some("eth_unsubscribe") => {
            let before = subscriptions.len();
            subscriptions.retain(|known| params.0[0] != known.id.as_str());
            Ok((subscriptions.len() < before).into())
        }
        _ => {
            let reply = answer(server, visitor, text, &mut pay);
            let _ = pay();
            return (reply, subscriptions);
        }
    };
    // Nothing else counts the time of the last request
    let _ = pay();
    let id = &request["id"];
    let reply = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => failure(id, error),
    };
    (reply, subscriptions)
}

fn subscribe(
    server: &Server,
    params: &Params<'_>,
    subscriptions: &mut Vec<Subscription>,
) -> Result<Value, RpcError> {
    if subscriptions.len() >= MAX_SUBSCRIPTIONS {
        let message = format!("a connection can have {MAX_SUBSCRIPTIONS} subscriptions at most");
        return Err(RpcError::new(LIMIT_EXCEEDED, message));
    }
    let topic = topic_of(params)?;
    let watch = Watch::new(&server.node.lock(), topic)?;
    let id = format!("0x{}", hex(&random::<16>()));
    let reply = id.as_str().into();
    subscriptions.push(Subscription { id, watch });
    Ok(reply)
}

/// What has happened since the last time, for every subscription.
fn news(
    server: &Server,
    visitor: IpAddr,
    mut subscriptions: Vec<Subscription>,
) -> (Vec<Value>, Vec<Subscription>) {
    let guard = server.guard.as_ref();
    let mut pay = Guard::payer(guard, visitor);
    let mut messages = Vec::new();
    'all: for Subscription { id, watch } in &mut subscriptions {
        // Many blocks at once come in parts, so that the node can go on in between
        loop {
            // Nothing is lost if the budget is used up. It comes together with the next block
            if pay().is_err() {
                break 'all;
            }
            let node = server.node.lock();
            match watch.news(&node, matches!(watch.topic(), Topic::Waiting { .. })) {
                Ok(news) => messages.extend(news.into_iter().map(|result| {
                    json!({
                        "jsonrpc": "2.0",
                        "method": "eth_subscription",
                        "params": { "subscription": id, "result": result },
                    })
                })),
                Err(error) if error.code == INTERNAL_ERROR => break 'all,
                Err(_) => break,
            }
            if !watch.is_behind(&node) {
                break;
            }
        }
    }
    let _ = pay();
    (messages, subscriptions)
}

/// So many connections can be open at the same time.
pub const MAX_CONNECTIONS: usize = 200;
/// The same for one visitor.
pub const MAX_CONNECTIONS_EACH: usize = 20;

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Instant};

    use super::*;

    #[test]
    fn every_request_is_paid() {
        let (server, guard) = super::super::tests::public();
        let visitor = IpAddr::from([10, 0, 0, 1]);
        let to = format!("0x{}", "11".repeat(20));
        // Code that jumps back to its start until its gas is used up
        let changes = json!({ &to: { "code": "0x5b5f56" } });
        let call =
            json!({ "id": 1, "method": "eth_call", "params": [{ "to": to }, "latest", changes] });
        let text = call.to_string();
        let asked = Instant::now();
        let mut done = 0;
        loop {
            let (reply, _) = respond(&server, visitor, text.as_bytes(), Vec::new());
            if reply["error"]["code"] == LIMIT_EXCEEDED {
                break;
            }
            done += 1;
            assert!(asked.elapsed() < Duration::from_secs(20), "{done} requests");
        }
        assert!(done > 0);
        assert!(!Arc::clone(&guard).may_ask(visitor));
    }
}
