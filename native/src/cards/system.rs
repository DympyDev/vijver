//! System monitor (the Svelte port's `SystemCard.svelte`): CPU, memory, GPU and network,
//! each a row with its value over a filled sparkline of the last 30 samples (the
//! service samples every `[widgets.system] interval` s). `gpu`, `network` and `graphs`
//! in `[widgets.system]` choose the rows and the graphs; download and upload share one
//! scale. Collapsed: short labels with the value and a small bar (upload left out).

use std::collections::VecDeque;

use crate::config::Config;
use crate::hub;
use crate::services::sysmon::SysMon;
use crate::ui::*;
use nsh_core::prelude::*;

const SAMPLES: usize = 30;
const ROW: f32 = 30.0;
const C_ROW: f32 = 34.0;

#[derive(Clone, PartialEq, Default)]
struct History {
    cpu: VecDeque<f32>,
    mem: VecDeque<f32>,
    gpu: VecDeque<f32>,
    down: VecDeque<f32>,
    up: VecDeque<f32>,
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() == SAMPLES {
        q.pop_front();
    }
    q.push_back(v);
}

fn rate(b: f64) -> String {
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
}

#[derive(Clone, Copy, PartialEq)]
struct Opts {
    gpu: bool,
    network: bool,
    graphs: bool,
}

fn opts(config: Option<Config>) -> Opts {
    let table = config.and_then(|c| c.widgets.get("system").cloned()).unwrap_or_default();
    let flag = |key: &str| table.get(key).and_then(|v| v.as_bool()).unwrap_or(true);
    Opts { gpu: flag("gpu"), network: flag("network"), graphs: flag("graphs") }
}

fn rows(m: &SysMon, h: &History, o: Opts) -> Vec<Row> {
    let mem = if m.mem_total > 0 { m.mem_used as f32 / m.mem_total as f32 } else { 0.0 };
    let mut out = vec![
        Row { key: "cpu", label: "CPU", short: "CPU", value: pct(m.cpu), level: m.cpu as f32, series: h.cpu.iter().copied().collect(), scale: 1.0 },
        Row {
            key: "mem",
            label: "Memory",
            short: "RAM",
            value: format!("{} / {} GB", gib(m.mem_used), gib(m.mem_total)),
            level: mem,
            series: h.mem.iter().copied().collect(),
            scale: 1.0,
        },
    ];
    if let (true, Some(g)) = (o.gpu, m.gpu) {
        out.push(Row { key: "gpu", label: "GPU", short: "GPU", value: pct(g), level: g as f32, series: h.gpu.iter().copied().collect(), scale: 1.0 });
    }
    if o.network {
        let scale = h.down.iter().chain(h.up.iter()).copied().fold(128.0 * 1024.0, f32::max);
        out.push(Row { key: "down", label: "Download", short: "↓", value: rate(m.down), level: m.down as f32 / scale, series: h.down.iter().copied().collect(), scale });
        out.push(Row { key: "up", label: "Upload", short: "↑", value: rate(m.up), level: m.up as f32 / scale, series: h.up.iter().copied().collect(), scale });
    }
    out
}

