use clap::Parser;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod matcher;
mod worker;

const BECH32_CHARSET: &str = "qpzry9x8gf2tvdw0s3jn54khce6mua7l";
const DEFAULT_BENCHMARK_DURATION_SECONDS: u64 = 10;

#[derive(Parser)]
#[command(version, about = "Search for a Nostr npub with a desired prefix")]
struct Args {
    /// Desired npub prefix to search for
    #[arg(
        short,
        long,
        value_name = "PREFIX",
        required_unless_present = "benchmark"
    )]
    target: Option<String>,

    /// Number of parallel worker threads
    #[arg(short, long, default_value_t = default_workers(), value_name = "N")]
    workers: usize,

    /// Print progress more aggressively
    #[arg(short, long)]
    verbose: bool,

    /// Measure key-generation throughput for N seconds
    #[arg(short, long, conflicts_with = "verbose")]
    benchmark: bool,

    /// Benchmark duration in seconds (requires -b / --benchmark)
    #[arg(
        short,
        long,
        value_name = "SECONDS",
        requires = "benchmark",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    duration: Option<u64>,
}

fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
}

fn main() {
    let mut args = Args::parse();

    if args.workers == 0 {
        eprintln!("error: workers must be at least 1");
        std::process::exit(2);
    }

    if args.benchmark {
        let duration = args.duration.unwrap_or(DEFAULT_BENCHMARK_DURATION_SECONDS);
        run_benchmark(args.workers, Duration::from_secs(duration));
        return;
    }

    let Some(target_prefix) = args.target.take() else {
        eprintln!("error: --target <PREFIX> is required unless --benchmark is used");
        std::process::exit(2);
    };
    let target_prefix = target_prefix.to_lowercase();

    let (target, mask) = match matcher::prefix_to_bitmask(&target_prefix) {
        Ok(bitmask) => bitmask,
        Err(error) => {
            let invalid: String = target_prefix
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
            let reason = if target_prefix.is_empty() {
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

    println!("Searching : npub1{}...", target_prefix);
    println!("Workers   : {}", args.workers);
    let prefix_len = target_prefix.chars().count();
    if prefix_len > 8 {
        println!("Warning   : prefixes longer than 8 characters may take a very long time");
    }
    println!(
        "Expected attempts: 32^{prefix_len} = {}",
        expected_attempts(prefix_len)
    );
    if args.verbose {
        println!("Verbose   : on");
    }
    println!();

    let done = Arc::new(AtomicBool::new(false));
    let interrupted = Arc::new(AtomicBool::new(false));
    let signal_done = Arc::clone(&done);
    let signal_interrupted = Arc::clone(&interrupted);
    if let Err(error) = ctrlc::set_handler(move || {
        signal_interrupted.store(true, Ordering::Relaxed);
        signal_done.store(true, Ordering::Relaxed);
    }) {
        eprintln!("error: failed to install Ctrl+C handler: {error}");
        std::process::exit(1);
    }
    let counters = Arc::new(
        (0..args.workers)
            .map(|_| AtomicU64::new(0))
            .collect::<Vec<_>>(),
    );
    let (result_sender, result_receiver) = mpsc::channel();
    let start = Instant::now();
    let mut last_reported = 0u64;
    let report_every = if args.verbose { 1_000 } else { 1_000_000 };

    let result = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(args.workers);
        for worker_id in 0..args.workers {
            let worker_done = Arc::clone(&done);
            let worker_counters = Arc::clone(&counters);
            let worker_sender = result_sender.clone();
            let worker_target = &target;
            let worker_mask = &mask;
            handles.push(scope.spawn(move || {
                worker::run(
                    worker_id,
                    worker_target,
                    worker_mask,
                    worker_done,
                    worker_counters,
                    worker_sender,
                );
            }));
        }
        drop(result_sender);

        while !done.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(500));
            let total: u64 = counters
                .iter()
                .map(|counter| counter.load(Ordering::Relaxed))
                .sum();
            if total.saturating_sub(last_reported) >= report_every {
                let elapsed = start.elapsed().as_secs_f64();
                let rate = if elapsed > 0.0 {
                    total as f64 / elapsed
                } else {
                    0.0
                };
                if args.verbose {
                    let per_worker = counters
                        .iter()
                        .enumerate()
                        .map(|(i, count)| format!("w{}: {}", i + 1, count.load(Ordering::Relaxed)))
                        .collect::<Vec<_>>()
                        .join("  |  ");
                    println!(
                        "{} — tried {} keys  ({}/s)\n  {per_worker}\n",
                        clock_hms(),
                        format_count(total),
                        rate as u64
                    );
                } else {
                    println!(
                        "{} — tried {} keys so far",
                        clock_hms(),
                        format_count(total)
                    );
                }
                last_reported = total;
            }
        }

        for handle in handles {
            if handle.join().is_err() {
                return Err("a worker thread panicked".to_string());
            }
        }
        match result_receiver.try_recv() {
            Ok(result) => result.map(Some),
            Err(_) if interrupted.load(Ordering::Relaxed) => Ok(None),
            Err(error) => Err(format!("failed to receive worker result: {error}")),
        }
    });

    let elapsed = start.elapsed().as_secs_f64();
    let total: u64 = counters
        .iter()
        .map(|counter| counter.load(Ordering::Relaxed))
        .sum();
    let per_worker = counters
        .iter()
        .enumerate()
        .map(|(i, count)| format!("w{}: {}", i + 1, count.load(Ordering::Relaxed)))
        .collect::<Vec<_>>()
        .join("  |  ");

    match result {
        Ok(Some((npub, nsec))) => {
            println!("\nFound after {} total attempts!", format_count(total));
            println!("  {per_worker}\n");
            println!("  npub : {npub}");
            println!("  nsec : {nsec}");
            println!("\nDone in {elapsed:.1}s");
        }
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        Ok(None) => {
            println!("\nStopped after {} total attempts.", format_count(total));
            println!("  {per_worker}");
            println!("Done in {elapsed:.1}s");
        }
    }
}

