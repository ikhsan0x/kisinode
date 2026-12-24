use std::{fmt, str::FromStr};

use borsh::{BorshDeserialize, BorshSerialize};

/// An amount of KISI, counted in the smallest unit: 10^-18 KISI, as in the EVM.
///
/// Reads and writes plain decimal KISI, such as `1.5`. Arithmetic is always
/// checked, since a silent overflow would create or destroy money.
#[derive(
    Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, BorshSerialize, BorshDeserialize,
)]
pub struct Amount(u128);

impl Amount {
    pub const DECIMALS: usize = 18;
    pub const ZERO: Self = Self(0);
    pub const ONE_KISI: Self = Self(10u128.pow(Self::DECIMALS as u32));
    /// One billion KISI.
    pub const TOTAL_SUPPLY: Self = Self(1_000_000_000 * Self::ONE_KISI.0);

    pub const fn from_units(units: u128) -> Self {
        Self(units)
    }

    pub const fn units(self) -> u128 {
        self.0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    pub fn checked_mul(self, factor: u64) -> Option<Self> {
        self.0.checked_mul(factor.into()).map(Self)
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let whole = self.0 / Self::ONE_KISI.0;
        let fraction = self.0 % Self::ONE_KISI.0;
        if fraction == 0 {
            return f.pad(&whole.to_string());
        }
        let fraction = format!("{fraction:0width$}", width = Self::DECIMALS);
        f.pad(&format!("{whole}.{}", fraction.trim_end_matches('0')))
    }
}

impl fmt::Debug for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self} KISI")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AmountError {
    #[error("not a plain decimal number")]
    NotANumber,
    #[error("more than 18 decimals")]
    TooPrecise,
    #[error("too large")]
    TooLarge,
}

impl FromStr for Amount {
    type Err = AmountError;

    /// Accepts digits with at most one point. Signs, exponents and thousands
    /// separators are refused, because guessing wrong would cost money.
    fn from_str(text: &str) -> Result<Self, AmountError> {
        let (whole, fraction) = match text.split_once('.') {
            Some((_, "")) => return Err(AmountError::NotANumber),
            Some(parts) => parts,
            None => (text, ""),
        };
        let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() || !digits(whole) || !digits(fraction) {
            return Err(AmountError::NotANumber);
        }
        if fraction.len() > Self::DECIMALS {
            return Err(AmountError::TooPrecise);
        }
        let units = format!("{whole}{fraction:0<width$}", width = Self::DECIMALS);
        // Only overflow is left as a possible reason to fail
        units.parse().map(Self).map_err(|_| AmountError::TooLarge)
    }
}
