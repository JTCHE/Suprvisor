//! CPU clock, as Task Manager computes its "Speed": the nominal frequency times the share of it
//! the processors run at (above 100% under boost). Windows gives no direct current-MHz value:
//! CallNtPowerInformation reports the nominal one.

use windows::Win32::System::Performance::*;
use windows::core::w;

pub struct Clock {
    query: PDH_HQUERY,
    performance: PDH_HCOUNTER, // % of the nominal frequency, averaged since the last collect
    nominal: PDH_HCOUNTER,     // MHz
}

// PDH handles are plain values, usable from any thread.
unsafe impl Send for Clock {}

impl Clock {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut clock = Self { query, performance: PDH_HCOUNTER::default(), nominal: PDH_HCOUNTER::default() };
        let added = unsafe {
            PdhAddEnglishCounterW(query, w!("\\Processor Information(_Total)\\% Processor Performance"), 0, &mut clock.performance) == 0
                && PdhAddEnglishCounterW(query, w!("\\Processor Information(_Total)\\Processor Frequency"), 0, &mut clock.nominal) == 0
        };
        if !added {
            return None; // Drop closes the query
        }
        unsafe { PdhCollectQueryData(query) }; // first sample: the rate needs two
        Some(clock)
    }

    /// (current, nominal) MHz since the previous call; current is 0 on the first call.
    pub fn mhz(&mut self) -> (f32, f32) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (0.0, 0.0);
        }
        let read = |counter: PDH_HCOUNTER| {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut value) };
            if status == 0 { unsafe { value.Anonymous.doubleValue } } else { 0.0 }
        };
        let nominal = read(self.nominal);
        ((nominal * read(self.performance) / 100.0) as f32, nominal as f32)
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