/// A filled sparkline in a 140 × 26 box (0..scale is the full height), as an SVG
/// `data:` URL in the accent colour; empty with fewer than two samples.
fn spark(series: &[f32], scale: f32, accent: Rgba) -> String {
    if series.len() < 2 {
        return String::new();
    }
    let (w, h) = (140.0f32, 26.0f32);
    let step = w / (SAMPLES - 1) as f32;
    let x0 = w - (series.len() - 1) as f32 * step;
    let pts: Vec<String> = series.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", x0 + i as f32 * step, h - (v / scale).min(1.0) * (h - 2.0))).collect();
    let rgb = |a: f32| format!("rgba({},{},{},{a})", (accent.r * 255.0) as u8, (accent.g * 255.0) as u8, (accent.b * 255.0) as u8);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="140" height="26" viewBox="0 0 140 26" preserveAspectRatio="none"><path d="M{x0:.1},{h} L{} L{w},{h} Z" fill="{}" stroke="{}" stroke-width="1"/></svg>"#,
        pts.join(" L"),
        rgb(0.22),
        rgb(0.6)
    );
    use base64::Engine;
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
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
            push(&mut h.down, m.down as f32);
            push(&mut h.up, m.up as f32);
        });
    });
    let all = computed(move || state.get().map(|m| rows(&m, &history.get(), opts.get())).unwrap_or_default());
    let compact_rows = computed(move || all.get().into_iter().filter(|r| r.key != "up").collect::<Vec<_>>());
    let hp = move || collapse_height(progress());
    let collapsed = move || progress() >= 0.56;

    let row = move |r: ReadSignal<Row>, i: ReadSignal<usize>| {
        view()
            .absolute()
            .left(px(8.0))
            .right(px(8.0))
            .top(move || px(6.0 + i.get() as f32 * ROW))
            .h(px(26.0))
            .px(px(6.0))
            .rounded(px(6.0))
            .overflow_hidden()
            .flex_row()
            .items_center()
            .opacity(move || 1.0 - ramp(progress(), 0.3, 0.56))
            .child(when(
                move || opts.get().graphs && r.with(|r| r.series.len() >= 2),
                move || {
                    image(move || SharedString::from(r.with(|r| spark(&r.series, r.scale, theme().accent))))
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::None)
                },
            ))
            .child(label(move || SharedString::from(r.get().label)).flex_1().text_size(px(12.0)).text_color(tok(|t| fade(t.card_text, 0.6))))
            .child(
                label(move || SharedString::from(r.get().value))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .tabular_nums()
                    .number_of_lines(1)
                    .text_color(tok(|t| t.card_text)),
            )
    };

    let compact = move |r: ReadSignal<Row>, i: ReadSignal<usize>| {
        let number = move || {
            let r = r.get();
            if r.key == "down" { r.value.replace(' ', "").replace("/s", "") } else { pct(r.level as f64) }
        };
        view()
            .absolute()
            .left(px(4.0))
            .w(px(40.0))
            .h(px(30.0))
            .top(move || px(6.0 + i.get() as f32 * C_ROW))
            .items_center()
            .gap(px(2.0))
            .child(label(move || SharedString::from(r.get().short)).text_size(px(8.0)).text_color(tok(|t| fade(t.card_text, 0.5))))
            .child(label(move || SharedString::from(number())).text_size(px(10.0)).font_weight(FontWeight::MEDIUM).tabular_nums().number_of_lines(1).text_color(tok(|t| t.card_text)))
            .child(
                view()
                    .w(px(28.0))
                    .h(px(3.0))
                    .rounded(move || px(2.0 * theme().control_roundness))
                    .overflow_hidden()
                    .bg(tok(|t| fade(t.card_text, 0.15)))
                    .child(view().h_full().w(move || px(28.0 * r.get().level.clamp(0.0, 1.0))).bg(tok(|t| t.accent))),
            )
    };

    card()
        .h(move || {
            if state.get().is_none() {
                return px(48.0);
            }
            px(lerp(12.0 + all.get().len() as f32 * ROW, 8.0 + compact_rows.get().len() as f32 * C_ROW, hp()))
        })
        .child(
            label("Reading system load…")
                .absolute()
                .left(px(16.0))
                .top(px(16.0))
                .text_size(px(12.0))
                .number_of_lines(1)
                .text_color(tok(|t| fade(t.card_text, 0.5)))
                .hide_if(move || state.get().is_some()),
        )
        .child(view().absolute().inset_0().hide_if(collapsed).child(each(move || all.get(), |r: &Row| r.key, row)))
        .child(view().absolute().inset_0().hide_if(move || !collapsed()).child(each(move || compact_rows.get(), |r: &Row| r.key, compact)))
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
        let all = Opts { gpu: true, network: true, graphs: true };
        assert_eq!(keys(&sample(Some(0.1)), all), ["cpu", "mem", "gpu", "down", "up"]);
        // No GPU reading (no counters): no row, as in the Tauri card.
        assert_eq!(keys(&sample(None), all), ["cpu", "mem", "down", "up"]);
        assert_eq!(keys(&sample(Some(0.1)), Opts { gpu: false, network: false, graphs: true }), ["cpu", "mem"]);
    }

    #[test]
    fn values_read_as_in_the_tauri_card() {
        let r = rows(&sample(Some(0.1)), &History::default(), Opts { gpu: true, network: true, graphs: true });
        assert_eq!(r[0].value, "37%");
        assert_eq!(r[1].value, "30 / 56 GB");
        assert_eq!(r[3].value, "22 KB/s");
        assert_eq!(r[4].value, "2.5 MB/s");
    }
}
