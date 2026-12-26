//! Several calls at once, and small signatures. See kips/kip-2.md and kips/kip-3.md.

use kisi_core::{
    MAX_STEPS,
    crypto::OneTimeKeys,
    session::{Session, SessionAction, Target},
};

use super::*;

/// One of the calls that a page wants to make. The names are those of the views.
#[derive(Deserialize)]
struct CallRequest {
    /// Missing if `input` is the code of a new contract.
    to: Option<String>,
    /// In KISI.
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    input: String,
}

/// What a new session may do.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Permissions {
    /// Unix time in seconds.
    expires: u64,
    /// Most KISI that can be spent, fees included.
    limit: String,
    /// Whether KISI can be sent to anybody.
    payments: bool,
    targets: Vec<TargetView>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct TargetView {
    contract: String,
    /// The first four bytes of their input, in hexadecimal.
    functions: Vec<String>,
    /// Most tokens that can be sent, in hexadecimal. No limit if it is missing.
    tokens: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionView {
    /// Names the session of an account.
    number: u64,
    /// Key that the next transaction has to be signed with.
    next_key: u8,
    /// What is still allowed.
    #[serde(flatten)]
    left: Permissions,
}

/// How to sign some calls.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionQuote {
    number: u64,
    fee: String,
}

/// Keys of the session that was used last. Making them takes about a second.
pub(super) struct SessionKeys {
    number: u64,
    keys: OneTimeKeys,
}

#[wasm_bindgen]
impl WebNode {
    /// Signs and queues some calls, which succeed or fail together, and returns the id of
    /// the transaction. The next step spreads it. `calls` is a list of `CallRequest` as
    /// JSON. Opening the vault takes about a second. Needs 32 random bytes.
    pub fn send(
        &mut self,
        vault: &[u8],
        password: String,
        calls: &str,
        random: &[u8],
    ) -> Result<String, JsError> {
        self.sign_and_queue(vault, password, read_calls(calls)?, random)
    }

    /// What `send` would cost, or why a contract would refuse it.
    pub fn quote(&self, calls: &str) -> Result<String, JsError> {
        self.quote_action(read_calls(calls)?)
    }

    /// Number of the next transaction, which also names a session that it opens.
    #[wasm_bindgen(js_name = nextNonce)]
    pub fn next_nonce(&self) -> Result<f64, JsError> {
        Ok(self.pending()?.next_nonce as f64)
    }

    /// Opens a session with keys from `seed`, which must be 32 random bytes that are on
    /// the disk already. `request` is a `Permissions` as JSON.
    #[wasm_bindgen(js_name = openSession)]
    pub fn open_session(
        &mut self,
        vault: &[u8],
        password: String,
        request: &str,
        number: f64,
        seed: &[u8],
        random: &[u8],
    ) -> Result<String, JsError> {
        // The keys only fit to this number
        if self.next_nonce()? != number {
            return Err(fail("busy"));
        }
        let keys = OneTimeKeys::new(exactly(seed)?, self.address.as_bytes(), number as u64);
        let action = read_permissions(request)?.open(keys.root())?;
        let id = self.sign_and_queue(vault, password, action, random)?;
        self.session_keys = Some(SessionKeys {
            number: number as u64,
            keys,
        });
        Ok(id)
    }

    /// What opening it would cost.
    #[wasm_bindgen(js_name = quoteSession)]
    pub fn quote_session(&self, request: &str) -> Result<String, JsError> {
        if !self.node.is_extended() {
            return Err(fail("no_sessions"));
        }
        // The size does not depend on the keys
        self.quote_action(read_permissions(request)?.open(Default::default())?)
    }

    /// Ends a session before its time.
    #[wasm_bindgen(js_name = closeSession)]
    pub fn close_session(
        &mut self,
        vault: &[u8],
        password: String,
        number: f64,
        random: &[u8],
    ) -> Result<String, JsError> {
        let number = number as u64;
        let action = Action::Session(SessionAction::Close { number });
        self.sign_and_queue(vault, password, action, random)
    }

    /// All open sessions of the user, on whatever device their keys are.
    pub fn sessions(&self) -> Result<String, JsError> {
        let pending = self.pending()?;
        let open = pending.sessions.iter().filter_map(|session| {
            Some(SessionView {
                number: session.number,
                next_key: self.next_key(session, pending.next_nonce)?,
                left: Permissions::left(session),
            })
        });
        json(&open.collect::<Vec<_>>())
    }

    /// The first of these sessions that allows some calls, or `null`. Tells nothing
    /// about whether a contract would refuse them.
    #[wasm_bindgen(js_name = sessionFor)]
    pub fn session_for(&self, numbers: Vec<f64>, calls: &str) -> Result<String, JsError> {
        let action = read_calls(calls)?;
        let pending = self.pending()?;
        let Some(steps) = action.to_steps() else {
            return json(&None::<SessionQuote>);
        };
        let gas = self
            .node
            .gas_limit_for(self.address, &action, Witness::Session);
        let Ok(gas) = gas.map_err(call_error)? else {
            return json(&None::<SessionQuote>);
        };
        let most = self.fee()?.max.checked_mul(gas);
        let Some(cost) = most.and_then(|fee| fee.checked_add(action.value())) else {
            return json(&None::<SessionQuote>);
        };
        let fits = |number: &&f64| {
            let number = **number as u64;
            let mut sessions = pending.sessions.clone();
            let known = sessions.iter().find(|session| session.number == number);
            known.is_some_and(|session| self.next_key(session, pending.next_nonce).is_some())
                && sessions.spend(number, cost, &steps).is_ok()
        };
        let fee = self.price()?.checked_mul(gas).unwrap_or_default();
        json(&numbers.iter().find(fits).map(|number| SessionQuote {
            number: *number as u64,
            fee: fee.to_string(),
        }))
    }

