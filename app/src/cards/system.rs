//! System monitor: CPU, memory, GPU and network, each with its value over a bar graph
//! of the last 30 samples in its own colour (the service samples every
//! `[widgets.system] interval` s). `gpu`, `network`
//! and `graphs` in `[widgets.system]` choose the rows and the graphs; download and
//! upload share one scale. Collapsed: short labels with the value and a small bar
//! (upload left out). A click opens Task Manager unless `click = "nothing"`.

use std::collections::VecDeque;

use crate::config::Config;
use crate::hub;
use crate::services::sysmon::SysMon;
use crate::ui::*;
use nsh_core::prelude::*;

const SAMPLES: usize = 30;
/// A row with its bar graph under the text, and without one (`graphs` off).
const ROW_GRAPH: f32 = 46.0;
const ROW: f32 = 28.0;
const C_ROW: f32 = 34.0;

#[derive(Clone, PartialEq, Default)]
struct History {
    latest: Option<SysMon>,
    cpu: VecDeque<f32>,
    mem: VecDeque<f32>,
    gpu: VecDeque<f32>,
    /// Download and upload together.
    net: VecDeque<f32>,
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() == SAMPLES {
        q.pop_front();
    }
    q.push_back(v);
}

pub fn rate(b: f64) -> String {
    let m = 1024.0 * 1024.0;
    if b >= m { if b >= 10.0 * m { format!("{:.0} MB/s", b / m) } else { format!("{:.1} MB/s", b / m) } } else { format!("{:.0} KB/s", (b / 1024.0).round()) }
}

fn gib(b: u64) -> String {
    let g = b as f64 / 1024f64.powi(3);
    if g >= 10.0 { format!("{g:.0}") } else { format!("{g:.1}") }
}

fn pct(v: f64) -> String {
    format!("{:.0}%", (v * 100.0).round())
}

#[derive(Clone, PartialEq)]
struct Row {
    key: &'static str,
    label: &'static str,
    short: &'static str,
    value: String,
    level: f32,
    series: Vec<f32>,
    scale: f32,
    /// Shown on hover (the network's split); empty for none.
    hint: String,
}

#[derive(Clone, Copy, PartialEq)]
struct Opts {
    gpu: bool,
    network: bool,
    graphs: bool,
    /// A click opens Task Manager (`click = "taskmgr"`, the default) or does nothing
    /// (`"nothing"`).
    task_manager: bool,
}

fn opts(config: Option<Config>) -> Opts {
    let table = config.and_then(|c| c.widgets.get("system").cloned()).unwrap_or_default();
    let flag = |key: &str| table.get(key).and_then(|v| v.as_bool()).unwrap_or(true);
    let task_manager = table.get("click").and_then(|v| v.as_str()).unwrap_or("taskmgr") == "taskmgr";
    Opts { gpu: flag("gpu"), network: flag("network"), graphs: flag("graphs"), task_manager }
}

fn rows(m: &SysMon, h: &History, o: Opts) -> Vec<Row> {
    let mem = if m.mem_total > 0 { m.mem_used as f32 / m.mem_total as f32 } else { 0.0 };
    let mut out = vec![
        Row {
            key: "cpu",
            label: "CPU",
            short: "CPU",
            value: pct(m.cpu),
            level: m.cpu as f32,
            series: h.cpu.iter().copied().collect(),
            scale: 1.0,
            hint: String::new(),
        },
        Row {
            key: "mem",
            label: "Memory",
            short: "RAM",
            value: format!("{} / {} GB", gib(m.mem_used), gib(m.mem_total)),
            level: mem,
            series: h.mem.iter().copied().collect(),
            scale: 1.0,
            hint: String::new(),
        },
    ];
    if let (true, Some(g)) = (o.gpu, m.gpu) {
        out.push(Row { key: "gpu", label: "GPU", short: "GPU", value: pct(g), level: g as f32, series: h.gpu.iter().copied().collect(), scale: 1.0, hint: String::new() });
    }
    if o.network {
        // Download and upload together, to their recent peak (idle traffic still shows
        // its shape); the split is the row's hint.
        let scale = h.net.iter().copied().fold(1.0, f32::max);
        let total = m.down + m.up;
        out.push(Row {
            key: "net",
            label: "Network",
            short: "NET",
            value: rate(total),
            level: total as f32 / scale,
            series: h.net.iter().copied().collect(),
            scale,
            hint: format!("↓ Download  {}\n↑ Upload  {}", rate(m.down), rate(m.up)),
        });
    }
    out
}

