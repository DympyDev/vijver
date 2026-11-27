//! System monitor: CPU, memory and network with a bar graph of the last 30
//! samples each (the service samples every `[widgets.system] interval` s).

use std::collections::VecDeque;

use crate::hub;
use crate::services::sysmon::SysMon;
use crate::ui::*;
use nsh_core::prelude::*;

const SAMPLES: usize = 30;
const ROW: f32 = 46.0;

#[derive(Clone, PartialEq, Default)]
struct History {
    cpu: VecDeque<f32>,
    mem: VecDeque<f32>,
    net: VecDeque<f32>,
    last: SysMon,
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() == SAMPLES {
        q.pop_front();
    }
    q.push_back(v);
}

fn rate(bytes: f64) -> String {
    let b = bytes.max(0.0);
    if b >= 1e6 { format!("{:.1} MB/s", b / 1e6) } else if b >= 1e3 { format!("{:.0} kB/s", b / 1e3) } else { format!("{b:.0} B/s") }
}

/// A bar graph: one 3px bar per sample, 0..1 of the height. Thirty views is
/// cheap natively, and it stays a plain layout the theme can colour.
fn bars(series: impl Fn() -> Vec<f32> + 'static, color: impl Fn() -> Rgba + Copy + 'static) -> impl IntoElement {
    let series = std::rc::Rc::new(series);
    view().absolute().left(px(12.0)).right(px(12.0)).bottom(px(6.0)).h(px(16.0)).flex_row().items_end().gap(px(1.0)).child(
        (0..SAMPLES)
            .map(|i| {
                let series = series.clone();
                view()
                    .w(px(3.6))
                    .rounded(px(1.0))
                    .h(move || {
                        let s = series();
                        let offset = SAMPLES - s.len();
                        px(if i < offset { 0.0 } else { (s[i - offset].clamp(0.0, 1.0) * 16.0).max(1.0) })
                    })
                    .bg(move || fade(color(), 0.55))
                    .into_element()
            })
            .collect::<Vec<_>>(),
    )
}

pub fn system() -> impl IntoElement {
    let state = hub::subscribe::<SysMon>("sysmon");
    let history = signal(History::default());
    effect(move || {
        let Some(m) = state.get() else { return };
        history.update(|h| {
            push(&mut h.cpu, m.cpu as f32);
            push(&mut h.mem, if m.mem_total > 0 { m.mem_used as f32 / m.mem_total as f32 } else { 0.0 });
            push(&mut h.net, m.down as f32);
            h.last = m;
        });
    });
    let hp = move || collapse_height(progress());
    let collapsed = move || progress() >= 0.56;

    let row = |title: &'static str, value: Box<dyn Fn(&History) -> String>, series: fn(&History) -> Vec<f32>, color: fn(&crate::theme::Theme) -> Rgba| {
        view()
            .h(px(ROW))
            .child(label(title).absolute().left(px(12.0)).top(px(7.0)).text_size(px(11.0)).text_color(tok(|t| fade(t.card_text, 0.55))))
            .child(
                label(move || SharedString::from(value(&history.get())))
                    .absolute()
                    .right(px(12.0))
                    .top(px(6.0))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .tabular_nums(),
            )
            .child(bars(move || series(&history.get()), move || color(&theme())))
    };

    let net_series = |h: &History| {
        let max = h.net.iter().cloned().fold(1.0f32, f32::max);
        h.net.iter().map(|v| v / max).collect()
    };

    let expanded = view()
        .pt(px(4.0))
        .hide_if(collapsed)
        .opacity(move || 1.0 - ramp(collapse_width(progress()), 0.0, 0.4))
        .child(row("CPU", Box::new(|h| format!("{:.0}%", h.last.cpu * 100.0)), |h| h.cpu.iter().cloned().collect(), |t| t.accent))
        .child(row(
            "Memory",
            Box::new(|h| format!("{:.1} GB", h.last.mem_used as f64 / 1_073_741_824.0)),
            |h| h.mem.iter().cloned().collect(),
            |t| t.status_special,
        ))
        .child(row("Network", Box::new(|h| rate(h.last.down)), net_series, |t| t.status_good));

    let compact = |top: f32, value: Box<dyn Fn(&History) -> String>| {
        label(move || SharedString::from(value(&history.get())))
            .absolute()
            .left(px(0.0))
            .right(px(0.0))
            .top(px(top))
            .text_center()
            .text_size(px(11.0))
            .tabular_nums()
            .opacity(move || hp())
    };
    let collapsed_view = view()
        .hide_if(move || !collapsed())
        .h(px(84.0))
        .child(compact(10.0, Box::new(|h| format!("{:.0}", h.last.cpu * 100.0))))
        .child(compact(36.0, Box::new(|h| format!("{:.0}", h.last.mem_used as f64 * 100.0 / h.last.mem_total.max(1) as f64))))
        .child(compact(62.0, Box::new(|h| format!("{:.0}", h.last.down / 1e6))));

    card()
        .h(move || px(lerp(4.0 + 3.0 * ROW + 4.0, 84.0, hp())))
        .hide_if(move || state.get().is_none())
        .child(expanded)
        .child(collapsed_view)
}
