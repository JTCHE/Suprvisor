//! Layout in DIPs: where each part of the window is. No drawing here, so it is testable.

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use super::*;
use crate::settings::Settings;
use crate::table::{Col, NUMS, Row};

/// Navigation pane width: icons only, or icons and labels.
pub fn nav_width(open: bool) -> f32 {
    if open { 200.0 } else { 48.0 }
}

/// Name's narrowest width: while dragging, and in a narrow window.
pub const NAME_MIN: f32 = 120.0;

/// Left and right edges of the shown columns: Name first, then the others in their order, from
/// the content layer's left edge `x0`, scrolled left by `hscroll`. Name is at least its own width
/// and fills the space the others leave. Past the window's right edge, the columns overflow.
pub fn columns(x0: f32, width: f32, s: &Settings, hscroll: f32) -> Vec<(Col, f32, f32)> {
    let shown: Vec<(Col, f32)> = s.order.iter().filter_map(|&c| c.num().filter(|&i| !s.hidden[i]).map(|i| (c, s.widths[i]))).collect();
    let sum: f32 = shown.iter().map(|c| c.1).sum();
    let left = x0 + PAD - hscroll;
    let mut x = left + s.name_width.max(width - PAD - BAR - (x0 + PAD) - sum);
    let mut out = vec![(Col::Name, left, x)];
    for (c, w) in shown {
        out.push((c, x, x + w));
        x += w;
    }
    out
}

/// How far the columns reach past the window's right edge.
pub fn overflow(x0: f32, width: f32, s: &Settings) -> f32 {
    let right = columns(x0, width, s, 0.0).last().map_or(0.0, |c| c.2);
    (right - (width - PAD - BAR)).max(0.0)
}

/// Left and right of the horizontal scroll bar thumb on the track `l..r`, at the content layer's
/// bottom edge; None when the columns fit.
pub fn hthumb(l: f32, r: f32, overflow: f32, hscroll: f32) -> Option<(f32, f32)> {
    if overflow < 0.5 {
        return None;
    }
    let track = r - l;
    let len = (track * track / (track + overflow)).max(24.0);
    let x = l + (track - len) * (hscroll / overflow).clamp(0.0, 1.0);
    Some((x, x + len))
}

/// Widths and Name width after dragging a separator by `d` DIPs from `start` and `name`, as in
/// Task Manager. `left` and `right` are the columns beside it, by `Col::num`; `left` None is Name.
/// The column on the left follows the separator. To the right, the right column shrinks to its
/// content width `fit`; past that, the columns after it slide right and overflow. To the left,
/// the left column shrinks to its content, then Name (to NAME_MIN); the space they give first takes
/// back the `overflow` (the columns after the separator slide back), then widens the right column.
pub fn resize(start: [f32; NUMS.len()], name: f32, left: Option<usize>, right: usize, d: f32, fit: [f32; NUMS.len()], overflow: f32) -> ([f32; NUMS.len()], f32) {
    // A column already narrower than its content does not jump to it.
    let room = |i: usize| (start[i] - fit[i].min(start[i])).max(0.0);
    let (mut w, mut n) = (start, name);
    if d >= 0.0 {
        match left {
            Some(l) => w[l] += d,
            None => n += d,
        }
        w[right] -= d.min(room(right));
    } else {
        let d = -d;
        let from_left = left.map_or(0.0, |l| d.min(room(l)));
        if let Some(l) = left {
            w[l] -= from_left;
        }
        let from_name = (d - from_left).min((name - NAME_MIN).max(0.0));
        n -= from_name;
        w[right] += (from_left + from_name - overflow).max(0.0);
    }
    (w, n)
}

pub const MIN_WIDTH: f32 = 40.0;

/// Search box left and right edges: centered in the title bar, between the app name and the
/// caption buttons.
pub fn search(width: f32) -> (f32, f32) {
    let w = (width - 140.0 - 3.0 * CAPTION.0 - 16.0).clamp(120.0, 412.0);
    let l = ((width - w) / 2.0).max(140.0);
    (l, l + w)
}

/// Width of the clear button at the search box's right end, shown while there is text.
pub const CLEAR: f32 = 32.0;

