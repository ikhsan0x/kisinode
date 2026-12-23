/// What a signature is for.
///
/// Each domain maps to a distinct FIPS 204 context string, so a signature made
/// for one purpose can never be replayed as another. A prevote, for example,
/// does not verify as a precommit even if the signed bytes are identical.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Domain {
    Transaction,
    BlockProposal,
    Prevote,
    Precommit,
}

impl Domain {
    pub const ALL: [Self; 4] = [
        Self::Transaction,
        Self::BlockProposal,
        Self::Prevote,
        Self::Precommit,
    ];

    /// Context bytes passed to ML-DSA. Changing any of these is a hard fork.
    pub const fn context(self) -> &'static [u8] {
        match self {
            Self::Transaction => b"KISI-v1/tx",
            Self::BlockProposal => b"KISI-v1/block",
            Self::Prevote => b"KISI-v1/prevote",
            Self::Precommit => b"KISI-v1/precommit",
        }
    }
}