fn run_benchmark(workers: usize, duration: Duration) {
    println!(
        "Benchmarking key generation for {} seconds",
        duration.as_secs()
    );
    println!("Workers: {workers}\n");

    let done = Arc::new(AtomicBool::new(false));
    let signal_done = Arc::clone(&done);
    if let Err(error) = ctrlc::set_handler(move || {
        signal_done.store(true, Ordering::Relaxed);
    }) {
        eprintln!("error: failed to install Ctrl+C handler: {error}");
        std::process::exit(1);
    }

    let counters = Arc::new((0..workers).map(|_| AtomicU64::new(0)).collect::<Vec<_>>());
    let start = Instant::now();
    thread::scope(|scope| {
        for worker_id in 0..workers {
            let worker_done = Arc::clone(&done);
            let worker_counters = Arc::clone(&counters);
            scope.spawn(move || worker::benchmark(worker_id, worker_done, worker_counters));
        }
        while !done.load(Ordering::Relaxed) && start.elapsed() < duration {
            thread::sleep(Duration::from_millis(50));
        }
        done.store(true, Ordering::Relaxed);
    });

    let elapsed = start.elapsed().as_secs_f64();
    let total: u64 = counters
        .iter()
        .map(|counter| counter.load(Ordering::Relaxed))
        .sum();
    let rate = total as f64 / elapsed;
    println!("Candidates: {}", format_count(total));
    println!("Elapsed   : {elapsed:.2}s");
    println!("Speed     : {}/s", format_count(rate as u64));
    if elapsed < duration.as_secs_f64() {
        println!("Benchmark stopped early.");
    }
}

fn clock_hms() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        % 86_400;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3_600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

fn format_count(value: u64) -> String {
    let digits = value.to_string();
    let first_group = digits.len() % 3;
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    if first_group > 0 {
        formatted.push_str(&digits[..first_group]);
    }
    for (index, chunk) in digits.as_bytes()[first_group..].chunks(3).enumerate() {
        if first_group > 0 || index > 0 {
            formatted.push(',');
        }
        formatted.push_str(std::str::from_utf8(chunk).expect("digits are valid UTF-8"));
    }
    formatted
}

fn expected_attempts(prefix_len: usize) -> String {
    let mut digits = vec![1u8];
    for _ in 0..prefix_len {
        let mut carry = 0u16;
        for digit in &mut digits {
            let value = u16::from(*digit) * 32 + carry;
            *digit = (value % 10) as u8;
            carry = value / 10;
        }
        while carry > 0 {
            digits.push((carry % 10) as u8);
            carry /= 10;
        }
    }
    digits
        .iter()
        .rev()
        .map(|digit| char::from(b'0' + *digit))
        .collect()
}
