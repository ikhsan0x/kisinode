//! What a validator runs on, so that people know whom they trust with their stake. It
//! tells so itself, and nobody can check it. See kips/kip-9.md.

use kisi_core::Amount;

/// The number goes into the check-ins of the validator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Device {
    /// The program `kisinode`.
    Server = 1,
    /// A browser on a computer.
    Desktop = 2,
    /// A browser on a phone or a tablet.
    Phone = 3,
    /// The app for phones.
    App = 4,
}

impl Device {
    pub fn from_code(code: u8) -> Option<Self> {
        let all = [Self::Server, Self::Desktop, Self::Phone, Self::App];
        all.into_iter().find(|device| *device as u8 == code)
    }

    /// The highest price per gas of a check-in. It is free, so this never moves any money.
    /// But an account must be able to pay it, so somebody with nothing at all says nothing.
    pub(crate) fn as_price(self, gas_limit: u64, balance: Amount) -> Amount {
        let price = Amount::from_units(self as u128);
        match price.checked_mul(gas_limit) {
            Some(cost) if cost <= balance => price,
            _ => Amount::ZERO,
        }
    }
}
