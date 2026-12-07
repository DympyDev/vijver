//! Keyboard layouts (Pond's KeyboardFeedback via niri's layout events).
//!
//! Windows doesn't broadcast input-language switches to other processes, so this
//! samples the foreground window's layout every 250 ms, and only while more than one
//! layout is installed. A switch (same foreground window, different layout) publishes
//! `keyboard` = { layouts, index } and flashes the feedback card.

use crate::{hub as state, shell};
use serde::Serialize;
use std::time::Duration;
use windows::core::PWSTR;
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Serialize, Clone, PartialEq)]
pub struct KeyboardState {
    pub layouts: Vec<String>,
    pub index: usize,
}

fn layouts() -> Vec<HKL> {
    unsafe {
        let n = GetKeyboardLayoutList(None);
        let mut list = vec![HKL::default(); n.max(0) as usize];
        let got = GetKeyboardLayoutList(Some(&mut list));
        list.truncate(got.max(0) as usize);
        list
    }
}

/// "English (United States)" for the HKL's language.
fn name(hkl: HKL) -> String {
    let lang = (hkl.0 as usize & 0xFFFF) as u32;
    unsafe {
        let mut locale = [0u16; 85];
        let n = LCIDToLocaleName(lang, Some(&mut locale), 0);
        if n == 0 {
            return format!("{lang:04X}");
        }
        let mut display = [0u16; 128];
        let m = GetLocaleInfoEx(PWSTR(locale.as_mut_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut display));
        if m == 0 {
            return String::from_utf16_lossy(&locale[..n as usize - 1]);
        }
        String::from_utf16_lossy(&display[..m as usize - 1])
    }
}

fn names(list: &[HKL]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for &h in list {
        let base = name(h);
        let count = out.iter().filter(|n| n.starts_with(&base)).count();
        out.push(if count == 0 { base } else { format!("{base} ({})", count + 1) });
    }
    out
}

fn foreground_layout() -> (isize, HKL) {
    unsafe {
        let fg = GetForegroundWindow();
        let tid = GetWindowThreadProcessId(fg, None);
        (fg.0 as isize, GetKeyboardLayout(tid))
    }
}

pub fn init() {
    std::thread::spawn(move || {
        let mut last: Option<(isize, HKL)> = None;
        let mut cached_list: Vec<HKL> = Vec::new();
        let mut cached_names: Vec<String> = Vec::new();
        let mut published_index: Option<usize> = None;
        loop {
            let list = layouts();
            if list.len() < 2 {
                last = None;
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            let (fg, hkl) = foreground_layout();
            if hkl.0.is_null() {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let index = list.iter().position(|h| *h == hkl).unwrap_or(0);
            // Only call LCIDToLocaleName / GetLocaleInfoEx when the installed layout list changes.
            let list_changed = list != cached_list;
            if list_changed {
                cached_names = names(&list);
                cached_list = list;
            }
            if list_changed || published_index != Some(index) {
                state::publish("keyboard", &KeyboardState { layouts: cached_names.clone(), index });
                published_index = Some(index);
            }
            if let Some((last_fg, last_hkl)) = last {
                if last_fg == fg && last_hkl != hkl {
                    shell::osd::show("keyboard", cached_names.len());
                }
            }
            last = Some((fg, hkl));
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}