/// Each metric's colour in its bar graph.
fn color_of(key: &str, t: &crate::theme::Theme) -> Rgba {
    match key {
        "cpu" => t.accent,
        "mem" => t.status_special,
        "gpu" => t.status_warning,
        _ => t.status_good,
    }
}

/// A bar graph: one 3.6 px bar per sample, 0..scale of the height, newest on the
/// right. Thirty views are cheap natively, and the theme colours them.
fn bars(row: ReadSignal<Row>) -> impl IntoElement {
    // Row key is invariant for a keyed row: avoid re-evaluating 120 bar colours on every sample.
    let key = row.get_untracked().key;
    view().absolute().left(px(12.0)).right(px(12.0)).bottom(px(6.0)).h(px(16.0)).flex_row().items_end().gap(px(1.0)).child(
        (0..SAMPLES)
            .map(|i| {
                view()
                    .w(px(3.6))
                    .rounded(px(1.0))
                    .h(move || {
                        row.with(|r| {
                            let offset = SAMPLES.saturating_sub(r.series.len());
                            px(if i < offset { 0.0 } else { ((r.series[i - offset] / r.scale).clamp(0.0, 1.0) * 16.0).max(1.0) })
                        })
                    })
                    .bg(move || with_theme(|t| fade(color_of(key, t), 0.55)))
                    .into_element()
            })
            .collect::<Vec<_>>(),
    )
}

/// A row's hint (the network's download and upload), shown above it while the pointer
/// rests on it; nothing for a row without one.
fn hint(r: ReadSignal<Row>) -> AnyElement {
    view()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(move || px(theme().panel_radius))
        .bg(tok(|t| t.panel_fill))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .hide_if(move || r.with(|r| r.hint.is_empty()))
        .child(label(move || r.with(|r| SharedString::from(r.hint.clone()))).text_size(px(12.0)).line_height(px(17.0)).tabular_nums().text_color(tok(|t| t.panel_text)))
        .into_element()
}

