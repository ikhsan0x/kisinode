use kisi_core::{
    Address, AddressError,
    wallet::{Account, PasskeySecret, PhraseError, SeedPhrase, Vault, VaultError, VaultRandomness},
};
use wasm_bindgen::prelude::*;
use zeroize::Zeroizing;

use crate::{exactly, fail};

/// Creates 24 words from 32 random bytes.
#[wasm_bindgen(js_name = newPhrase)]
pub fn new_phrase(entropy: Vec<u8>) -> Result<String, JsError> {
    let entropy = Zeroizing::new(exactly(&Zeroizing::new(entropy))?);
    Ok(join(&SeedPhrase::from_entropy(&entropy)))
}

/// Checks words that a user typed.
#[wasm_bindgen(js_name = checkPhrase)]
pub fn check_phrase(words: String) -> Result<(), JsError> {
    parse(words).map(|_| ())
}

/// Words of the official list that start with `prefix`.
#[wasm_bindgen(js_name = suggestWords)]
pub fn suggest_words(prefix: &str, limit: usize) -> Vec<String> {
    let words = SeedPhrase::words_with_prefix(prefix);
    words.take(limit).map(String::from).collect()
}

/// Address of the wallet with these words.
#[wasm_bindgen(js_name = phraseAddress)]
pub fn phrase_address(words: String) -> Result<String, JsError> {
    Ok(Account::new(&parse(words)?, 0, 0).address().to_string())
}

/// Encrypts the words. Takes about a second on purpose. Needs 40 random bytes.
#[wasm_bindgen(js_name = sealPhrase)]
pub fn seal_phrase(words: String, password: String, random: &[u8]) -> Result<Vec<u8>, JsError> {
    let password = Zeroizing::new(password);
    let vault = Vault::seal(&parse(words)?, &password, randomness(random)?);
    Ok(vault.map_err(vault_error)?.encode())
}

/// Words of the wallet that belongs to a passkey, given what its PRF returned.
#[wasm_bindgen(js_name = passkeyPhrase)]
pub fn passkey_phrase(secret: Vec<u8>) -> Result<String, JsError> {
    Ok(join(&passkey(secret)?.phrase()))
}

/// Password of a vault that was sealed for this passkey.
#[wasm_bindgen(js_name = passkeyPassword)]
pub fn passkey_password(secret: Vec<u8>) -> Result<String, JsError> {
    Ok(passkey(secret)?.vault_password().to_string())
}

/// Encrypts the words for a passkey. Needs 40 random bytes.
#[wasm_bindgen(js_name = sealForPasskey)]
pub fn seal_for_passkey(words: String, secret: Vec<u8>, random: &[u8]) -> Result<Vec<u8>, JsError> {
    let vault = Vault::seal_for_passkey(&parse(words)?, &passkey(secret)?, randomness(random)?);
    Ok(vault.map_err(vault_error)?.encode())
}

/// Decrypts the words, to show them to the user.
#[wasm_bindgen(js_name = openPhrase)]
pub fn open_phrase(vault: &[u8], password: String) -> Result<String, JsError> {
    Ok(join(&open(vault, password)?))
}

/// Reads an address in either format, and returns it in both: `kisi1…` and `0x…`.
/// Fails with a code if this is not an address.
#[wasm_bindgen(js_name = readAddress)]
pub fn read_address(text: &str) -> Result<Vec<String>, JsError> {
    let address = parse_address(text)?;
    Ok(vec![address.to_string(), kisi_chain::hex_address(address)])
}

pub(crate) fn parse_address(text: &str) -> Result<Address, JsError> {
    kisi_chain::parse_address(text.trim()).map_err(|error| {
        fail(match error {
            AddressError::Invalid => "address_invalid",
            AddressError::WrongPrefix => "address_of_other_chain",
        })
    })
}

pub(crate) fn open(vault: &[u8], password: String) -> Result<SeedPhrase, JsError> {
    let password = Zeroizing::new(password);
    let vault = Vault::decode(vault).map_err(vault_error)?;
    vault.open(&password).map_err(vault_error)
}

fn passkey(secret: Vec<u8>) -> Result<PasskeySecret, JsError> {
    let secret = Zeroizing::new(exactly(&Zeroizing::new(secret))?);
    Ok(PasskeySecret::new(&secret))
}

fn randomness(random: &[u8]) -> Result<VaultRandomness, JsError> {
    let split = random.split_first_chunk();
    let (salt, nonce) = split.ok_or_else(|| fail("wrong_length"))?;
    Ok(VaultRandomness {
        salt: *salt,
        nonce: exactly(nonce)?,
    })
}

fn parse(words: String) -> Result<SeedPhrase, JsError> {
    SeedPhrase::parse(&Zeroizing::new(words)).map_err(|error| match error {
        PhraseError::WrongWordCount(count) => fail(format_args!("word_count:{count}")),
        PhraseError::UnknownWord(position) => fail(format_args!("unknown_word:{}", position + 1)),
        PhraseError::WrongChecksum => fail("wrong_words"),
    })
}

fn join(phrase: &SeedPhrase) -> String {
    phrase.words().collect::<Vec<_>>().join(" ")
}

fn vault_error(error: VaultError) -> JsError {
    fail(match error {
        VaultError::PasswordTooShort => "password_too_short",
        VaultError::Malformed => "vault_malformed",
        VaultError::WrongPassword => "wrong_password",
        VaultError::OutOfMemory => "out_of_memory",
    })
}
