//! Runs natively and on wasm32. The pinned values must never change: if they
//! do, existing users can no longer open their wallets. They were checked against
//! a separate Python implementation.

use fips204::{
    ml_dsa_44,
    traits::{KeyGen, SerDes},
};
use kisi_core::{
    Address,
    crypto::{PublicKey, sha3_256},
    wallet::{Account, PasskeySecret, PhraseError, SeedPhrase, Vault, VaultError, VaultRandomness},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn bytes32(hex: &str) -> [u8; 32] {
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

fn words(phrase: &SeedPhrase) -> String {
    phrase.words().collect::<Vec<_>>().join(" ")
}

/// "abandon" 23 times and "art", which stands for 32 zero bytes.
fn zero_phrase() -> SeedPhrase {
    SeedPhrase::from_entropy(&[0; 32])
}

#[test]
fn phrases_match_the_official_bip39_vectors() {
    // All 24-word cases from trezor/python-mnemonic, vectors.json
    let vectors = [
        (
            "0000000000000000000000000000000000000000000000000000000000000000",
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art",
        ),
        (
            "7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f",
            "legal winner thank year wave sausage worth useful legal winner thank year wave sausage worth useful legal winner thank year wave sausage worth title",
        ),
        (
            "8080808080808080808080808080808080808080808080808080808080808080",
            "letter advice cage absurd amount doctor acoustic avoid letter advice cage absurd amount doctor acoustic avoid letter advice cage absurd amount doctor acoustic bless",
        ),
        (
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo vote",
        ),
        (
            "68a79eaca2324873eacc50cb9c6eca8cc68ea5d936f98787c60c7ebc74e6ce7c",
            "hamster diagram private dutch cause delay private meat slide toddler razor book happy fancy gospel tennis maple dilemma loan word shrug inflict delay length",
        ),
        (
            "9f6a2878b2520799a44ef18bc7df394e7061a224d2c33cd015b157d746869863",
            "panda eyebrow bullet gorilla call smoke muffin taste mesh discover soft ostrich alcohol speed nation flash devote level hobby quick inner drive ghost inside",
        ),
        (
            "066dca1a2bb7e8a1db2832148ce9933eea0f3ac9548d793112d9a95c9407efad",
            "all hour make first leader extend hole alien behind guard gospel lava path output census museum junior mass reopen famous sing advance salt reform",
        ),
        (
            "f585c11aec520db57dd353c69554b21a89b20fb0650966fa0a9d6f74fd989d8f",
            "void come effort suffer camp survey warrior heavy shoot primary clutch crush open amazing screen patrol group space point ten exist slush involve unfold",
        ),
    ];
    for (entropy, expected) in vectors {
        assert_eq!(
            words(&SeedPhrase::from_entropy(&bytes32(entropy))),
            expected
        );
        assert_eq!(words(&SeedPhrase::parse(expected).unwrap()), expected);
    }
}

#[test]
fn typing_mistakes_are_explained() {
    let good = words(&zero_phrase());
    let parse = |text: &str| SeedPhrase::parse(text).err();

    assert_eq!(parse(&format!("  {}\n", good.to_uppercase())), None);
    assert_eq!(parse(""), Some(PhraseError::WrongWordCount(0)));
    assert_eq!(parse("abandon art"), Some(PhraseError::WrongWordCount(2)));
    assert_eq!(
        parse(&good.replacen("abandon", "abandoned", 1)),
        Some(PhraseError::UnknownWord(0))
    );
    assert_eq!(
        parse(&good.replace("art", "zoo")),
        Some(PhraseError::WrongChecksum)
    );
    // Valid BIP-39, but with fewer words than we use
    let twelve = format!("{}about", "abandon ".repeat(11));
    assert_eq!(parse(&twelve), Some(PhraseError::WrongWordCount(12)));
}

/// The seeds come from a separate Python implementation of the derivation, and
/// the keys from `fips204`. Neither shares code with the wallet.
#[test]
fn keys_match_an_independent_derivation() {
    let phrase = zero_phrase();
    for (index, rotations, seed) in [
        (
            0,
            0,
            "964093ba841ff3f2dd33f1fd7108bd7612a06db7f6ffc981223323ddf1d21b94",
        ),
        (
            0,
            1,
            "4453396a7d5d388b81f31ea8905caade3cc8d18df90cbbe6573b1cdeb0dca870",
        ),
        (
            1,
            0,
            "c8f3ba2d81f234779bf181255fec3ffc5a90b9fbf74059e99e0d4f1e50ac91ea",
        ),
    ] {
        let (expected, _) = ml_dsa_44::KG::keygen_from_seed(&bytes32(seed));
        let account = Account::new(&phrase, index, rotations);
        assert_eq!(
            account.public_key(),
            PublicKey::MlDsa44(Box::new(expected.into_bytes()))
        );
    }
}

#[test]
fn rotating_the_key_keeps_the_address() {
    let phrase = zero_phrase();
    let first = Account::new(&phrase, 0, 0);
    let rotated = Account::new(&phrase, 0, 1);
    assert_ne!(first.public_key(), rotated.public_key());
    assert_eq!(first.address(), rotated.address());
    assert_eq!(
        first.address(),
        Address::from_first_key(&first.public_key())
    );
    assert_ne!(first.address(), Account::new(&phrase, 1, 0).address());
    // Both ways to write it, the older one last
    let text = "kisi29sZukF5vMLeB6j2mtQhrs9b5jPaxAtsY";
    assert_eq!(first.address().to_string(), text);
    for text in [text, "kisi1pjj650kdlkpnmfqc8zlwx3dxvxy8ragymwgksu"] {
        assert_eq!(text.parse(), Ok(first.address()));
    }
}

#[test]
fn a_vault_opens_only_with_its_password() {
    let seal = |password: &str| {
        let randomness = VaultRandomness {
            salt: [1; 16],
            nonce: [2; 24],
        };
        Vault::seal(&zero_phrase(), password, randomness)
    };
    assert_eq!(seal("tujuh77"), Err(VaultError::PasswordTooShort));

    let bytes = seal("kata sandi panjang").unwrap().encode();
    assert_eq!(
        hex(&bytes),
        "01000001000300000001010101010101010101010101010101020202020202020202020202020202020202020202020202cd274c91fce8bab34e638d17c17a5e41b3e0cd872b4fbc31c15c49e305f53c351f1f1835d44216468d3f11499fe120b8"
    );
    let vault = Vault::decode(&bytes).unwrap();
    let opened = vault.open("kata sandi panjang").unwrap();
    assert_eq!(words(&opened), words(&zero_phrase()));
    assert_eq!(
        vault.open("kata sandi panjanG").err(),
        Some(VaultError::WrongPassword)
    );
    assert_eq!(
        Vault::decode(&bytes[1..]).err(),
        Some(VaultError::Malformed)
    );
    assert_eq!(Vault::decode(&[]).err(), Some(VaultError::Malformed));
}

#[test]
fn a_passkey_always_gives_the_same_wallet() {
    let passkey = PasskeySecret::new(&[7; 32]);
    let phrase = passkey.phrase();
    assert_eq!(
        words(&phrase),
        "hidden outdoor suffer school enroll globe birth uncle drill antenna glide crumble dizzy vast worth addict win error child pledge oil cart minute lion"
    );
    // The words alone are enough, without the passkey
    let typed = SeedPhrase::parse(&words(&phrase)).unwrap();
    let address = Account::new(&phrase, 0, 0).address();
    assert_eq!(Account::new(&typed, 0, 0).address(), address);
    let other = PasskeySecret::new(&[8; 32]);
    assert_ne!(words(&other.phrase()), words(&phrase));

    // A wallet from elsewhere can also be locked with a passkey
    let randomness = VaultRandomness {
        salt: [1; 16],
        nonce: [2; 24],
    };
    let vault = Vault::seal_for_passkey(&zero_phrase(), &passkey, randomness).unwrap();
    let bytes = vault.encode();
    assert_eq!(
        hex(&bytes),
        "01080000000100000001010101010101010101010101010101020202020202020202020202020202020202020202020202840225636364c9cac9c541dc2288ad6231d4fc262377914e84d42cffbf9b91b2dd2dd48bb5f724eac1e2261500e26180"
    );
    let vault = Vault::decode(&bytes).unwrap();
    let opened = vault.open(&passkey.vault_password()).unwrap();
    assert_eq!(words(&opened), words(&zero_phrase()));
    assert_eq!(
        vault.open(&other.vault_password()).err(),
        Some(VaultError::WrongPassword)
    );
}

/// The last ones are the smallest and the largest address.
#[test]
fn addresses_have_a_fixed_length() {
    for (bytes, text) in [
        ([0; 20], "kisi1111111111111111111111111114nidxc"),
        ([0xff; 20], "kisiQLbz7JHiBTspS962RLKV8GndWFwdfs3zq"),
    ] {
        let address = Address::from_bytes(bytes);
        assert_eq!(address.to_string(), text);
        assert_eq!(text.parse(), Ok(address));
    }
    let mut bytes = [0; 20];
    for round in 0..20_000_u32 {
        let hash = sha3_256(&[&round.to_le_bytes()]);
        bytes.copy_from_slice(&hash[..20]);
        // Many leading zeros now and then
        bytes[..round as usize % 21].fill(0);
        let address = Address::from_bytes(bytes);
        let text = address.to_string();
        assert_eq!(text.len(), 37);
        assert!(text.starts_with("kisi"));
        assert_eq!(text.parse(), Ok(address));
    }
}

/// The number of a valid address plus 2^192, which is lost in 24 bytes.
#[test]
fn an_address_has_one_spelling() {
    assert!(
        "kisiRVUZ23Xo6pDTcEp4CDjBz8wDazLJBkjBt"
            .parse::<Address>()
            .is_err()
    );
}

#[test]
fn addresses_reject_typing_mistakes() {
    let address = Account::new(&zero_phrase(), 0, 0).address();
    let text = address.to_string();
    let old = "kisi1pjj650kdlkpnmfqc8zlwx3dxvxy8ragymwgksu";
    assert_eq!(old.to_uppercase().parse(), Ok(address));
    // Upper and lower case differ now
    assert!(text.to_uppercase().parse::<Address>().is_err());
    assert!(text.to_lowercase().parse::<Address>().is_err());

    for text in [text.as_str(), old] {
        for position in 0..text.len() {
            for replacement in "qp7b1ZzO0l".chars() {
                let mut typo: Vec<char> = text.chars().collect();
                if typo[position] == replacement {
                    continue;
                }
                typo[position] = replacement;
                let typo: String = typo.into_iter().collect();
                assert!(typo.parse::<Address>().is_err(), "accepted {typo}");
            }
        }
        // Two neighbors that changed places
        for position in 0..text.len() - 1 {
            let mut typo: Vec<char> = text.chars().collect();
            typo.swap(position, position + 1);
            let typo: String = typo.into_iter().collect();
            let same = typo == text;
            assert_eq!(typo.parse::<Address>().is_ok(), same, "{typo}");
        }
        let shorter = &text[..text.len() - 1];
        for bad in [shorter, &format!("{text} "), &format!("{text}1")] {
            assert!(bad.parse::<Address>().is_err(), "accepted {bad:?}");
        }
    }
    for bad in [
        "",
        "kisi",
        "kisi1",
        "0x52908400098527886E0F7030069857D2E4169EE7",
        // Addresses of Bitcoin and Tron, valid in their own right
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
        "TR7NHqjeKQxGTCi8q8ZY4pL8otSzgjLj6t",
        // Letters that take more than one byte
        "kisi\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}\u{e4}1",
    ] {
        assert!(bad.parse::<Address>().is_err(), "accepted {bad:?}");
    }
    // Different keys must not share an address
    let other = Address::from_bytes(*sha3_256(&[b"x"]).first_chunk().unwrap());
    assert_ne!(other, address);
}
