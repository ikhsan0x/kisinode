//! News for clients: over a WebSocket as they happen (`eth_subscribe`), or whenever
//! somebody asks for them (`eth_newFilter`).

use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use kisi_chain::Storage;
use kisi_core::crypto::Hash;
use serde_json::{Value, json};

use super::{
    INVALID_PARAMS, LIMIT_EXCEEDED, RpcError, SERVER_ERROR,
    limit::household,
    methods::{Reply, block, logs_between},
    params::Params,
    views::{self, bytes},
};
use crate::{Node, random};

/// Forgotten if nobody asks for so long.
const KEPT: Duration = Duration::from_secs(300);
const MAX_FILTERS: usize = 1_000;
/// Of one visitor.
const MAX_FILTERS_EACH: usize = 50;
/// Blocks to go through at once, after a client was away or the node has caught up. The
/// node does nothing else meanwhile, so the rest comes with the next question.
const MAX_BLOCKS: u64 = 100;
/// Older ones are skipped.
const MAX_BEHIND: u64 = 1_000;

/// What somebody wants to hear about.
#[derive(Clone)]
pub enum Topic {
    /// The headers, or only their ids for those who ask.
    Blocks,
    /// With the filter as it came.
    Logs(Value),
    /// Everything about them, or only their ids.
    Waiting { full: bool },
}

/// A topic, and how much of it is known already.
#[derive(Clone)]
pub struct Watch {
    topic: Topic,
    height: u64,
    seen: BTreeSet<Hash>,
}

impl Watch {
    /// Starts with whatever comes next.
    pub fn new(node: &Node, topic: Topic) -> Result<Self, RpcError> {
        let topic = match topic {
            Topic::Logs(filter) => {
                // Now rather than later, when nobody would see the mistake
                logs_between(node, &filter, 1, 0)?;
                Topic::Logs(only_known(&filter))
            }
            topic => topic,
        };
        Ok(Self {
            topic,
            height: node.tip().height,
            seen: node.waiting_ids().into_iter().collect(),
        })
    }

    pub fn topic(&self) -> &Topic {
        &self.topic
    }

    /// Whether there were more blocks than the last news could tell.
    pub fn is_behind(&self, node: &Node) -> bool {
        self.height < node.tip().height
    }

    /// Everything since the last time, or the first part of it.
    pub fn news(&mut self, node: &Node, ids_only: bool) -> Result<Vec<Value>, RpcError> {
        let tip = node.tip().height;
        // A node that has started from a snapshot does not have the blocks before
        let first = (self.height + 1).max(tip.saturating_sub(MAX_BEHIND - 1));
        let tip = tip.min(first + MAX_BLOCKS - 1);
        let mut news = Vec::new();
        match &self.topic {
            Topic::Blocks => {
                for height in first..=tip {
                    let Some(header) = node.store().header(height)? else {
                        continue;
                    };
                    news.push(if ids_only {
                        bytes(&header.id())
                    } else {
                        let mut view = block(node, &header, false)?;
                        // Like geth, which only sends the header
                        if let Some(fields) = view.as_object_mut() {
                            fields.remove("transactions");
                            fields.remove("uncles");
                            fields.remove("size");
                        }
                        view
                    });
                }
            }
            Topic::Logs(filter) => {
                if first <= tip {
                    news = logs_between(node, filter, first, tip)?;
                }
            }
            Topic::Waiting { full } => {
                let waiting: BTreeSet<Hash> = node.waiting_ids().into_iter().collect();
                for id in waiting.difference(&self.seen) {
                    news.push(match node.waiting_transaction(id) {
                        Some(tx) if *full => views::transaction(&tx.body, None),
                        _ => bytes(id),
                    });
                }
                self.seen = waiting;
            }
        }
        self.height = tip;
        Ok(news)
    }
}

struct Filter {
    watch: Watch,
    asked: Instant,
    owner: IpAddr,
}

/// Filters of clients that ask from time to time.
#[derive(Default)]
pub struct Filters(Mutex<BTreeMap<u64, Filter>>);

/// The same, for one visitor.
pub struct OwnFilters<'a> {
    all: &'a Filters,
    owner: IpAddr,
}

