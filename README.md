# NostrVanityGen

The fastest Nostr vanity miner tool (probably)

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
nvg -b -w 2 # measure 2 workers
nvg -b -d 30 # measure for 30 seconds
nvg -b -w 2 -d 30 # measure 2 workers for 30 seconds
```

> The benchmark reports candidates per second and does not search for a prefix or print any keys

## Development

Build with Cargo:

```bash
cargo build
```

## Contributing

Contributions are welcome
