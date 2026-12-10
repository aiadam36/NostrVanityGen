use bech32::ToBase32;
use rand::thread_rng;
use secp256k1::{Keypair, Secp256k1};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc::Sender};

/// Generates keys until this worker finds a match or another worker finishes.
pub fn run(
    worker_id: usize,
    target: &[u8],
    mask: &[u8],
    done: Arc<AtomicBool>,
    counters: Arc<Vec<AtomicU64>>,
    result_sender: Sender<Result<(String, String), String>>,
) {
    let secp = Secp256k1::new();
    let mut rng = thread_rng();
    let mut attempts = 0u64;

    while !done.load(Ordering::Relaxed) {
        let keypair = Keypair::new(&secp, &mut rng);
        let (xonly_public_key, _) = keypair.x_only_public_key();
        let public_bytes = xonly_public_key.serialize();
        attempts += 1;

        if attempts.is_multiple_of(1024) {
            counters[worker_id].store(attempts, Ordering::Relaxed);
        }

        let matches = mask.iter().zip(target).zip(public_bytes.iter()).all(
            |((&mask_byte, &target_byte), &public_byte)| public_byte & mask_byte == target_byte,
        );

        if matches {
            if done
                .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                let result = encode_keypair(&public_bytes, &keypair);
                let _ = result_sender.send(result);
            }
            break;
        }
    }

    counters[worker_id].store(attempts, Ordering::Relaxed);
}

fn encode_keypair(public_bytes: &[u8; 32], keypair: &Keypair) -> Result<(String, String), String> {
    let npub = bech32::encode("npub", public_bytes.to_base32(), bech32::Variant::Bech32)
        .map_err(|error| format!("failed to encode npub: {error}"))?;
    let secret_bytes = keypair.secret_key().secret_bytes();
    let nsec = bech32::encode("nsec", secret_bytes.to_base32(), bech32::Variant::Bech32)
        .map_err(|error| format!("failed to encode nsec: {error}"))?;
    Ok((npub, nsec))
}