impl Filters {
    pub fn of(&self, visitor: IpAddr) -> OwnFilters<'_> {
        OwnFilters {
            all: self,
            owner: household(visitor),
        }
    }
}

impl OwnFilters<'_> {
    /// `None` if this is not about filters.
    pub fn call(&self, node: &Node, method: &str, params: &Params<'_>) -> Option<Reply> {
        let topic = match method {
            "eth_newBlockFilter" => Topic::Blocks,
            "eth_newPendingTransactionFilter" => Topic::Waiting {
                full: params.0[0].as_bool().unwrap_or(false),
            },
            "eth_newFilter" => Topic::Logs(params.0[0].clone()),
            "eth_getFilterChanges" => return Some(self.changes(node, params)),
            "eth_uninstallFilter" => {
                let id = params.quantity(0);
                return Some(id.map(|id| self.lock().remove(&id).is_some().into()));
            }
            _ => return None,
        };
        Some(self.add(node, topic))
    }

    fn add(&self, node: &Node, topic: Topic) -> Reply {
        let watch = Watch::new(node, topic)?;
        let mut filters = self.lock();
        filters.retain(|_, filter| filter.asked.elapsed() < KEPT);
        let own = filters.values().filter(|filter| filter.owner == self.owner);
        if filters.len() >= MAX_FILTERS || own.count() >= MAX_FILTERS_EACH {
            let message = "there are too many filters, use eth_getLogs or a WebSocket";
            return Err(RpcError::new(LIMIT_EXCEEDED, message));
        }
        // Nobody should find those of others by counting
        let id = u64::from_le_bytes(random()) >> 1;
        let filter = Filter {
            watch,
            asked: Instant::now(),
            owner: self.owner,
        };
        filters.insert(id, filter);
        Ok(views::quantity(id))
    }

    fn changes(&self, node: &Node, params: &Params<'_>) -> Reply {
        let id = params.quantity(0)?;
        let mut filters = self.lock();
        let filter = filters.get_mut(&id).ok_or_else(unknown)?;
        filter.asked = Instant::now();
        Ok(filter.watch.news(node, true)?.into())
    }

    /// What to look for to answer `eth_getFilterLogs`.
    pub fn logs(&self, params: &Params<'_>) -> Reply {
        let id = params.quantity(0)?;
        match self.lock().get_mut(&id) {
            Some(filter) => {
                filter.asked = Instant::now();
                match &filter.watch.topic {
                    Topic::Logs(filter) => Ok(filter.clone()),
                    _ => Err(RpcError::new(SERVER_ERROR, "this filter has no logs")),
                }
            }
            None => Err(unknown()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Filter>> {
        // A mistake in one filter must not take away those of everybody
        self.all.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A filter without anything that has no meaning, because it stays in memory. What is left
/// of a valid one is short.
fn only_known(filter: &Value) -> Value {
    let mut known = json!({ "address": filter["address"], "topics": filter["topics"] });
    for name in ["fromBlock", "toBlock", "blockHash"] {
        // Long enough for every number and hash
        let value = filter[name].as_str().filter(|text| text.len() <= 100);
        if let Some(value) = value {
            known[name] = value.into();
        } else if filter[name].is_number() {
            known[name] = filter[name].clone();
        }
    }
    known
}

/// The words of geth, after which ethers makes a new one.
fn unknown() -> RpcError {
    RpcError::new(SERVER_ERROR, "filter not found")
}

/// Reads the parameters of `eth_subscribe`.
pub fn topic_of(params: &Params<'_>) -> Result<Topic, RpcError> {
    match params.0[0].as_str() {
        Some("newHeads") => Ok(Topic::Blocks),
        Some("logs") => {
            let filter = &params.0[1];
            let filter = if filter.is_null() { &json!({}) } else { filter };
            Ok(Topic::Logs(filter.clone()))
        }
        Some("newPendingTransactions") => Ok(Topic::Waiting {
            full: params.0[1].as_bool().unwrap_or(false),
        }),
        _ => Err(RpcError::new(
            INVALID_PARAMS,
            "expected newHeads, logs or newPendingTransactions",
        )),
    }
}
