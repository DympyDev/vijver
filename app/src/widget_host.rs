//! Where a widget's view sits in the sidebar: an NSH native component,
//! `vijver.widget`, in the widget's card (widgets.rs `widget_card`). It brings a window
//! of its own, a plain container, which NSH makes a child of the sidebar's window and
//! moves, clips (to the card's rounded corners) and hides with the card's view after
//! every frame. The widget's AppView lives in that container and fills it.
//!
//! NSH asks for the window as soon as it makes the component, before its props, so the
//! container comes first and the view once the `key` prop says which widget: the card
//! leaves what the view starts with in [`PENDING`] under that key. A new key (the
//! widget's permissions changed) starts it again; the component going (the card
//! going) stops it.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use nsh_platform_windows::{ComponentContext, Components, NativeComponent};
use serde_json::Value;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_CHILD, GetClientRect, GetWindow, MoveWindow, RegisterClassW, WINDOW_EX_STYLE, WM_ERASEBKGND, WM_SIZE,
    WNDCLASSW, WS_CLIPCHILDREN, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::widgets::{self, Start};

/// The component's name, for `native(COMPONENT)`.
pub const COMPONENT: &str = "vijver.widget";

/// What each widget view starts with, by the key the card gives its component.
pub static PENDING: Mutex<Option<HashMap<String, Start>>> = Mutex::new(None);

/// Register the component (before `run_app`, through `set_components`).
pub fn register(components: &Components) {
    components.register(COMPONENT, std::rc::Rc::new(|_: ComponentContext| Box::new(WidgetHost::new()) as Box<dyn NativeComponent>));
}

/// Leave what a view starts with for the component that gets `key`.
pub fn prepare(key: String, start: Start) {
    PENDING.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, start);
}

struct WidgetHost {
    container: Option<HWND>,
    /// The component's key, and the instance the view runs as (`name@sidebar`).
    key: Option<String>,
    instance: Option<String>,
}

impl WidgetHost {
    fn new() -> Self {
        WidgetHost { container: container(), key: None, instance: None }
    }

    fn stop(&mut self) {
        if let Some(instance) = self.instance.take() {
            widgets::stop(instance);
        }
    }
}

impl NativeComponent for WidgetHost {
    fn window(&self) -> Option<HWND> {
        self.container
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if name != "key" {
            return;
        }
        let key = value.and_then(Value::as_str).map(str::to_string);
        if key == self.key {
            return;
        }
        self.stop();
        self.key = key.clone();
        let (Some(key), Some(container)) = (key, self.container) else { return };
        let Some(start) = PENDING.lock().unwrap().as_mut().and_then(|p| p.remove(&key)) else {
            log::warn!("widget host: nothing to start for {key}");
            return;
        };
        let (name, instance) = (start.name.clone(), start.key.clone());
        match widgets::start(start, container) {
            Ok(()) => self.instance = Some(instance),
            Err(e) => log::warn!("widget {name}: {e}"),
        }
    }
}

impl Drop for WidgetHost {
    fn drop(&mut self) {
        self.stop();
        if let Some(container) = self.container.take() {
            // SAFETY: the container this component made; its view went with stop().
            unsafe {
                let _ = DestroyWindow(container);
            }
        }
    }
}

/// A plain window for a widget's view: hidden until NSH places it, clipping its child,
/// painting nothing itself (the view fills it).
fn container() -> Option<HWND> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    let class = w!("VijverWidgetHost");
    // SAFETY: a window class with a plain procedure, registered once, and a window of
    // it with no parent yet (NSH reparents it).
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let registered = *CLASS.get_or_init(|| {
            let wc = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc) != 0
        });
        if !registered {
            return None;
        }
        CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR::null(), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, None, None, Some(instance.into()), None).ok()
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // The view keeps filling it as NSH resizes it.
        WM_SIZE => {
            // SAFETY: plain calls on this window and its child.
            unsafe {
                if let Ok(child) = GetWindow(hwnd, GW_CHILD) {
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let _ = MoveWindow(child, 0, 0, r.right - r.left, r.bottom - r.top, true);
                }
            }
            LRESULT(0)
        }
        // Nothing to paint: the view covers it.
        WM_ERASEBKGND => LRESULT(1),
        // SAFETY: the default handling of a window of this class.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Fill `container` with its view (`child`) at once, before the first WM_SIZE.
pub fn fill(container: HWND, child: HWND) {
    // SAFETY: plain calls on the two windows.
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(container, &mut r);
        let _ = MoveWindow(child, 0, 0, r.right - r.left, r.bottom - r.top, true);
    }
}

/// Drop what was left for `key`, if its component never took it.
pub fn forget(key: &str) {
    if let Some(p) = PENDING.lock().unwrap().as_mut() {
        p.remove(key);
    }
}
