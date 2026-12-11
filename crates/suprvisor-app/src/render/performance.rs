//! The Performance tab: 60 s graphs and one small graph per logical processor.

use std::collections::VecDeque;

use suprvisor_core::{Sensors, System};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Result;

use super::text::*;
use super::*;

/// One Performance card: its graph and the stats under it.
struct Graph {
    name: &'static str,
    value: String,
    stats: Vec<(&'static str, String)>, // label, value
    scale: Option<String>,              // the top of an auto-scaled graph
    max: f64,                           // value at the top of the graph
    series: Vec<f64>,
    second: Vec<f64>, // a second direction, drawn as a plain line; its stats are the first two
}

/// 1, 2 or 5 times a power of ten, at least `v`: a readable top for an auto-scaled graph.
fn nice(v: f64) -> f64 {
    let p = 10f64.powf(v.max(1.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * p).find(|&m| m >= v).unwrap_or(10.0 * p)
}

/// "3 d 4 h", "5 h 12 min".
fn uptime(secs: u64) -> String {
    let (days, hours, minutes) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
    if days > 0 { format!("{days} d {hours} h") } else { format!("{hours} h {minutes} min") }
}

/// The stats that have a reading: a sensor reports 0 when it has none.
fn readings(stats: [(&'static str, f32, String); 4]) -> Vec<(&'static str, String)> {
    stats.into_iter().filter(|(_, reading, _)| *reading > 0.0).map(|(label, _, text)| (label, text)).collect()
}

fn share(used: u64, total: u64) -> String {
    if total > 0 { format!("{:.0}%", used as f64 * 100.0 / total as f64) } else { String::new() }
}

/// A memory card (RAM or VRAM): used of total, in use, available, and `extra`.
fn memory(name: &'static str, used: u64, total: u64, extra: Option<(&'static str, String)>, series: Vec<f64>) -> Graph {
    let mut stats = vec![("In use", share(used, total)), ("Available", format!("{:.1} GB", gb(total.saturating_sub(used))))];
    stats.extend(extra);
    Graph { name, value: format!("{:.1} / {:.0} GB", gb(used), gb(total)), stats, scale: None, max: total as f64, series, second: Vec::new() }
}

/// A throughput card: two directions, on a graph that scales to the last 60 s. A dash until
/// the first rate arrives, as a rate needs two samples.
fn throughput(name: &'static str, labels: [&'static str; 2], values: [u64; 2], unit: &str, series: [Vec<f64>; 2]) -> Graph {
    let max = nice(series.iter().flatten().copied().fold(1e6, f64::max));
    let fresh = series[0].is_empty();
    let text = |value: u64| if fresh { "–".to_owned() } else { format!("{} {unit}", mbs(value)) };
    let [first, second] = series;
    Graph {
        name,
        value: text(values[0] + values[1]),
        stats: vec![(labels[0], text(values[0])), (labels[1], text(values[1]))],
        scale: Some(format!("{} {unit}", mbs(max as u64))),
        max,
        series: first,
        second,
    }
}

fn graphs(s: &System, sensors: &Sensors, h: &VecDeque<System>) -> [Graph; 6] {
    let series = |f: &dyn Fn(&System) -> f64| h.iter().map(f).collect::<Vec<f64>>();
    let gpu = &sensors.gpu;
    let cpu_stats = readings([
        ("Speed", sensors.cpu_mhz, format!("{:.2} GHz", sensors.cpu_mhz / 1000.0)),
        ("Base speed", sensors.cpu_nominal_mhz, format!("{:.2} GHz", sensors.cpu_nominal_mhz / 1000.0)),
        ("Processors", s.cores.len() as f32, s.cores.len().to_string()),
        ("Up time", s.uptime as f32, uptime(s.uptime)),
    ]);
    let gpu_stats = readings([
        ("Clock", gpu.engine_mhz, format!("{:.0} MHz", gpu.engine_mhz)),
        ("Temperature", gpu.temperature, format!("{:.0} °C", gpu.temperature)),
        ("Power", gpu.power, format!("{:.0}%", gpu.power)),
        // A fan at 0 rpm is stopped (idle), not unreported: it shows whenever the driver reports sensors.
        ("Fan", gpu.temperature, format!("{} rpm", gpu.fan_rpm)),
    ]);
    let memory_clock = (gpu.memory_mhz > 0.0).then(|| ("Clock", format!("{:.0} MHz", gpu.memory_mhz)));
    let commit = ("Committed", format!("{:.0} / {:.0} GB", gb(s.commit_used), gb(s.commit_limit)));
    // Bits per second for the network, as on the Processes tab.
    [
        Graph { name: "CPU", value: pct(s.cpu), stats: cpu_stats, scale: None, max: 100.0, series: series(&|s| s.cpu as f64), second: Vec::new() },
        memory("Memory", s.ram_used, s.ram_total, Some(commit), series(&|s| s.ram_used as f64)),
        // GPU load is a rate over engine time: a dash until the first one arrives.
        Graph { name: "GPU", value: if h.is_empty() { "–".to_owned() } else { pct(s.gpu) }, stats: gpu_stats, scale: None, max: 100.0, series: series(&|s| s.gpu as f64), second: Vec::new() },
        memory("VRAM", s.vram_used, s.vram_total, memory_clock, series(&|s| s.vram_used as f64)),
        throughput("Disk", ["Read", "Write"], [s.disk_read, s.disk_write], "MB/s", [series(&|s| s.disk_read as f64), series(&|s| s.disk_write as f64)]),
        throughput("Network", ["Receive", "Send"], [s.net_recv * 8, s.net_sent * 8], "Mbps", [series(&|s| (s.net_recv * 8) as f64), series(&|s| (s.net_sent * 8) as f64)]),
    ]
}

/// The points of `series` in `r`: 60 one-second slots, the newest sample at the right edge.
fn trace(r: D2D_RECT_F, series: &[f64], max: f64) -> Vec<windows_numerics::Vector2> {
    let step = (r.right - r.left) / 59.0;
    let n = series.len();
    let y = |v: f64| r.bottom - ((v / max).clamp(0.0, 1.0) as f32) * (r.bottom - r.top);
    series.iter().enumerate().map(|(k, &v)| v2(r.right - (n - 1 - k) as f32 * step, y(v))).collect()
}

impl Renderer {
    /// A path through `pts`; closed and filled, or open for a line.
    pub(super) fn path(&self, pts: &[windows_numerics::Vector2], filled: bool) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.BeginFigure(pts[0], if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            sink.AddLines(&pts[1..]);
            sink.EndFigure(if filled { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            Ok(g)
        }
    }

    /// A 60 s graph of `series` (oldest first, one value per second) in `r`, 0 at the bottom and
    /// `max` at the top: a line over a fill that fades down, and `second` as a plain line, dimmer than the first.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn plot(&self, t: &ID2D1DeviceContext, r: D2D_RECT_F, series: &[f64], second: &[f64], max: f64, b: &Brushes, grid: bool, width: f32) -> Result<()> {
        unsafe {
            t.FillRectangle(&r, &b.layer); // a well one step darker than the card
            t.DrawRectangle(&rect(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5), &b.line, 1.0, None);
            if grid {
                for k in 1..4 {
                    // On a pixel centre, so each line is one crisp pixel.
                    let y = (r.top + (r.bottom - r.top) * k as f32 / 4.0).round() + 0.5;
                    t.DrawLine(v2(r.left, y), v2(r.right, y), &b.selected, 1.0, None); // lighter than the frame
                }
            }
        }
        if series.len() < 2 || max <= 0.0 {
            return Ok(());
        }
        let mut points = trace(r, series, max);
        let line = self.path(&points, false)?;
        let start = points[0].X;
        points.push(v2(r.right, r.bottom));
        points.push(v2(start, r.bottom));
        let area = self.path(&points, true)?;
        let second = if second.len() < 2 { None } else { Some(self.path(&trace(r, second, max), false)?) };
        unsafe {
            b.fill.SetStartPoint(v2(0.0, r.top));
            b.fill.SetEndPoint(v2(0.0, r.bottom));
            t.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED);
            t.FillGeometry(&area, &b.fill, None);
            if let Some(second) = &second {
                t.DrawGeometry(second, &b.off, 1.0, None); // thinner too: an accent near grey must still read as first
            }
            t.DrawGeometry(&line, &b.accent, width, None);
            t.PopAxisAlignedClip();
        }
        Ok(())
    }

    /// The Performance tab: six cards with 60 s graphs. The CPU card shows the overall graph or
    /// one small graph per logical processor.
    pub(super) fn performance(&mut self, t: &ID2D1DeviceContext, size: D2D_SIZE_F, f: &Frame, b: &Brushes) -> Result<()> {
        let cards = cards(f.nav_w, size.width, size.height);
        let graphs = graphs(f.system, f.sensors, f.history);
        // One column step for every card, from the widest stat, so the columns line up.
        let step = graphs.iter().flat_map(|g| &g.stats).map(|stat| self.stat_width(stat)).fold(0.0, f32::max).ceil() + STAT_GAP;
        let columns: Vec<usize> = graphs.iter().zip(&cards).map(|(g, c)| self.stat_columns(&g.stats, step, c.right - c.left - 2.0 * CARD_PAD)).collect();
        let wanted: Vec<usize> = graphs.iter().zip(&columns).map(|(g, &columns)| g.stats.len().div_ceil(columns)).collect();
        for (i, (g, c)) in graphs.iter().zip(&cards).enumerate() {
            // Every card in a row of cards gets the same stat rows, so graphs and stats line up.
            let row_wanted = cards.iter().zip(&wanted).filter(|(other, _)| other.top == c.top).map(|(_, &rows)| rows).max().unwrap_or(0);
            let rows = stat_rows(*c, row_wanted);
            let parts = card_parts(*c, rows);
            unsafe { t.FillRoundedRectangle(&rounded(c.left, c.top, c.right, c.bottom, CARD_RADIUS), &b.hover) };
            self.text(t, g.name, SECTION, parts.title, &b.text);
            self.text(t, &g.value, CARD_VALUE, parts.value, &b.text);
            self.stats(t, parts.stats, g, rows * columns[i], columns[i], step, b);
            let area = parts.graph;
            if !graph_shown(*c) {
                continue;
            }
            if i == 0 && f.cores {
                self.cores(t, area, f, b)?;
            } else {
                self.plot(t, area, &g.series, &g.second, g.max, b, true, 1.5)?;
            }
            if let Some(scale) = &g.scale {
                self.scale(t, area, scale, b);
            }
        }
        self.graph_switch(t, cards[0], f, b);
        Ok(())
    }

    /// The top of an auto-scaled graph, in its top right corner on a patch of the well, so a
    /// high line passes under it, not through it.
    fn scale(&mut self, t: &ID2D1DeviceContext, area: D2D_RECT_F, scale: &str, b: &Brushes) {
        let width = self.width(scale, HEAD_LABEL).ceil();
        let patch = rect(area.right - 1.0 - width - 12.0, area.top + 1.0, area.right - 1.0, area.top + 21.0);
        unsafe { t.FillRectangle(&patch, &b.layer) };
        self.text(t, scale, HEAD_LABEL, rect(patch.left, patch.top, patch.right - 6.0, patch.bottom), &b.dim);
    }

    fn stat_width(&self, (label, value): &(&'static str, String)) -> f32 {
        self.width(label, HEAD_LABEL_LEFT).max(self.width(value, NAME))
    }

    /// The most stat columns, `step` apart, that fit in `width`: the last column needs only the
    /// width of its own stats.
    fn stat_columns(&self, stats: &[(&'static str, String)], step: f32, width: f32) -> usize {
        let fits = |columns: usize| stats.iter().skip(columns - 1).step_by(columns).all(|stat| (columns - 1) as f32 * step + self.stat_width(stat) <= width);
        (1..=stats.len()).rev().find(|&columns| fits(columns)).unwrap_or(1)
    }

    /// The first `shown` stats of `g` on a grid of `columns`, `step` apart from the left: a dim
    /// label over its value. On a card with two lines, a mark after each label says which is which.
    #[allow(clippy::too_many_arguments)]
    fn stats(&mut self, t: &ID2D1DeviceContext, area: D2D_RECT_F, g: &Graph, shown: usize, columns: usize, step: f32, b: &Brushes) {
        for (k, (label, value)) in g.stats.iter().take(shown).enumerate() {
            let left = area.left + (k % columns) as f32 * step;
            let top = area.top + (k / columns) as f32 * (2.0 * STAT_LABEL + STAT_ROW_GAP);
            let right = left + step - STAT_GAP;
            self.text(t, label, HEAD_LABEL_LEFT, rect(left, top, right, top + STAT_LABEL), &b.dim);
            self.text(t, value, NAME, rect(left, top + STAT_LABEL, right, top + 2.0 * STAT_LABEL + 2.0), &b.text);
            if !g.second.is_empty() && k < 2 {
                // A square swatch, not a dash: a dash is the "no reading yet" value.
                let mark = (left + self.width(label, HEAD_LABEL_LEFT) + 6.0).round();
                let middle = (top + STAT_LABEL / 2.0).round();
                unsafe { t.FillRoundedRectangle(&rounded(mark, middle - 3.0, mark + 6.0, middle + 3.0, 1.0), if k == 0 { &b.accent } else { &b.off }) };
            }
        }
    }

    /// One small graph per logical processor, in a grid that fills `area`.
    fn cores(&mut self, t: &ID2D1DeviceContext, area: D2D_RECT_F, f: &Frame, b: &Brushes) -> Result<()> {
        const CELL_GAP: f32 = 4.0;
        let cores = &f.system.cores;
        let n = cores.len();
        if n == 0 {
            return Ok(());
        }
        let (area_width, area_height) = (area.right - area.left, area.bottom - area.top);
        let columns = grid(n, area_width, area_height, 1.6);
        let rows = n.div_ceil(columns);
        let cell_width = (area_width - CELL_GAP * (columns - 1) as f32) / columns as f32;
        // Whole-pixel rows, so every row has the same height and pitch.
        let cell_height = ((area_height - CELL_GAP * (rows - 1) as f32) / rows as f32).floor();
        // The load sits in a band over its graph, not on the line.
        let band = if cell_height >= 32.0 && cell_width >= 44.0 { 16.0 } else { 0.0 };
        for (k, load) in cores.iter().enumerate() {
            let left = area.left + (k % columns) as f32 * (cell_width + CELL_GAP);
            let top = area.top + (k / columns) as f32 * (cell_height + CELL_GAP);
            let cell = rect(left.round(), top, (left + cell_width).round(), top + cell_height);
            let series: Vec<f64> = f.history.iter().map(|s| s.cores.get(k).copied().unwrap_or(0.0) as f64).collect();
            self.plot(t, rect(cell.left, cell.top + band, cell.right, cell.bottom), &series, &[], 100.0, b, false, 1.0)?;
            if band > 0.0 {
                self.text(t, &format!("{load:.0}%"), HEAD_LABEL_LEFT, rect(cell.left, cell.top - 2.0, cell.right, cell.top + band), &b.dim);
            }
        }
        Ok(())
    }

    /// The Overall / Per core switch on the CPU card.
    fn graph_switch(&mut self, t: &ID2D1DeviceContext, card: D2D_RECT_F, f: &Frame, b: &Brushes) {
        let Some(segs) = graph_modes(card) else {
            return;
        };
        let all = rect(segs[0].left, segs[0].top, segs[1].right, segs[1].bottom);
        unsafe { t.DrawRoundedRectangle(&rounded(all.left + 0.5, all.top + 0.5, all.right - 0.5, all.bottom - 0.5, 4.0), &b.line, 1.0, None) };
        for (k, r) in segs.iter().enumerate() {
            let on = (k == 1) == f.cores;
            if on {
                unsafe { t.FillRoundedRectangle(&rounded(r.left + 2.0, r.top + 2.0, r.right - 2.0, r.bottom - 2.0, 3.0), &b.selected) };
            }
            // Hover brightens the label only: a fill would look like the selected segment.
            let bright = on || f.hot == Hot::GraphMode(k);
            let label = GRAPH_MODES[k];
            let inset = ((r.right - r.left - self.width(label, HEAD_LABEL_LEFT)) / 2.0).max(0.0);
            self.text(t, label, HEAD_LABEL_LEFT, rect(r.left + inset, r.top, r.right, r.bottom), if bright { &b.text } else { &b.dim });
        }
        if self.ring_on(f, Focus::GraphMode) {
            self.ring(t, all, 4.0, b);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn graph_scale_is_readable() {
        assert_eq!(super::nice(0.0), 1.0);
        assert_eq!(super::nice(1e6), 1e6);
        assert_eq!(super::nice(1.2e6), 2e6);
        assert_eq!(super::nice(3e6), 5e6);
        assert_eq!(super::nice(7e6), 1e7);
        assert_eq!(super::grid(24, 1100.0, 140.0, 1.6), 12, "24 cores in a wide strip: two rows of 12");
        assert_eq!(super::grid(1, 100.0, 100.0, 1.6), 1);
        assert_eq!(super::grid(24, 338.0, 200.0, 1.6), 6, "a CPU card: four full rows of 6, not five rows of 5");
        assert_eq!(super::uptime(3 * 86_400 + 4 * 3600 + 59), "3 d 4 h");
        assert_eq!(super::uptime(5 * 3600 + 12 * 60), "5 h 12 min");
        let stats = super::readings([("A", 1.0, "a".into()), ("B", 0.0, "b".into()), ("C", 2.0, "c".into()), ("D", 0.0, "d".into())]);
        assert_eq!(stats, [("A", "a".to_owned()), ("C", "c".to_owned())], "a sensor with no reading shows no stat");
    }
}