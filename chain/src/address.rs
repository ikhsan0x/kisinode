use kisi_core::{Address, AddressError, evm::keccak};

use crate::{hex, unhex};

/// Reads an address in either way to write it: `kisi1…` like in wallets, or `0x…`
/// like in contracts and Ethereum tools.
///
/// If the second one mixes upper and lower case, they must follow EIP-55, which
/// finds most typing errors.
pub fn parse_address(text: &str) -> Result<Address, AddressError> {
    let Some(digits) = text.strip_prefix("0x") else {
        return text.parse();
    };
    let bytes = unhex(digits).ok_or(AddressError::Invalid)?;
    let address = Address::from_bytes(bytes);
    let mixed = digits.contains(char::is_uppercase) && digits.contains(char::is_lowercase);
    if mixed && hex_address(address) != text {
        return Err(AddressError::Invalid);
    }
    Ok(address)
}

/// The address like in contracts and Ethereum tools, with the letters of EIP-55.
pub fn hex_address(address: Address) -> String {
    let digits = hex(address.as_bytes());
    let hash = hex(&keccak(digits.as_bytes()));
    let checked = digits.chars().zip(hash.chars()).map(|(digit, check)| {
        if check >= '8' {
            digit.to_ascii_uppercase()
        } else {
            digit
        }
    });
    "0x".chars().chain(checked).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_ways_to_write_an_address() {
        // From EIP-55
        for text in [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
        ] {
            let address = parse_address(text).unwrap();
            assert_eq!(hex_address(address), text);
            assert_eq!(parse_address(&address.to_string()), Ok(address));
            assert_eq!(parse_address(&text.to_lowercase()), Ok(address));
            // One letter with the wrong case, as after a typing error
            let last = text.rfind(|c: char| c.is_ascii_alphabetic()).unwrap();
            let mut wrong = text.to_owned().into_bytes();
            wrong[last] ^= 0x20;
            let wrong = String::from_utf8(wrong).unwrap();
            assert_eq!(parse_address(&wrong), Err(AddressError::Invalid));
        }
        for text in ["", "0x", "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeA", "5aae"] {
            assert!(parse_address(text).is_err());
        }
    }
}
