//! Logs panic messages over RTT. A companion crate for rtt-target.
//!
//! RTT must have been initialized by using one of the `rtt_init` macros. Otherwise you will get a
//! linker error at compile time.
//!
//! The first panic is reported to the configured print and defmt channels.
//! The print channel switches to `BlockIfFull`. If reporting itself panics,
//! the handler halts without trying to log the nested panic. The original
//! message may be incomplete.
//! If the code somehow manages to panic at runtime before RTT is initialized (quite unlikely),
//! or if the print channel doesn't exist, nothing is logged.
//!
//! The panic handler runs in a non-returning [critical_section](https://docs.rs/critical-section)
//! which implementation should be provided by the user.
//!
//! # Usage
//!
//! Cargo.toml:
//!
//! ```toml
//! [dependencies]
//! rtt-target = "x.y.z"
//! panic-rtt-target = "x.y.z"
//! ```
//!
//! main.rs:
//!
//! ```no_run
//! #![no_std]
//!
//! use panic_rtt_target as _;
//! use rtt_target::rtt_init_default;
//!
//! fn main() -> ! {
//!     // you can use `rtt_init_print`, `rtt_init_defmt` or you can call `set_print_channel` after initialization.
//!     rtt_init_default!();
//!
//!     panic!("Something has gone terribly wrong");
//! }
//! ```

#![no_std]

use core::cell::Cell;
use critical_section::{CriticalSection, Mutex};

#[cfg(not(test))]
use core::{fmt::Write, panic::PanicInfo};
#[cfg(not(test))]
use portable_atomic::{compiler_fence, Ordering};
#[cfg(not(test))]
use rtt_target::{with_terminal_channel, ChannelMode};

// The panic handler never returns. Keep the flag set even if a logger
// panics before it can release its own lock.
fn report_once(cs: CriticalSection<'_>, report: impl FnOnce()) {
    static REPORTING: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));
    if !REPORTING.borrow(cs).replace(true) {
        report();
    }
}

#[cfg(not(test))]
#[inline(never)]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    critical_section::with(|cs| {
        report_once(cs, || {
            #[cfg(feature = "defmt")]
            defmt::error!("{}", defmt::Display2Format(info));

            with_terminal_channel(|term| {
                term.set_mode(ChannelMode::BlockIfFull);
                let mut channel = term.write(0);

                writeln!(channel, "{}", info).ok();
            });
        });
        // we should never leave critical section
        loop {
            compiler_fence(Ordering::SeqCst);
        }
    })
}

#[test]
fn nested_panic_does_not_reenter_the_logger() {
    let mut reports = 0;
    critical_section::with(|cs| {
        report_once(cs, || {
            reports += 1;
            critical_section::with(|nested| {
                report_once(nested, || reports += 1);
            });
        });
    });
    assert_eq!(reports, 1);
}
