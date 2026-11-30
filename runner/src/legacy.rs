#![no_std]

extern crate alloc;

mod cases;
mod console;
mod cpu;
mod report;
mod result;
mod shared;
mod survey;
mod x87;

use core::alloc::{GlobalAlloc, Layout};
use core::panic::PanicInfo;
use core::time::Duration;

unsafe extern "C" {
    fn host_alloc(count: usize) -> *mut u8;
    fn host_free(ptr: *mut u8);
    fn host_abort() -> !;
    fn host_millis() -> u32;
    fn host_interrupted() -> i32;
    fn host_save(data: *const u8, len: usize) -> i32;
    fn host_print(data: *const u8, len: usize);
}

struct Allocator;

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // Keep the original allocation immediately before the aligned address.
        let alignment = layout.align().max(align_of::<*mut u8>());
        let Some(bytes) = layout
            .size()
            .checked_add(alignment - 1 + size_of::<*mut u8>())
        else {
            return core::ptr::null_mut();
        };
        unsafe {
            let raw = host_alloc(bytes);
            if raw.is_null() {
                return raw;
            }
            let start = raw.add(size_of::<*mut u8>());
            let aligned = start.add(start.align_offset(alignment));
            aligned.cast::<*mut u8>().sub(1).write(raw);
            aligned
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _: Layout) {
        unsafe { host_free(ptr.cast::<*mut u8>().sub(1).read()) }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { host_abort() }
}

fn print(text: &str) {
    if !text.is_empty() {
        unsafe { host_print(text.as_ptr(), text.len()) }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn survey_run(seed: u64) -> i32 {
    let cpu = cpu::detect();
    let corpus = shared::corpus();
    let mut screen = console::Console::new(corpus.len());
    print(&console::header(&cpu));
    let start = unsafe { host_millis() };
    let elapsed = || Duration::from_millis(unsafe { host_millis() }.wrapping_sub(start).into());
    // BIOS and DOS clock reads are costly on the oldest machines.
    let mut count = 0u8;
    let report = survey::collect(
        seed,
        &corpus,
        |report| {
            let poll = count == 0;
            count = count.wrapping_add(1);
            if !poll {
                return true;
            }
            let elapsed = elapsed();
            print(&screen.update(report, elapsed));
            survey::running(unsafe { host_interrupted() } != 0, elapsed)
        },
        x87::execute,
    );
    let elapsed = elapsed();
    // DJGPP links the DOS build from a freestanding i586 Linux-format object.
    let build = if cfg!(target_os = "windows") {
        "windows-legacy-i586"
    } else {
        "dos-i586"
    };
    let text = report.json(build, &cpu, seed, elapsed);
    // Save before printing, so a problem with the console can't lose results.
    let status = unsafe { host_save(text.as_ptr(), text.len()) };
    print(&screen.summary(&report, elapsed));
    print(&console::saved(&cpu, &report, status == 0));
    status
}
