use bech32::ToBase32;
use k256::elliptic_curve::BatchNormalize;
use k256::elliptic_curve::ff::Field;
use k256::elliptic_curve::point::AffineCoordinates;
use k256::{ProjectivePoint, Scalar};
use rand::thread_rng;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc::Sender};
use zeroize::Zeroize;

const BATCH_SIZE: usize = 32;

/// Measures candidate derivation throughput without matching or encoding keys.
pub fn benchmark(worker_id: usize, done: Arc<AtomicBool>, counters: Arc<Vec<AtomicU64>>) {
    let mut rng = thread_rng();
    let mut secret = Scalar::random(&mut rng);
    while bool::from(secret.is_zero()) {
        secret = Scalar::random(&mut rng);
    }
    let mut point = ProjectivePoint::GENERATOR * secret;
    let mut attempts = 0u64;
    let mut points = [ProjectivePoint::IDENTITY; BATCH_SIZE];
    let mut secrets = [Scalar::ZERO; BATCH_SIZE];

    while !done.load(Ordering::Relaxed) {
        for index in 0..BATCH_SIZE {
            points[index] = point;
            secrets[index] = secret;
            point += ProjectivePoint::GENERATOR;
            secret += Scalar::ONE;
            if bool::from(secret.is_zero()) {
                point += ProjectivePoint::GENERATOR;
                secret += Scalar::ONE;
            }
        }

        let affine_points =
            <ProjectivePoint as BatchNormalize<[ProjectivePoint; BATCH_SIZE]>>::batch_normalize(
                &points,
            );
        for affine in &affine_points {
            std::hint::black_box(affine.x());
        }
        attempts += BATCH_SIZE as u64;
        counters[worker_id].store(attempts, Ordering::Relaxed);
        secrets.zeroize();
    }

    secrets.zeroize();
    secret.zeroize();
}

/// Generates keys until this worker finds a match or another worker finishes.
pub fn run(
    worker_id: usize,
    target: &[u8],
    mask: &[u8],
    done: Arc<AtomicBool>,
    counters: Arc<Vec<AtomicU64>>,
    result_sender: Sender<Result<(String, String), String>>,
) {
    let mut rng = thread_rng();
    let mut secret = Scalar::random(&mut rng);
    while bool::from(secret.is_zero()) {
        secret = Scalar::random(&mut rng);
    }
    let mut point = ProjectivePoint::GENERATOR * secret;
    let mut attempts = 0u64;
    let mut points = [ProjectivePoint::IDENTITY; BATCH_SIZE];
    let mut secrets = [Scalar::ZERO; BATCH_SIZE];

    while !done.load(Ordering::Relaxed) {
        let mut batch_len = 0;
        while batch_len < BATCH_SIZE && !done.load(Ordering::Relaxed) {
            points[batch_len] = point;
            secrets[batch_len] = secret;
            batch_len += 1;

            point += ProjectivePoint::GENERATOR;
            secret += Scalar::ONE;
            if bool::from(secret.is_zero()) {
                point += ProjectivePoint::GENERATOR;
                secret += Scalar::ONE;
            }
        }

        if batch_len == 0 {
            break;
        }

        // The array implementation keeps both the inversion scratch space and
        // affine output on the stack, avoiding two heap allocations per batch.
        let affine_points =
            <ProjectivePoint as BatchNormalize<[ProjectivePoint; BATCH_SIZE]>>::batch_normalize(
                &points,
            );
        for (index, affine) in affine_points.iter().enumerate() {
            let public_bytes = affine.x();
            attempts += 1;

            if attempts.is_multiple_of(1024) {
                counters[worker_id].store(attempts, Ordering::Relaxed);
            }

            let matches = matches_prefix(public_bytes.as_ref(), target, mask);

            if matches
                && done
                    .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
            {
                let result = encode_keypair(&public_bytes[..], &secrets[index]);
                let _ = result_sender.send(result);
                secrets[..batch_len].zeroize();
                break;
            }

            if done.load(Ordering::Relaxed) {
                break;
            }
        }
        secrets[..batch_len].zeroize();
    }

    counters[worker_id].store(attempts, Ordering::Relaxed);
    secrets.zeroize();
    secret.zeroize();
}

fn matches_prefix(public_bytes: &[u8], target: &[u8], mask: &[u8]) -> bool {
    mask.iter()
        .zip(target)
        .zip(public_bytes)
        .all(|((&mask_byte, &target_byte), &public_byte)| public_byte & mask_byte == target_byte)
}

