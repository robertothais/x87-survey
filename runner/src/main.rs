#![cfg_attr(
    not(any(target_arch = "x86", target_arch = "x86_64")),
    allow(dead_code)
)]
mod cases;
mod console;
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
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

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
    let print = |text: &str| {
        if text.is_empty() {
            return;
        }
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(text.as_bytes());
        let _ = err.flush();
    };
    let cpu = host::detect();
    let seed = RandomState::new().hash_one(0u64);
    let corpus = shared::corpus();
    let mut screen = console::Console::new(corpus.len());
    print(&console::header(&cpu));
    let start = Instant::now();
    let results = survey::collect(
        seed,
        &corpus,
        |report| {
            let elapsed = start.elapsed();
            print(&screen.update(report, elapsed));
            survey::running(STOP.load(Ordering::Relaxed), elapsed)
        },
        x87::execute,
    );
    let elapsed = start.elapsed();
    // Save before printing, so a problem with the console can't lose results.
    let saved = std::fs::write(
        console::RESULT_FILE,
        results.json(
            &format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            &cpu,
            seed,
            elapsed,
        ),
    );
    print(&screen.summary(&results, elapsed));
    print(&console::saved(&cpu, &results, saved.is_ok()));
    saved
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("The survey requires an x86 processor.");
    std::process::ExitCode::FAILURE
}
