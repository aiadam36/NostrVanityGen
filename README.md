# NostrVanityGen

Nostr vanity public key generator

## How To Use

Install with Cargo:

```bash
cargo install nvg-cli
```

### Example Commands

```bash
nvg -t adam -w 4 # find 'adam' with 4 workers
```

```bash
nvg --target adam --workers 4 # same as above
```

### Benchmark

Measure approximate key-generation throughput for 10 seconds:

```bash
nvg --benchmark
nvg -b -w 1 # measure 1 worker
```

> The benchmark reports candidates per second and does not search for a prefix or print any keys

## Development

Build with Cargo:

```bash
cargo build
```

## Contributing

Contributions are welcome