fn encode_keypair(public_bytes: &[u8], secret: &Scalar) -> Result<(String, String), String> {
    let npub = bech32::encode("npub", public_bytes.to_base32(), bech32::Variant::Bech32)
        .map_err(|error| format!("failed to encode npub: {error}"))?;
    let mut secret_bytes = secret.to_bytes();
    let nsec_result = bech32::encode("nsec", secret_bytes.to_base32(), bech32::Variant::Bech32);
    secret_bytes.zeroize();
    let nsec = nsec_result.map_err(|error| format!("failed to encode nsec: {error}"))?;
    Ok((npub, nsec))
}

#[cfg(test)]
mod tests {
    use super::{BATCH_SIZE, encode_keypair, matches_prefix, run};
    use bech32::FromBase32;
    use k256::elliptic_curve::BatchNormalize;
    use k256::elliptic_curve::ff::PrimeField;
    use k256::elliptic_curve::point::AffineCoordinates;
    use k256::{ProjectivePoint, Scalar};
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::sync::{Arc, mpsc};
    use zeroize::Zeroize;

    #[test]
    fn found_secret_independently_derives_the_npub() {
        let (target, mask) = crate::matcher::prefix_to_bitmask("q").unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(vec![AtomicU64::new(0)]);
        let (sender, receiver) = mpsc::channel();

        run(0, &target, &mask, done, counters, sender);
        let (npub, nsec) = receiver.recv().unwrap().unwrap();

        let (npub_hrp, npub_data, _) = bech32::decode(&npub).unwrap();
        let (nsec_hrp, nsec_data, _) = bech32::decode(&nsec).unwrap();
        assert_eq!(npub_hrp, "npub");
        assert_eq!(nsec_hrp, "nsec");

        let mut secret_bytes: [u8; 32] = Vec::<u8>::from_base32(&nsec_data)
            .unwrap()
            .try_into()
            .unwrap();
        let mut secret = Option::<Scalar>::from(Scalar::from_repr(secret_bytes.into())).unwrap();
        secret_bytes.zeroize();
        let derived_x: [u8; 32] = (ProjectivePoint::GENERATOR * secret).to_affine().x().into();
        let encoded_x = Vec::<u8>::from_base32(&npub_data).unwrap();
        assert_eq!(encoded_x, derived_x);
        secret.zeroize();
    }

    #[test]
    fn every_batch_position_keeps_its_matching_secret() {
        let mut secrets = [Scalar::ZERO; BATCH_SIZE];
        let points: [ProjectivePoint; BATCH_SIZE] = core::array::from_fn(|index| {
            let secret = Scalar::from((index + 1) as u64);
            secrets[index] = secret;
            ProjectivePoint::GENERATOR * secret
        });
        let affine_points =
            <ProjectivePoint as BatchNormalize<[ProjectivePoint]>>::batch_normalize(&points);

        for expected_index in 0..BATCH_SIZE {
            let expected_bytes = affine_points[expected_index].x();
            let target: Vec<u8> = expected_bytes.iter().copied().collect();
            let mask = vec![0xff; target.len()];
            let found_index = affine_points
                .iter()
                .position(|affine| matches_prefix(&affine.x()[..], &target, &mask));
            assert_eq!(found_index, Some(expected_index));

            let (npub, nsec) = encode_keypair(&target, &secrets[expected_index]).unwrap();
            let (npub_hrp, npub_data, _) = bech32::decode(&npub).unwrap();
            let (nsec_hrp, nsec_data, _) = bech32::decode(&nsec).unwrap();
            assert_eq!(npub_hrp, "npub");
            assert_eq!(nsec_hrp, "nsec");

            let mut secret_bytes: [u8; 32] = Vec::<u8>::from_base32(&nsec_data)
                .unwrap()
                .try_into()
                .unwrap();
            let mut decoded_secret =
                Option::<Scalar>::from(Scalar::from_repr(secret_bytes.into())).unwrap();
            secret_bytes.zeroize();
            let derived_x = (ProjectivePoint::GENERATOR * decoded_secret)
                .to_affine()
                .x();
            assert_eq!(Vec::<u8>::from_base32(&npub_data).unwrap(), target);
            assert_eq!(&derived_x[..], target.as_slice());
            decoded_secret.zeroize();
        }
        secrets.zeroize();
    }
}
