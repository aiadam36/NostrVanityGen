# Performance notes

## Baseline before batched affine conversion

Measured with `cargo run --release -- -t qqqq -w 1 --verbose` on Linux x86_64,
with Rust 1.100.1 and 2 reported online CPUs. The search tried 913,282
candidates in 32.0 seconds, or about 28,500 candidates per second. The prefix
was `qqqq`; its expected search length is 1,048,576 candidates.

This is a single run and should be treated as a rough baseline. Search time
depends on the random starting scalar and how soon a matching key is found.
