#![cfg_attr(
    not(any(target_arch = "x86", target_arch = "x86_64")),
    allow(dead_code)
)]
mod cases;
mod cpu;
mod report;
mod result;
mod shared;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x87;

extern crate alloc;
mod host;
mod survey;

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn main() -> std::io::Result<()> {
    use std::collections::hash_map::RandomState;
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    const RESULT_FILE: &str = "results.jsn";
    static STOP: AtomicBool = AtomicBool::new(false);
    extern "C" fn stop(_: i32) {
        STOP.store(true, Ordering::Relaxed);
    }
    unsafe extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    if unsafe { signal(2, stop) } == usize::MAX {
        return Err(std::io::Error::last_os_error());
    }
    let cpu = host::detect();
    let seed = RandomState::new().hash_one(0u64);
    let corpus = shared::corpus();
    let start = Instant::now();
    eprintln!("Running x87-survey for up to 12 hours. Press Ctrl-C to finish early.");
    let results = survey::collect(
        seed,
        &corpus,
        || survey::running(STOP.load(Ordering::Relaxed), start.elapsed()),
        x87::execute,
    );
    let elapsed = start.elapsed();
    std::fs::write(
        RESULT_FILE,
        results.json(
            &format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            &cpu,
            seed,
            elapsed,
        ),
    )?;
    let matched = results
        .shared
        .iter()
        .filter(|s| s.mismatch.is_none())
        .count();
    let comparisons: u64 = results
        .counts
        .iter()
        .flat_map(|s| s.compared.iter().flatten())
        .sum();
    let mismatches: u64 = results.counts.iter().map(|s| s.total_mismatched()).sum();
    eprintln!(
        "Shared cases matching softfpu: {matched}/{}. Generated comparisons: {comparisons}, mismatches: {mismatches}. Saved {RESULT_FILE}.",
        results.shared.len()
    );
    Ok(())
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("The survey requires an x86 processor.");
    std::process::ExitCode::FAILURE
}
