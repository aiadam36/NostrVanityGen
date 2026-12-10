const BECH32_CHARSET: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// Converts a Bech32 prefix into its packed bit target and comparison mask.
pub fn prefix_to_bitmask(prefix: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    if prefix.is_empty() {
        return Err("prefix must not be empty".to_string());
    }

    let mut target = Vec::new();
    let mut accumulator = 0u16;
    let mut bits = 0usize;
    for ch in prefix.chars() {
        let digit = BECH32_CHARSET
            .find(ch)
            .ok_or_else(|| format!("character '{ch}' is not in the bech32 alphabet"))?;
        accumulator = (accumulator << 5) | digit as u16;
        bits += 5;
        while bits >= 8 {
            bits -= 8;
            target.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }

    let total_bits = prefix.chars().count() * 5;
    let full_bytes = total_bits / 8;
    let remainder = total_bits % 8;

    let mask = if remainder == 0 {
        vec![0xff; full_bytes]
    } else {
        let padding = 8 - remainder;
        target.push((accumulator << padding) as u8);
        let mut mask = vec![0xff; full_bytes];
        mask.push((0xff << padding) as u8);
        mask
    };

    Ok((target, mask))
}

#[cfg(test)]
mod tests {
    use super::prefix_to_bitmask;

    #[test]
    fn encodes_prefix_with_partial_byte() {
        assert_eq!(
            prefix_to_bitmask("qp").unwrap(),
            (vec![0x00, 0x40], vec![0xff, 0xc0])
        );
    }

    #[test]
    fn encodes_non_byte_aligned_prefix() {
        // "adam" maps to 20 bits, padded with four zero bits.
        assert_eq!(
            prefix_to_bitmask("adam").unwrap(),
            (vec![0xeb, 0x7b, 0xb0], vec![0xff, 0xff, 0xf0])
        );
    }

    #[test]
    fn rejects_empty_prefix() {
        assert!(prefix_to_bitmask("").is_err());
    }

    #[test]
    fn rejects_non_bech32_character() {
        assert!(prefix_to_bitmask("ab1").is_err());
    }
}
