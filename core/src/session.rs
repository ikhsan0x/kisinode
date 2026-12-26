//! Sign once, then pay with small signatures for a while.
//!
//! A session is a set of 256 one-time keys that an account has allowed to act for it,
//! within limits that the ledger enforces: a time, an amount, and what may be called.
//! Whoever gets hold of these keys can do nothing beyond that. See kips/kip-3.md.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    Address, Amount, Step, Transaction,
    crypto::{Hash, OneTimeSignature, Root, SESSION_KEYS},
    evm::U256,
};

/// Sessions that one account can have at the same time.
pub const MAX_SESSIONS: usize = 4;
/// Contracts that one session can call, and functions for each of them.
pub const MAX_TARGETS: usize = 8;
/// Longest time in seconds: 7 days.
pub const MAX_DURATION: u64 = 7 * 24 * 60 * 60;

const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const TRANSFER_FROM: [u8; 4] = [0x23, 0xb8, 0x72, 0xdd];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];
const INCREASE_ALLOWANCE: [u8; 4] = [0x39, 0x50, 0x93, 0x51];
const SET_APPROVAL_FOR_ALL: [u8; 4] = [0xa2, 0x2c, 0xb4, 0x65];

/// A contract that a session may call.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Target {
    pub contract: Address,
    /// The first four bytes of the input. All functions if there are none, except for
    /// those that let others move tokens.
    pub functions: Vec<[u8; 4]>,
    /// Most tokens that the session can send or allow others to take, in their
    /// smallest unit and as a big-endian number. Without it, functions that do so have
    /// to be named above.
    pub tokens: Option<Hash>,
}

/// What an account does about its sessions.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum SessionAction {
    /// Allows the next 256 transactions to be signed with one-time keys.
    Open {
        root: Root,
        /// Unix time in seconds.
        expires: u64,
        /// Most KISI that can be spent, fees included.
        limit: Amount,
        /// Whether KISI can be sent to anybody.
        payments: bool,
        targets: Vec<Target>,
    } = 0,
    /// Ends the session with this number, see [`Session::number`].
    Close { number: u64 } = 1,
}

/// A session that is open.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Session {
    /// Number of the transaction that opened it. Its first key belongs to the
    /// transaction after that one, the second key to the next, and so on. So no key is
    /// ever used twice, whatever else the account does.
    pub number: u64,
    root: Root,
    pub expires: u64,
    /// KISI that can still be spent.
    pub left: Amount,
    pub payments: bool,
    pub targets: Vec<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SessionError {
    #[error("sessions are not supported yet")]
    NotSupported,
    #[error("there is no such session, or it is over")]
    NotOpen,
    #[error("a session can last at most 7 days, and has to end in the future")]
    WrongTime,
    #[error("an account can have at most {MAX_SESSIONS} sessions")]
    TooMany,
    #[error("a session can name at most {MAX_TARGETS} contracts, and as many functions of each")]
    TooManyTargets,
    #[error("a session cannot do this")]
    NotAllowed,
    #[error("the session has not enough KISI or tokens left")]
    LimitReached,
}

/// All sessions of one account, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Sessions(Vec<Session>);