pub fn system() -> impl IntoElement {
    let state = hub::subscribe::<SysMon>("sysmon");
    let config = hub::subscribe::<Config>("config");
    let opts = computed(move || opts(config.get()));
    let history = signal(History::default());
    effect(move || {
        let Some(m) = state.get() else { return };
        history.update(|h| {
            push(&mut h.cpu, m.cpu as f32);
            push(&mut h.mem, if m.mem_total > 0 { m.mem_used as f32 / m.mem_total as f32 } else { 0.0 });
            push(&mut h.gpu, m.gpu.unwrap_or(0.0) as f32);
            push(&mut h.net, (m.down + m.up) as f32);
            h.latest = Some(m);
        });
    });
    // Derived solely from `history` (which holds `latest`) + `opts`: computes once per sample.
    let all = computed(move || history.with(|h| h.latest.as_ref().map(|m| rows(m, h, opts.get())).unwrap_or_default()));
    let hp = move || collapse_height(progress());
    let collapsed = computed(move || progress() >= 0.56);

    // The label and value over the row's bar graph (a row of text alone with `graphs` off).
    let row_h = move || if opts.get().graphs { ROW_GRAPH } else { ROW };
    let row = move |r: ReadSignal<Row>, i: ReadSignal<usize>| {
        let lbl = r.get_untracked().label;
        view()
            .absolute()
            .left(px(0.0))
            .right(px(0.0))
            .top(move || px(4.0 + i.get() as f32 * row_h()))
            .h(move || px(row_h()))
            .opacity(move || 1.0 - ramp(progress(), 0.3, 0.56))
            .child(label(lbl).absolute().left(px(12.0)).top(px(7.0)).text_size(px(11.0)).text_color(tok(|t| fade(t.card_text, 0.55))))
            .child(
                label(move || r.with(|r| SharedString::from(r.value.clone())))
                    .absolute()
                    .right(px(12.0))
                    .top(px(6.0))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .tabular_nums()
                    .number_of_lines(1)
                    .text_color(tok(|t| t.card_text)),
            )
            .child(when(move || opts.get().graphs, move || bars(r)))
            .tooltip(hint(r))
    };

    let compact = move |r: ReadSignal<Row>, i: ReadSignal<usize>| {
        let short = r.get_untracked().short;
        let number = move || {
            r.with(|r| {
                SharedString::from(if r.key == "net" { r.value.replace(' ', "").replace("/s", "") } else { pct(r.level as f64) })
            })
        };
        view()
            .absolute()
            .left(px(4.0))
            .w(px(40.0))
            .h(px(30.0))
            .top(move || px(6.0 + i.get() as f32 * C_ROW))
            .items_center()
            .gap(px(2.0))
            .child(label(short).text_size(px(8.0)).text_color(tok(|t| fade(t.card_text, 0.5))))
            .child(label(number).text_size(px(10.0)).font_weight(FontWeight::MEDIUM).tabular_nums().number_of_lines(1).text_color(tok(|t| t.card_text)))
            .child(
                view()
                    .w(px(28.0))
                    .h(px(3.0))
                    .rounded(move || px(2.0 * with_theme(|t| t.control_roundness)))
                    .overflow_hidden()
                    .bg(tok(|t| t.el.meter_track))
                    .child(view().h_full().w(move || px(28.0 * r.with(|r| r.level.clamp(0.0, 1.0)))).bg(tok(|t| t.el.meter_fill))),
            )
            .tooltip(hint(r))
    };

    card()
        .h(move || {
            let n = all.with(|a| a.len());
            if n == 0 {
                return px(48.0);
            }
            px(lerp(8.0 + n as f32 * row_h(), 8.0 + n as f32 * C_ROW, hp()))
        })
        .child(
            label("Reading system load…")
                .absolute()
                .left(px(16.0))
                .top(px(16.0))
                .text_size(px(12.0))
                .number_of_lines(1)
                .text_color(tok(|t| fade(t.card_text, 0.5)))
                .hide_if(move || state.with(|s| s.is_some())),
        )
        .on_press(move || {
            if opts.get().task_manager {
                open_task_manager();
            }
        })
        .child(view().absolute().inset_0().hide_if(move || collapsed.get()).child(each(move || all.get(), |r: &Row| r.key, row)))
        .child(view().absolute().inset_0().hide_if(move || !collapsed.get()).child(each(move || all.get(), |r: &Row| r.key, compact)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(gpu: Option<f64>) -> SysMon {
        SysMon { cpu: 0.37, gpu, mem_used: 30 * 1024u64.pow(3), mem_total: 56 * 1024u64.pow(3), down: 22.0 * 1024.0, up: 2.5 * 1024.0 * 1024.0, ..Default::default() }
    }

    #[test]
    fn the_settings_choose_the_rows() {
        let h = History::default();
        let keys = |m: &SysMon, o: Opts| rows(m, &h, o).iter().map(|r| r.key).collect::<Vec<_>>();
        let all = Opts { gpu: true, network: true, graphs: true, task_manager: true };
        assert_eq!(keys(&sample(Some(0.1)), all), ["cpu", "mem", "gpu", "net"]);
        // No GPU reading (no counters): no row.
        assert_eq!(keys(&sample(None), all), ["cpu", "mem", "net"]);
        assert_eq!(keys(&sample(Some(0.1)), Opts { gpu: false, network: false, graphs: true, task_manager: true }), ["cpu", "mem"]);
    }

    #[test]
    fn rows_follow_the_settings_and_readings() {
        let r = rows(&sample(Some(0.1)), &History::default(), Opts { gpu: true, network: true, graphs: true, task_manager: true });
        assert_eq!(r[0].value, "37%");
        assert_eq!(r[1].value, "30 / 56 GB");
        assert_eq!(r[3].value, "2.5 MB/s");
        // The network row is both directions; its hint splits them.
        assert_eq!(r[3].hint, "↓ Download  22 KB/s\n↑ Upload  2.5 MB/s");
    }
}

/// Task Manager, through the shell: it asks to run elevated, which a plain process start
/// can't give it (Windows elevates it without asking for administrators).
fn open_task_manager() {
    std::thread::spawn(|| {
        if let Err(e) = crate::services::open_uri("taskmgr.exe") {
            log::warn!("system monitor: {e}");
        }
    });
}
