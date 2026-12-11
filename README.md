# NostrVanityGen

Nostr vanity public key generator

## How To Use

Build with Cargo:

```bash
cargo build --release
```

And refer below...

### Example commands

```bash
./target/release/NostrVanityGen -t adam -w 4 # find 'adam' with 4 background processes
```

```bash
./target/release/NostrVanityGen --target adam --workers 4 # same as above
```

## Contributing

Feel free to fork the repo and submit PR
