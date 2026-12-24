//! Error messages for users, in Indonesian. The errors themselves are written in
//! English for developers.

use kisi_chain::{PoolError, SubmitError};
use kisi_core::{
    AddressError, AmountError, TransactionError,
    evm::{MAX_CALL_GAS, MAX_INIT_CODE_LEN},
    ledger::InvalidTransaction,
};

pub trait Explain {
    fn explain(&self) -> String;
}

impl Explain for SubmitError {
    fn explain(&self) -> String {
        match self {
            Self::Invalid(error) => error.explain(),
            Self::TooLargeForBlock => "Transaksi terlalu besar untuk satu blok.".into(),
            Self::Pool(error) => error.explain(),
            Self::Storage(_) => "Node gagal membaca datanya sendiri.".into(),
        }
    }
}

impl Explain for InvalidTransaction {
    fn explain(&self) -> String {
        match self {
            Self::Malformed(error) => error.explain(),
            Self::NonceTooLow { expected } => {
                format!("Nonce sudah pernah dipakai. Berikutnya: {expected}.")
            }
            Self::NonceTooHigh { expected } => {
                format!("Ada transaksi sebelumnya yang belum masuk. Nonce berikutnya: {expected}.")
            }
            Self::InsufficientBalance => {
                "Saldo tidak cukup untuk jumlah kiriman dan biaya tertinggi.".into()
            }
            Self::GasLimitTooLow { required } => {
                format!("Batas gas terlalu rendah. Minimal {required}.")
            }
            Self::FeeTooLow => "Biaya di bawah biaya dasar saat ini.".into(),
            Self::ContractsNotSupported => "Smart contract belum aktif di jaringan ini.".into(),
            Self::GasLimitTooHigh => format!(
                "Batas gas terlalu tinggi. Paling banyak {MAX_CALL_GAS} untuk satu transaksi."
            ),
            Self::CodeTooLarge => {
                format!("Kode kontrak terlalu besar. Paling banyak {MAX_INIT_CODE_LEN} byte.")
            }
            Self::Rejected => "Transaksi ditolak oleh mesin kontrak.".into(),
        }
    }
}

impl Explain for TransactionError {
    fn explain(&self) -> String {
        match self {
            Self::TooLarge => "Transaksi melebihi batas ukuran.",
            Self::Malformed => "Data yang dikirim bukan transaksi.",
            Self::WrongChain => "Transaksi ini dibuat untuk jaringan lain.",
            Self::TipAboveFee => "Tip lebih besar daripada biaya total.",
            Self::CostOverflow => "Biaya totalnya terlalu besar.",
            Self::MissingPublicKey => "Transaksi pertama sebuah akun harus menyertakan public key.",
            Self::RedundantPublicKey => {
                "Public key akun ini sudah tercatat dan tidak boleh disertakan lagi."
            }
            Self::WrongPublicKey => "Public key bukan milik pengirim.",
            Self::Signature(_) => "Tanda tangan tidak cocok.",
        }
        .into()
    }
}

impl Explain for PoolError {
    fn explain(&self) -> String {
        match self {
            Self::AlreadyKnown => "Transaksi ini sudah ada di antrean.",
            Self::ReplacementTooCheap => {
                "Untuk mengganti transaksi yang menunggu, biaya dan tip harus naik minimal 10%."
            }
            Self::TooManyFromSender => "Terlalu banyak transaksi akun ini yang masih menunggu.",
            Self::Full => "Antrean node sedang penuh. Coba lagi nanti.",
        }
        .into()
    }
}

impl Explain for AddressError {
    fn explain(&self) -> String {
        match self {
            Self::Invalid => "Alamat salah ketik atau tidak lengkap.",
            Self::WrongPrefix => "Alamat ini milik blockchain lain. Alamat KISI berawalan kisi1.",
        }
        .into()
    }
}

impl Explain for AmountError {
    fn explain(&self) -> String {
        match self {
            Self::NotANumber => "Tulis jumlah sebagai angka biasa dengan titik, misalnya 1.5.",
            Self::TooPrecise => "Paling banyak 18 angka di belakang titik.",
            Self::TooLarge => "Jumlahnya terlalu besar.",
        }
        .into()
    }
}
