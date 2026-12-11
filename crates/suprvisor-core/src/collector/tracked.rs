//! One process as the collector tracks it between calls.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HANDLE;

use crate::{Proc, gpu, handles};

/// Per-process state kept between calls: last values, the handle, and the counters rates come from.
pub(super) struct Tracked {
    pub(super) p: Proc,
    pub(super) handle: HANDLE, // invalid = no handle can open it: only scan_full updates it
    pub(super) gpu_ok: bool,   // handle has PROCESS_QUERY_INFORMATION, which D3DKMT needs
    pub(super) at: Instant,    // when cpu_time and gpu_nodes were read
    pub(super) cpu_time: i64,  // kernel + user, 100 ns units
    pub(super) io_at: Option<Instant>,
    pub(super) read: u64,
    pub(super) write: u64,
    pub(super) gpu_nodes: gpu::NodeTimes,
    pub(super) seen: u64,  // last scan generation that saw it
    pub(super) slow: bool, // its last CPU time read took >= SLOW_READ
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            handles::close(self.handle);
        }
    }
}

pub(super) fn cpu_share(cpus: u32, busy_100ns: i64, secs: f64) -> f32 {
    (busy_100ns as f64 / 1e7 / secs / cpus as f64 * 100.0).clamp(0.0, 100.0) as f32
}

/// Shortest interval for a new rate. CPU times advance in clock ticks (15.6 ms), so a rate over
/// a few ms is noise: a row refreshed just before a scan keeps its rate until this much time passed.
pub(super) const MIN_RATE_SECS: f64 = 0.25;

/// Reading a process's CPU time or I/O makes the kernel walk its threads (~0.2 us each). A process
/// that leaks threads (two here have 18,000 each) costs 3-8 ms per read, more than all other rows
/// together. `refresh` reads such a process at most every SLOW_EVERY; its rates stay correct, they
/// update less often.
pub(super) const SLOW_READ: Duration = Duration::from_millis(1);
pub(super) const SLOW_EVERY: Duration = Duration::from_secs(3);

impl Tracked {
    /// New CPU time read at `now`: updates CPU, RAM, GPU and VRAM. `now` is the time of this
    /// row's read, not of the scan start: under load one scan takes up to ~1 s.
    pub(super) fn update(&mut self, gpu: &gpu::Adapters, cpus: u32, cpu_time: i64, now: Instant) {
        if let Some(ws) = handles::private_ws(self.handle) {
            self.p.private_ws = ws;
        }
        let secs = (now - self.at).as_secs_f64();
        if secs < MIN_RATE_SECS {
            return;
        }
        self.p.cpu = cpu_share(cpus, cpu_time - self.cpu_time, secs);
        self.cpu_time = cpu_time;
        if self.gpu_ok {
            (self.p.gpu, self.p.vram) = gpu.process(self.handle, &mut self.gpu_nodes, secs * 1e7);
        }
        self.at = now;
    }

    pub(super) fn update_io(&mut self, read: u64, write: u64, now: Instant) {
        if let Some(at) = self.io_at {
            let secs = (now - at).as_secs_f64();
            if secs < MIN_RATE_SECS {
                return;
            }
            self.p.io_read = (read.saturating_sub(self.read) as f64 / secs) as u64;
            self.p.io_write = (write.saturating_sub(self.write) as f64 / secs) as u64;
        }
        (self.read, self.write, self.io_at) = (read, write, Some(now));
    }
}
