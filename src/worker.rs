use bech32::ToBase32;
use rand::thread_rng;
use secp256k1::{Keypair, Secp256k1};

/// Generates keys until the x-only public key matches the requested prefix.
pub fn search(target: &[u8], mask: &[u8]) -> Result<(String, String), String> {
    let secp = Secp256k1::new();
    let mut rng = thread_rng();

    loop {
        let keypair = Keypair::new(&secp, &mut rng);
        let (xonly_public_key, _) = keypair.x_only_public_key();
        let public_bytes = xonly_public_key.serialize();

        let matches = mask.iter().zip(target).zip(public_bytes.iter()).all(
            |((&mask_byte, &target_byte), &public_byte)| public_byte & mask_byte == target_byte,
        );

        if matches {
            let npub = bech32::encode("npub", public_bytes.to_base32(), bech32::Variant::Bech32)
                .map_err(|error| format!("failed to encode npub: {error}"))?;
            let secret_bytes = keypair.secret_key().secret_bytes();
            let nsec = bech32::encode("nsec", secret_bytes.to_base32(), bech32::Variant::Bech32)
                .map_err(|error| format!("failed to encode nsec: {error}"))?;
            return Ok((npub, nsec));
        }
    }
}