/// Caption button under a point: 0 minimize, 1 maximize, 2 close.
pub fn caption_at(x: f32, y: f32, width: f32) -> Option<usize> {
    let x0 = width - 3.0 * CAPTION.0;
    (y < CAPTION.1 && x >= x0).then(|| (((x - x0) / CAPTION.0) as usize).min(2))
}

/// Navigation pane rows: 0 the menu button, 1 Processes, 2 Performance, 3 Windows Task Manager
/// (at the bottom). Top and bottom of row `k` in a window `height` DIPs tall.
pub fn nav_row(k: usize, height: f32) -> (f32, f32) {
    // The bottom item keeps the same 4 DIP inset from the bottom edge as from the left edge.
    let top = if k == 3 { (height - NAV_ROW).max(NAV_TOP + 3.0 * NAV_ROW) } else { NAV_TOP + k as f32 * NAV_ROW };
    (top, top + NAV_ROW - 4.0)
}

pub const NAV_ITEMS: usize = 4;

/// Navigation pane labels, by row. The open pane shows them; the closed pane, as tooltips.
pub const NAV_LABELS: [&str; NAV_ITEMS] = ["", "Processes", "Performance", "Windows Task Manager"];

/// The six Performance cards under the page header, in the column count that gives the
/// biggest cards. Edges on whole DIPs, so 1 DIP lines stay crisp.
pub fn cards(nav_w: f32, width: f32, height: f32) -> Vec<D2D_RECT_F> {
    // The page margin is the card gap; the left edge lines up with the page title.
    let (x0, y0, x1, y1) = (nav_w + CARD_GAP, TOP + CARD_GAP, width - CARD_GAP, height - CARD_GAP);
    let columns = grid(6, x1 - x0, y1 - y0, 1.4);
    let rows = 6usize.div_ceil(columns);
    let card_width = (x1 - x0 - CARD_GAP * (columns - 1) as f32) / columns as f32;
    let card_height = (y1 - y0 - CARD_GAP * (rows - 1) as f32) / rows as f32;
    (0..6)
        .map(|i| {
            let left = x0 + (i % columns) as f32 * (card_width + CARD_GAP);
            let top = y0 + (i / columns) as f32 * (card_height + CARD_GAP);
            rect(left.round(), top.round(), (left + card_width).round(), (top + card_height).round())
        })
        .collect()
}

/// Columns for a grid of `n` cells in a `w` x `h` area: the count that gives the biggest cells
/// with a width about `aspect` times their height. A count that fills every row wins when its
/// cells are at most 15% smaller.
pub fn grid(n: usize, w: f32, h: f32, aspect: f32) -> usize {
    let n = n.max(1);
    let size = |c: usize| (w / c as f32 / aspect).min(h / n.div_ceil(c) as f32);
    let by_size = |&a: &usize, &b: &usize| size(a).total_cmp(&size(b));
    let best = (1..=n).max_by(by_size).unwrap_or(1);
    (1..=n).filter(|c| n % c == 0 && size(*c) >= 0.85 * size(best)).max_by(by_size).unwrap_or(best)
}

/// Performance card spacing. One token, the padding, also parts the groups (name and value,
/// graph, stats) and the cards. Inside a group the gap is tight.
pub const CARD_PAD: f32 = 16.0;
pub const CARD_GAP: f32 = CARD_PAD;
pub const CARD_RADIUS: f32 = 8.0;
pub const STAT_LABEL: f32 = 18.0; // the label line of a stat; its value line follows
pub const STAT_ROW_GAP: f32 = 8.0;
pub const STAT_GAP: f32 = 12.0; // least space between two stat columns
/// A graph shorter than this shows no history: the stats give way first.
pub const MIN_GRAPH: f32 = 48.0;

/// The parts of a Performance card, top to bottom.
pub struct CardParts {
    pub title: D2D_RECT_F,
    pub value: D2D_RECT_F,
    pub graph: D2D_RECT_F,
    pub stats: D2D_RECT_F,
}

