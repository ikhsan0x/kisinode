//! Votes of validators, and the certificates that make blocks final.
//!
//! This module only defines and checks them. When to vote is decided in the crate
//! `kisi-consensus`. The rules are explained in docs/CONSENSUS.md.

use borsh::{BorshDeserialize, BorshSerialize};

use crate::{
    ValidatorSet,
    crypto::{Domain, Hash, PublicKey, SecretKey, Signature, tagged_hash},
};

/// The two rounds of voting in every slot.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum VoteKind {
    /// "This block is valid, and nothing keeps me from accepting it."
    Prevote = 0,
    /// "I saw enough prevotes, and will not accept any other block."
    Precommit = 1,
}

impl VoteKind {
    fn domain(self) -> Domain {
        match self {
            Self::Prevote => Domain::Prevote,
            Self::Precommit => Domain::Precommit,
        }
    }
}

/// What a vote or proposal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Ballot {
    /// Height of the block that is being decided.
    pub height: u64,
    /// When the vote was given. A block that was proposed again is older.
    pub slot: u64,
    /// Id of the block.
    pub block: Hash,
}

impl Ballot {
    /// `network` is the hash of the genesis. It keeps votes from being valid on
    /// another network that happens to use the same keys.
    fn message(&self, network: &Hash) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/ballot", &[network, &encoded])
    }

    /// Whether the owner of `key` cast this vote.
    pub(crate) fn is_signed_by(
        &self,
        kind: VoteKind,
        network: &Hash,
        key: &PublicKey,
        signature: &Signature,
    ) -> bool {
        key.verify(kind.domain(), &self.message(network), signature)
            .is_ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Vote {
    pub kind: VoteKind,
    pub ballot: Ballot,
    /// Number of the validator, see [`ValidatorSet`].
    pub validator: u16,
    pub signature: Signature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VoteError {
    #[error("there is no validator with this number")]
    UnknownValidator,
    #[error("a certificate has too few signatures, too many, or in the wrong order")]
    WrongSignatures,
    #[error("the signature of a validator is invalid")]
    InvalidSignature,
}

impl Vote {
    pub fn sign(
        kind: VoteKind,
        ballot: Ballot,
        network: &Hash,
        (validator, key): (u16, &SecretKey),
        randomness: &[u8; 32],
    ) -> Self {
        let signature = key.sign(kind.domain(), &ballot.message(network), randomness);
        Self {
            kind,
            ballot,
            validator,
            signature,
        }
    }

    pub fn verify(&self, network: &Hash, validators: &ValidatorSet) -> Result<(), VoteError> {
        let key = validators
            .key(self.validator)
            .ok_or(VoteError::UnknownValidator)?;
        self.ballot
            .is_signed_by(self.kind, network, key, &self.signature)
            .then_some(())
            .ok_or(VoteError::InvalidSignature)
    }
}

/// Votes of one kind for one block from validators with more than two thirds of the
/// weight.
///
/// Precommits make the block final, and with it all blocks before it. Prevotes
/// allow validators that are locked on another block to accept this one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Certificate {
    pub slot: u64,
    /// Sorted by the number of the validator. None of them could be left out.
    pub signatures: Vec<(u16, Signature)>,
}

impl Certificate {
    pub fn verify(
        &self,
        kind: VoteKind,
        (height, block): (u64, Hash),
        network: &Hash,
        validators: &ValidatorSet,
    ) -> Result<(), VoteError> {
        let mut pairs = self.signatures.windows(2);
        let sorted = pairs.all(|two| two[0].0 < two[1].0);
        let numbers = self.signatures.iter().map(|(number, _)| *number);
        if !sorted || !validators.weights().is_exact_majority(numbers) {
            return Err(VoteError::WrongSignatures);
        }
        let ballot = Ballot {
            height,
            slot: self.slot,
            block,
        };
        let message = ballot.message(network);
        for (validator, signature) in &self.signatures {
            let key = validators.key(*validator);
            key.ok_or(VoteError::UnknownValidator)?
                .verify(kind.domain(), &message, signature)
                .map_err(|_| VoteError::InvalidSignature)?;
        }
        Ok(())
    }

    /// Numbers of the validators that signed.
    pub fn signers(&self) -> impl Iterator<Item = u16> + '_ {
        self.signatures.iter().map(|(validator, _)| *validator)
    }
}

/// A validator's suggestion for the next block.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Proposal {
    pub ballot: Ballot,
    /// Set if the block was proposed before and won enough prevotes, but no
    /// decision. Proves it with those prevotes.
    pub polka: Option<Certificate>,
    pub signature: Signature,
}

impl Proposal {
    pub fn sign(
        ballot: Ballot,
        polka: Option<Certificate>,
        network: &Hash,
        key: &SecretKey,
        randomness: &[u8; 32],
    ) -> Self {
        let message = Self::message(&ballot, polka.as_ref(), network);
        Self {
            signature: key.sign(Domain::BlockProposal, &message, randomness),
            ballot,
            polka,
        }
    }

    fn message(ballot: &Ballot, polka: Option<&Certificate>, network: &Hash) -> Hash {
        let encoded = borsh::to_vec(&(ballot, polka.map(|polka| polka.slot)))
            .expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/proposal", &[network, &encoded])
    }

    /// Checks that the validator whose turn it was has made this proposal, and
    /// that the prevotes are real. Says nothing about the block itself.
    pub fn verify(&self, network: &Hash, validators: &ValidatorSet) -> Result<(), VoteError> {
        let ballot = &self.ballot;
        let message = Self::message(ballot, self.polka.as_ref(), network);
        validators
            .key(validators.proposer(ballot.slot))
            .ok_or(VoteError::UnknownValidator)?
            .verify(Domain::BlockProposal, &message, &self.signature)
            .map_err(|_| VoteError::InvalidSignature)?;
        if let Some(polka) = &self.polka {
            let block = (ballot.height, ballot.block);
            polka.verify(VoteKind::Prevote, block, network, validators)?;
        }
        Ok(())
    }
}
