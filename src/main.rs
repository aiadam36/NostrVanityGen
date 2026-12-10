use clap::Parser;

mod matcher;
mod worker;

const BECH32_CHARSET: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";

#[derive(Parser)]
#[command(version, about = "Search for a Nostr npub with a desired prefix")]
struct Args {
    /// Desired npub prefix to search for
    #[arg(short, long, value_name = "PREFIX")]
    target: String,

    /// Number of parallel worker processes
    #[arg(short, long, default_value_t = default_workers(), value_name = "N")]
    workers: usize,

    /// Print progress more aggressively
    #[arg(short, long)]
    verbose: bool,
}

fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
}

fn main() {
    let mut args = Args::parse();
    args.target = args.target.to_lowercase();

    let (target, mask) = match matcher::prefix_to_bitmask(&args.target) {
        Ok(bitmask) => bitmask,
        Err(error) => {
            let invalid: String = args
                .target
                .chars()
                .filter(|ch| !BECH32_CHARSET.contains(*ch))
                .collect();
            let invalid_display = invalid
                .chars()
                .map(|ch| ch.to_string())
                .collect::<Vec<_>>()
                .join("', '");
            let allowed_display = BECH32_CHARSET
                .chars()
                .map(|ch| ch.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let reason = if args.target.is_empty() {
                "target must not be empty".to_string()
            } else {
                format!(
                    "target contains character(s) not in the bech32 alphabet: '{invalid_display}'"
                )
            };
            eprintln!(
                "error: {reason}\n\nBech32 uses only: {allowed_display}\nExcluded characters: b i o 1\n({error})"
            );
            std::process::exit(2);
        }
    };

    println!("Searching : npub1{}...", args.target);
    println!("Workers   : {}", args.workers);
    if args.verbose {
        println!("Verbose   : on");
    }
    println!();

    match worker::search(&target, &mask) {
        Ok((npub, nsec)) => {
            println!("  npub : {npub}");
            println!("  nsec : {nsec}");
        }
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}