/// The parts of `card` with `stat_rows` rows of stats under the graph.
pub fn card_parts(card: D2D_RECT_F, stat_rows: usize) -> CardParts {
    let (left, right) = (card.left + CARD_PAD, card.right - CARD_PAD);
    let title = rect(left, card.top + CARD_PAD - 2.0, right, card.top + CARD_PAD + 16.0);
    let value = rect(left, title.bottom, right, title.bottom + 32.0);
    let stats_height = stat_rows as f32 * 2.0 * STAT_LABEL + stat_rows.saturating_sub(1) as f32 * STAT_ROW_GAP;
    let stats = rect(left, card.bottom - CARD_PAD - stats_height, right, card.bottom - CARD_PAD + 2.0);
    let graph_top = value.bottom + CARD_PAD - 4.0;
    let graph_bottom = if stat_rows == 0 { card.bottom - CARD_PAD } else { stats.top - CARD_PAD + 2.0 };
    CardParts { title, value, graph: rect(left, graph_top, right, graph_bottom.max(graph_top)), stats }
}

/// The most rows of stats, up to `wanted`, that leave the graph at least MIN_GRAPH tall.
pub fn stat_rows(card: D2D_RECT_F, wanted: usize) -> usize {
    let graph_height = |rows: usize| {
        let graph = card_parts(card, rows).graph;
        graph.bottom - graph.top
    };
    (0..=wanted).rev().find(|&rows| graph_height(rows) >= MIN_GRAPH).unwrap_or(0)
}

/// Whether `card` is tall enough to show its graph.
pub fn graph_shown(card: D2D_RECT_F) -> bool {
    let graph = card_parts(card, 0).graph;
    graph.bottom - graph.top >= MIN_GRAPH
}

/// The CPU card's graph switch, at the right of its value line, by mode: 0 overall, 1 per core.
pub const GRAPH_MODES: [&str; 2] = ["Overall", "Per core"];

/// None when the card is too short for a graph: then there is nothing to switch.
pub fn graph_modes(card: D2D_RECT_F) -> Option<[D2D_RECT_F; 2]> {
    let value = card_parts(card, 0).value;
    // Centred on the cap height of the value, not on its line box.
    let (top, right) = (value.top + 5.0, value.right);
    let bottom = top + 24.0;
    // Segments narrow in a narrow card, so the switch keeps clear of a value as wide as "100%".
    let segment = ((value.right - value.left - 72.0) / 2.0).clamp(56.0, 68.0).floor();
    graph_shown(card).then(|| [rect(right - 2.0 * segment, top, right - segment, bottom), rect(right - segment, top, right, bottom)])
}

/// Navigation pane row under a point.
pub fn nav_at(x: f32, y: f32, nav_w: f32, height: f32) -> Option<usize> {
    if x >= nav_w || y < NAV_TOP {
        return None;
    }
    (0..NAV_ITEMS).find(|&k| {
        let (t, b) = nav_row(k, height);
        (t..b).contains(&y)
    })
}

/// Page header buttons, laid out right to left from their label widths: (id, rect). 0 Run new
/// task, 1 End task. A button is its icon and label with even padding, as in Task Manager.
pub fn commands(width: f32, label_widths: &[f32]) -> Vec<(usize, D2D_RECT_F)> {
    let mut right = width - PAD;
    let mut out: Vec<(usize, D2D_RECT_F)> = Vec::new();
    for (k, w) in label_widths.iter().enumerate().rev() {
        let left = (right - COMMAND_LABEL_X - w - COMMAND_PAD).floor();
        out.insert(0, (k, rect(left, TITLE + 10.0, right, TITLE + 42.0)));
        right = left - 4.0;
    }
    out
}

/// Page header button insets: the icon starts at COMMAND_PAD, the label at COMMAND_LABEL_X.
pub const COMMAND_PAD: f32 = 11.0;
pub const COMMAND_LABEL_X: f32 = 39.0;

/// Search box text area, left and right edges: after the magnifier, before the clear button.
pub fn search_text(width: f32, has_text: bool) -> (f32, f32) {
    let (l, r) = search(width);
    (l + 34.0, r - if has_text { CLEAR + 4.0 } else { 10.0 })
}

/// Rows that fit in a client area `height` DIPs tall.
pub fn rows_visible(height: f32) -> usize {
    ((height - TOP - HEAD) / ROW).floor().max(0.0) as usize
}

/// Top and bottom of the scroll bar thumb; None when every row fits.
pub fn thumb(height: f32, rows: usize, scroll: f32) -> Option<(f32, f32)> {
    let n = rows_visible(height);
    if rows <= n {
        return None;
    }
    let (top, h) = (TOP + HEAD, height - TOP - HEAD);
    let len = (h * n as f32 / rows as f32).max(24.0);
    let y = top + (h - len) * (scroll / (rows - n) as f32).clamp(0.0, 1.0);
    Some((y, y + len))
}

