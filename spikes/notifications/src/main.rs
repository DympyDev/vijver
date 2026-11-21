//! Spike C: can a Win32 (unpackaged-exe + sparse identity) process read Windows
//! notifications through UserNotificationListener, and does the change event work?
//!
//! Usage: notifications.exe [seconds]   (default 30; polls and prints new toasts)

use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows::core::{Ref, Result, HSTRING};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{
    KnownNotificationBindings, NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
};

fn package_identity() -> Option<String> {
    let mut len = 0u32;
    unsafe {
        let _ = GetCurrentPackageFullName(&mut len, None);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let rc = GetCurrentPackageFullName(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr())));
        (rc.0 == 0).then(|| String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]))
    }
}

fn describe(n: &UserNotification) -> Result<String> {
    let app = n
        .AppInfo()
        .and_then(|a| a.DisplayInfo())
        .and_then(|d| d.DisplayName())
        .unwrap_or_else(|_| HSTRING::from("?"));
    let mut texts = Vec::new();
    if let Ok(binding) = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?) {
        for t in binding.GetTextElements()? {
            texts.push(t.Text()?.to_string());
        }
    }
    // Content is redacted unless VIJVER_SHOW_TEXT=1 (the Action Center holds private messages).
    let body = if std::env::var("VIJVER_SHOW_TEXT").as_deref() == Ok("1") {
        texts.join(" | ")
    } else {
        format!("<{} text elements, {} chars>", texts.len(), texts.iter().map(|t| t.chars().count()).sum::<usize>())
    };
    Ok(format!("#{} [{}] {}", n.Id()?, app, body))
}

fn main() -> Result<()> {
    let seconds: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };

    match package_identity() {
        Some(name) => println!("identity: {name}"),
        None => println!("identity: NONE (register package/AppxManifest.xml with -ExternalLocation first)"),
    }

    let listener = UserNotificationListener::Current()?;
    let mut status = listener.GetAccessStatus()?;
    println!("access status: {status:?}");
    if status != UserNotificationListenerAccessStatus::Allowed {
        match listener.RequestAccessAsync().and_then(|op| op.join()) {
            Ok(s) => {
                status = s;
                println!("after RequestAccessAsync: {status:?}");
            }
            Err(e) => println!("RequestAccessAsync failed: {e}"),
        }
    }
    if status != UserNotificationListenerAccessStatus::Allowed {
        println!("NOT ALLOWED. Grant it in Settings > Privacy & security > Notifications, then rerun.");
        return Ok(());
    }

    // Does the change event work for a Win32 process? (Historically it throws.)
    let handler = TypedEventHandler::new(
        |_: Ref<UserNotificationListener>, args: Ref<UserNotificationChangedEventArgs>| {
            if let Some(a) = args.as_ref() {
                println!("EVENT {:?} id={}", a.ChangeKind()?, a.UserNotificationId()?);
            }
            Ok(())
        },
    );
    match listener.NotificationChanged(&handler) {
        Ok(_) => println!("NotificationChanged: subscribed OK"),
        Err(e) => println!("NotificationChanged: NOT available ({e}), polling only"),
    }

    let mut seen = HashSet::new();
    let initial = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    println!("currently in Action Center: {}", initial.Size()?);
    for n in &initial {
        seen.insert(n.Id()?);
    }

    println!("polling for {seconds}s; send a toast now...");
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(500));
        let started = Instant::now();
        let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let mut current = HashSet::new();
        for n in &list {
            let id = n.Id()?;
            current.insert(id);
            if seen.insert(id) {
                println!("NEW ({} ms poll) {}", started.elapsed().as_millis(), describe(&n)?);
            }
        }
        for gone in seen.difference(&current).copied().collect::<Vec<_>>() {
            println!("GONE #{gone}");
            seen.remove(&gone);
        }
    }
    Ok(())
}