impl Sessions {
    pub fn iter(&self) -> impl Iterator<Item = &Session> {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What transaction number `nonce` of the account does to its sessions at `time`.
    pub fn apply(
        &mut self,
        nonce: u64,
        time: u64,
        action: &SessionAction,
    ) -> Result<(), SessionError> {
        self.0.retain(|session| session.is_open(nonce, time));
        match action {
            SessionAction::Open {
                root,
                expires,
                limit,
                payments,
                targets,
            } => {
                let longest = time.saturating_add(MAX_DURATION);
                if !(time < *expires && *expires <= longest) {
                    return Err(SessionError::WrongTime);
                }
                let too_many = |target: &Target| target.functions.len() > MAX_TARGETS;
                if targets.len() > MAX_TARGETS || targets.iter().any(too_many) {
                    return Err(SessionError::TooManyTargets);
                }
                if self.0.len() >= MAX_SESSIONS {
                    return Err(SessionError::TooMany);
                }
                self.0.push(Session {
                    number: nonce,
                    root: *root,
                    expires: *expires,
                    left: *limit,
                    payments: *payments,
                    targets: targets.clone(),
                });
            }
            SessionAction::Close { number } => {
                let place = self.0.iter().position(|open| open.number == *number);
                self.0.remove(place.ok_or(SessionError::NotOpen)?);
            }
        }
        Ok(())
    }

    /// The session whose key has made this signature, if it is open. The signature
    /// itself is not checked.
    fn find(
        &self,
        nonce: u64,
        time: u64,
        signature: &OneTimeSignature,
    ) -> Result<&Session, SessionError> {
        let number = nonce.checked_sub(1 + u64::from(signature.index));
        let open = |session: &&Session| Some(session.number) == number;
        let session = self.0.iter().find(open);
        session
            .filter(|session| session.is_open(nonce, time))
            .ok_or(SessionError::NotOpen)
    }

    /// Takes the most that a transaction can cost from the limits of its session, as
    /// they were before. `None` if it is signed with the key of the account. The
    /// signature itself is not checked.
    pub fn charge(&mut self, tx: &Transaction, time: u64) -> Result<Option<Session>, SessionError> {
        let Some(signature) = tx.signature.in_session() else {
            return Ok(None);
        };
        let session = self.find(tx.body.nonce, time, signature)?.clone();
        let steps = tx.body.action.to_steps().ok_or(SessionError::NotAllowed)?;
        let cost = tx.body.max_cost().ok_or(SessionError::LimitReached)?;
        self.spend(session.number, cost, &steps)?;
        Ok(Some(session))
    }

    /// Takes what a transaction has spent from the limits of the session `number`.
    pub fn spend(&mut self, number: u64, cost: Amount, steps: &[Step]) -> Result<(), SessionError> {
        let open = |session: &&mut Session| session.number == number;
        let session = self.0.iter_mut().find(open).ok_or(SessionError::NotOpen)?;
        session.spend(cost, steps)
    }
}

impl Session {
    /// Whether it still has a key for transaction number `nonce` at this time.
    pub fn is_open(&self, nonce: u64, time: u64) -> bool {
        time < self.expires && nonce.saturating_sub(self.number) <= SESSION_KEYS as u64
    }

    pub(crate) fn root(&self) -> &Root {
        &self.root
    }

    /// Fails if any of the steps is not allowed, or if it is too much.
    fn spend(&mut self, cost: Amount, steps: &[Step]) -> Result<(), SessionError> {
        for step in steps {
            self.check(step)?;
        }
        let left = self.left.checked_sub(cost);
        self.left = left.ok_or(SessionError::LimitReached)?;
        Ok(())
    }