/// Left edge of a row's expand chevron. The icon follows 20 DIPs later, the label 24 after that.
/// Each level indents by one chevron, so a group's rows start under its label.
pub fn chevron_x(row: &Row, name_x0: f32) -> f32 {
    name_x0 + row.depth as f32 * INDENT
}

#[cfg(test)]
mod tests {
    use crate::table::Col;

    #[test]
    fn resize_moves_one_separator() {
        let w = [72.0, 96.0, 64.0, 96.0, 128.0, 64.0, 64.0];
        let fit = [40.0; 7];
        let r = |left, right, d, fit, overflow| super::resize(w, 400.0, left, right, d, fit, overflow);
        // CPU|Memory 20 right: CPU wider, Memory narrower, the rest still.
        assert_eq!(r(Some(0), 1, 20.0, fit, 0.0).0, [92.0, 76.0, 64.0, 96.0, 128.0, 64.0, 64.0]);
        // Far right: Memory stops at its content width, CPU keeps growing: the rest overflows.
        assert_eq!(r(Some(0), 1, 500.0, fit, 0.0).0[..2], [572.0, 40.0]);
        // Name|CPU 30 left: CPU wider (Name gives the space), never Name under 120.
        assert_eq!(r(None, 0, -30.0, fit, 0.0), ([102.0, 96.0, 64.0, 96.0, 128.0, 64.0, 64.0], 370.0));
        assert_eq!(r(None, 0, -1000.0, fit, 0.0).0[0], 352.0);
        // Name|CPU 1000 right: Name follows, CPU stops at its content.
        assert_eq!(r(None, 0, 1000.0, fit, 0.0), ([40.0, 96.0, 64.0, 96.0, 128.0, 64.0, 64.0], 1400.0));
        // Disk|Network 100 left, Disk content 80: Disk shrinks to 80, then Name gives the other 52
        // and the columns left of Disk slide.
        let fit = [40.0, 40.0, 40.0, 40.0, 80.0, 40.0, 40.0];
        assert_eq!(r(Some(4), 5, -100.0, fit, 0.0), ([72.0, 96.0, 64.0, 96.0, 80.0, 164.0, 64.0], 348.0));
        // The same with 30 of overflow: the overflow goes first, Network grows by the other 70.
        assert_eq!(r(Some(4), 5, -100.0, fit, 30.0).0[4..6], [80.0, 134.0]);
        // A column already under its content does not grow back: Name gives it all.
        let fit = [40.0, 40.0, 40.0, 40.0, 200.0, 40.0, 40.0];
        assert_eq!(r(Some(4), 5, -100.0, fit, 0.0).0[4..6], [128.0, 164.0]);
    }

    #[test]
    fn columns_follow_order_and_visibility() {
        let mut s = crate::settings::Settings::default();
        s.order.swap(0, 6); // PID first, CPU last
        s.hidden[2] = true; // GPU
        let c = super::columns(48.0, 1000.0, &s, 0.0);
        let names: Vec<Col> = c.iter().map(|c| c.0).collect();
        assert_eq!(names, [Col::Name, Col::Pid, Col::Ram, Col::Vram, Col::Disk, Col::Net, Col::Cpu]);
        assert_eq!(c.last().unwrap().2, 1000.0 - super::PAD - super::BAR, "Name fills: the last column ends at the edge");
        assert!(c.windows(2).all(|p| p[0].2 == p[1].1), "no gaps");
        assert_eq!(c[0].1, 48.0 + super::PAD);
        assert_eq!(super::overflow(48.0, 1000.0, &s), 0.0);
        // A narrow window: Name keeps its width and the columns overflow; scrolling moves them all.
        let c = super::columns(48.0, 500.0, &s, 30.0);
        assert_eq!(c[0].2 - c[0].1, s.name_width);
        assert_eq!(c[0].1, 48.0 + super::PAD - 30.0);
        let over = super::overflow(48.0, 500.0, &s);
        assert_eq!(over, 48.0 + super::PAD + s.name_width + 600.0 - (500.0 - super::PAD - super::BAR));
        assert!(super::hthumb(48.0, 488.0, over, 0.0).is_some());
        assert!(super::hthumb(48.0, 488.0, 0.0, 0.0).is_none());
    }
}
