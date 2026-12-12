# Performance notes

## Baseline before batched affine conversion

Measured with `cargo run --release -- -t qqqq -w 1 --verbose` on Linux x86_64,
with Rust 1.100.1 and 2 reported online CPUs. The search tried 913,282
candidates in 32.0 seconds, or about 28,500 candidates per second. The prefix
was `qqqq`; its expected search length is 1,048,576 candidates.

This is a single run and should be treated as a rough baseline. Search time
depends on the random starting scalar and how soon a matching key is found.

## Batched affine conversion

After the change, a 10-second release run with `-t qqqqqqqq -w 1 --verbose`
tried 3,074,017 candidates, or about 307,400 candidates per second. Compared
with the baseline, that is roughly 10.8x the observed throughput. This was also
a single run, so it is an initial indication rather than a controlled benchmark
across repeated samples.

The worker tests verify that batch normalization preserves candidate order and
that every batch position remains paired with the secret that derives its
public key. `cargo test` passes all 6 tests.