    /// Signs some calls with the next key of a session, and returns the number of the
    /// key, the id and the transaction. **Nothing may be sent before the disk knows that
    /// this key is used for this id**, because two signatures with the same key give it
    /// away. Then `submit` takes the transaction.
    #[wasm_bindgen(js_name = signInSession)]
    pub fn sign_in_session(
        &mut self,
        number: f64,
        seed: &[u8],
        calls: &str,
    ) -> Result<Array, JsError> {
        let number = number as u64;
        let action = read_calls(calls)?;
        let gas = self
            .node
            .gas_limit_for(self.address, &action, Witness::Session);
        let fee = self.fee()?;
        let body = TransactionBody {
            chain_id: self.node.genesis().chain_id,
            nonce: self.pending()?.next_nonce,
            sender: self.address,
            gas_limit: gas.map_err(call_error)?.map_err(|_| fail("refused"))?,
            max_fee_per_gas: fee.max,
            max_tip_per_gas: fee.tip,
            action,
        };
        let id = body.id();
        let keys = match self.session_keys.take() {
            Some(known) if known.number == number => known.keys,
            _ => OneTimeKeys::new(exactly(seed)?, self.address.as_bytes(), number),
        };
        let key = body.nonce.checked_sub(number + 1);
        let tx = Transaction::sign_in_session(body, &keys, number);
        self.session_keys = Some(SessionKeys { number, keys });
        let (Some(key), Some(tx)) = (key, tx) else {
            return Err(fail("no_session"));
        };
        Ok(Array::of3(
            &JsValue::from(key as u32),
            &hex(&id).into(),
            &bytes_to_js(&tx.encode()),
        ))
    }

    /// Queues a signed transaction of this wallet, and returns its id.
    pub fn submit(&mut self, transaction: &[u8]) -> Result<String, JsError> {
        let tx = Transaction::decode(transaction).map_err(|_| fail("bad_input"))?;
        self.queue(tx)
    }
}

impl WebNode {
    /// The key for the next transaction, if the session has one left.
    fn next_key(&self, session: &Session, nonce: u64) -> Option<u8> {
        let genesis = self.node.genesis();
        let time = genesis.slot_time(self.node.next_slot());
        let key = nonce.checked_sub(session.number + 1)?;
        session.is_open(nonce, time).then_some(key as u8)
    }
}

impl Permissions {
    fn left(session: &Session) -> Self {
        Self {
            expires: session.expires,
            limit: session.left.to_string(),
            payments: session.payments,
            targets: session.targets.iter().map(TargetView::of).collect(),
        }
    }

    /// What a transaction that opens a session allows.
    pub(super) fn of(action: &Action) -> Option<Self> {
        match action {
            Action::Session(SessionAction::Open {
                expires,
                limit,
                payments,
                targets,
                ..
            }) => Some(Self {
                expires: *expires,
                limit: limit.to_string(),
                payments: *payments,
                targets: targets.iter().map(TargetView::of).collect(),
            }),
            _ => None,
        }
    }

    pub(crate) fn open(&self, root: [u8; 16]) -> Result<Action, JsError> {
        let targets = self.targets.iter().map(TargetView::read);
        Ok(Action::Session(SessionAction::Open {
            root,
            expires: self.expires,
            limit: self.limit.parse().map_err(|_| fail("bad_amount"))?,
            payments: self.payments,
            targets: targets.collect::<Result<_, _>>()?,
        }))
    }
}

impl TargetView {
    fn of(target: &Target) -> Self {
        Self {
            contract: target.contract.to_string(),
            functions: target.functions.iter().map(|name| hex(name)).collect(),
            tokens: target.tokens.map(|units| units_text(&units)),
        }
    }

    fn read(&self) -> Result<Target, JsError> {
        let bad = || fail("bad_input");
        let functions = self.functions.iter().map(|name| {
            let bytes = unhex_vec(name.trim_start_matches("0x"));
            bytes
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(bad)
        });
        let tokens = self.tokens.as_ref().map(|units| {
            let digits = units.trim_start_matches("0x");
            let bytes = unhex_vec(&format!("{digits:0>64}"));
            bytes
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or_else(bad)
        });
        Ok(Target {
            contract: wallet::parse_address(&self.contract)?,
            functions: functions.collect::<Result<_, _>>()?,
            tokens: tokens.transpose()?,
        })
    }
}

fn read_permissions(request: &str) -> Result<Permissions, JsError> {
    serde_json::from_str(request).map_err(|_| fail("bad_input"))
}

/// One call stays what it always was. Several of them need the upgrade.
pub(crate) fn read_calls(calls: &str) -> Result<Action, JsError> {
    let calls: Vec<CallRequest> = serde_json::from_str(calls).map_err(|_| fail("bad_input"))?;
    if !(1..=MAX_STEPS).contains(&calls.len()) {
        return Err(fail("bad_input"));
    }
    let is_batch = calls.len() > 1;
    let mut steps = Vec::new();
    for CallRequest { to, value, input } in calls {
        let value = value.as_deref().unwrap_or("0");
        let action = read_action(to, value, input.trim_start_matches("0x"))?;
        match action.to_steps() {
            Some(mut step) if is_batch => steps.append(&mut step),
            // A contract can only be created alone
            None if is_batch => return Err(fail("bad_input")),
            _ => return Ok(action),
        }
    }
    Ok(Action::Batch { steps })
}