    fn check(&mut self, step: &Step) -> Result<(), SessionError> {
        if step.input.is_empty() && self.payments {
            return Ok(());
        }
        let function = step.input.first_chunk::<4>();
        let named = |target: &Target| function.is_some_and(|f| target.functions.contains(f));
        let mut targets = self.targets.iter_mut();
        let target = targets.find(|target| {
            target.contract == step.to && (target.functions.is_empty() || named(target))
        });
        let target = target.ok_or(SessionError::NotAllowed)?;

        // Which argument says how many tokens
        let place = match function {
            Some(&TRANSFER | &APPROVE | &INCREASE_ALLOWANCE) => 1,
            Some(&TRANSFER_FROM) => 2,
            Some(&SET_APPROVAL_FOR_ALL) if !named(target) => return Err(SessionError::NotAllowed),
            _ => return Ok(()),
        };
        let is_named = named(target);
        match &mut target.tokens {
            Some(tokens) => {
                let from = 4 + 32 * place;
                let amount = step.input.get(from..from + 32);
                let amount = U256::from_be_slice(amount.ok_or(SessionError::NotAllowed)?);
                let left = U256::from_be_bytes(*tokens).checked_sub(amount);
                *tokens = left.ok_or(SessionError::LimitReached)?.to_be_bytes();
                Ok(())
            }
            None if is_named => Ok(()),
            None => Err(SessionError::NotAllowed),
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    const TOKEN: Address = Address::from_bytes([1; 20]);
    const OTHER: Address = Address::from_bytes([2; 20]);

    fn open(payments: bool, targets: Vec<Target>) -> SessionAction {
        SessionAction::Open {
            root: [0; 16],
            expires: 1_000,
            limit: Amount::from_units(100),
            payments,
            targets,
        }
    }

    fn session(payments: bool, targets: Vec<Target>) -> Session {
        let mut sessions = Sessions::default();
        sessions.apply(5, 0, &open(payments, targets)).unwrap();
        sessions.0.remove(0)
    }

    fn step(to: Address, function: Option<[u8; 4]>, words: &[u8]) -> Step {
        let mut input = function.map(Vec::from).unwrap_or_default();
        for word in words {
            input.extend([0; 31]);
            input.push(*word);
        }
        Step {
            to,
            value: Amount::ZERO,
            input,
        }
    }

    fn target(functions: &[[u8; 4]], tokens: Option<u8>) -> Target {
        let tokens = tokens.map(|n| {
            let mut word = [0; 32];
            word[31] = n;
            word
        });
        Target {
            contract: TOKEN,
            functions: functions.to_vec(),
            tokens,
        }
    }

    #[test]
    fn limits_of_time_and_number() {
        let mut sessions = Sessions::default();
        let mut try_open = |nonce, time| sessions.apply(nonce, time, &open(true, vec![]));
        assert_eq!(try_open(0, 1_000), Err(SessionError::WrongTime));
        for nonce in 0..MAX_SESSIONS as u64 {
            assert_eq!(try_open(nonce, 10), Ok(()));
        }
        assert_eq!(try_open(4, 10), Err(SessionError::TooMany));
        // The first one has used up its last key with transaction 256
        assert_eq!(try_open(256, 10), Err(SessionError::TooMany));
        assert_eq!(try_open(257, 10), Ok(()));
        let far = SessionAction::Open {
            root: [0; 16],
            expires: MAX_DURATION + 1,
            limit: Amount::ZERO,
            payments: false,
            targets: vec![],
        };
        let mut fresh = Sessions::default();
        assert_eq!(fresh.apply(0, 0, &far), Err(SessionError::WrongTime));
        assert_eq!(fresh.apply(0, 1, &far), Ok(()));
        let close = |number| SessionAction::Close { number };
        assert_eq!(fresh.apply(1, 1, &close(1)), Err(SessionError::NotOpen));
        assert_eq!(fresh.apply(1, 1, &close(0)), Ok(()));
        assert!(fresh.is_empty());
        let many = vec![target(&[], None); MAX_TARGETS + 1];
        let refused = Err(SessionError::TooManyTargets);
        assert_eq!(fresh.apply(2, 1, &open(true, many)), refused);
        let many = vec![target(&[TRANSFER; MAX_TARGETS + 1], None)];
        assert_eq!(fresh.apply(2, 1, &open(true, many)), refused);
    }

    #[test]
    fn a_session_spends_no_more_than_allowed() {
        let mut session = session(true, vec![]);
        let pay = [step(OTHER, None, &[])];
        let cost = Amount::from_units;
        assert_eq!(session.spend(cost(60), &pay), Ok(()));
        assert_eq!(
            session.spend(cost(41), &pay),
            Err(SessionError::LimitReached)
        );
        assert_eq!(session.spend(cost(40), &pay), Ok(()));
        assert_eq!(session.left, Amount::ZERO);
    }

    #[test]
    fn only_named_contracts_and_functions() {
        let zero = Amount::ZERO;
        let refused = Err(SessionError::NotAllowed);
        let play = [1, 2, 3, 4];
        let mut any = session(false, vec![target(&[], None)]);
        assert_eq!(any.spend(zero, &[step(TOKEN, Some(play), &[])]), Ok(()));
        assert_eq!(any.spend(zero, &[step(TOKEN, None, &[])]), Ok(()));
        assert_eq!(any.spend(zero, &[step(OTHER, Some(play), &[])]), refused);
        assert_eq!(any.spend(zero, &[step(OTHER, None, &[])]), refused);

        let mut one = session(true, vec![target(&[play], None)]);
        assert_eq!(one.spend(zero, &[step(TOKEN, Some(play), &[])]), Ok(()));
        assert_eq!(
            one.spend(zero, &[step(TOKEN, Some([1, 2, 3, 5]), &[])]),
            refused
        );
        // Three bytes are no function, and not a payment either
        let mut short = step(TOKEN, None, &[]);
        short.input = vec![1, 2, 3];
        assert_eq!(one.spend(zero, &[short]), refused);
        // One step that is not allowed is enough
        let both = [step(TOKEN, Some(play), &[]), step(OTHER, Some(play), &[])];
        assert_eq!(one.spend(zero, &both), refused);
    }

    #[test]
    fn tokens_move_only_with_a_limit_or_by_name() {
        let zero = Amount::ZERO;
        let refused = Err(SessionError::NotAllowed);
        let moves = [
            step(TOKEN, Some(TRANSFER), &[9, 5]),
            step(TOKEN, Some(APPROVE), &[9, 5]),
            step(TOKEN, Some(INCREASE_ALLOWANCE), &[9, 5]),
            step(TOKEN, Some(TRANSFER_FROM), &[9, 9, 5]),
        ];
        let all = step(TOKEN, Some(SET_APPROVAL_FOR_ALL), &[9, 1]);
        for step in moves.iter().chain([&all]) {
            let mut any = session(true, vec![target(&[], None)]);
            assert_eq!(any.spend(zero, std::slice::from_ref(step)), refused);
            let function = *step.input.first_chunk().unwrap();
            let mut named = session(true, vec![target(&[function], None)]);
            assert_eq!(named.spend(zero, std::slice::from_ref(step)), Ok(()));
        }
        let mut limited = session(true, vec![target(&[], Some(19))]);
        for step in &moves[..3] {
            assert_eq!(limited.spend(zero, std::slice::from_ref(step)), Ok(()));
        }
        let reached = Err(SessionError::LimitReached);
        assert_eq!(limited.spend(zero, &moves[3..]), reached);
        assert_eq!(limited.spend(zero, &[all]), refused);
        // Without an amount, nobody knows how much it is
        let mut cut = moves[0].clone();
        cut.input.truncate(67);
        assert_eq!(limited.spend(zero, &[cut]), refused);
    }

    #[test]
    fn the_key_belongs_to_the_number_of_the_transaction() {
        let mut sessions = Sessions::default();
        sessions.apply(5, 0, &open(true, vec![])).unwrap();
        let keys = crate::crypto::OneTimeKeys::new([1; 32], &[0; 20], 5);
        let mut signature = keys.sign(0, &[0; 32]);
        assert_eq!(sessions.find(6, 0, &signature).unwrap().number, 5);
        let over = Err(SessionError::NotOpen);
        assert_eq!(sessions.find(7, 0, &signature).map(|s| s.number), over);
        assert_eq!(sessions.find(0, 0, &signature).map(|s| s.number), over);
        assert_eq!(sessions.find(6, 1_000, &signature).map(|s| s.number), over);
        signature.index = 255;
        assert_eq!(sessions.find(261, 0, &signature).unwrap().number, 5);
    }
}
