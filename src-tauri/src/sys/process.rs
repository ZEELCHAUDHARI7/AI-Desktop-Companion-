//! Memory and CPU usage of this process.

use std::time::Duration;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

pub struct ProcessSample {
    pub working_set: u64,
    pub private_bytes: u64,
    /// Kernel + user CPU time used so far.
    pub cpu_time: Duration,
    /// Time since the process started.
    pub uptime: Duration,
}

pub fn sample() -> ProcessSample {
    unsafe {
        let process = GetCurrentProcess();
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let memory_ok = K32GetProcessMemoryInfo(
            process,
            &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        )
        .as_bool();

        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let (cpu_time, uptime) = if GetProcessTimes(
            process,
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
        .is_ok()
        {
            let now = GetSystemTimePreciseAsFileTime();
            (
                ticks(kernel) + ticks(user),
                ticks(now).saturating_sub(ticks(created)),
            )
        } else {
            (Duration::ZERO, Duration::ZERO)
        };

        ProcessSample {
            working_set: if memory_ok {
                counters.WorkingSetSize as u64
            } else {
                0
            },
            private_bytes: if memory_ok {
                counters.PrivateUsage as u64
            } else {
                0
            },
            cpu_time,
            uptime,
        }
    }
}

/// FILETIME counts 100 ns intervals.
fn ticks(t: FILETIME) -> Duration {
    let hundreds = ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    Duration::from_nanos(hundreds.saturating_mul(100))
}
