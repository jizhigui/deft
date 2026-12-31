//! 自动粘贴等只能按平台写的部分。
use std::time::{Duration, Instant};

/// 等用户松开修饰键，否则 ⌘V 会变成 ⌘⌥V 之类的组合。最多等 1 秒。
fn wait_until(mut ok: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(1);
    while !ok() {
        if Instant::now() > end { return false; }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// 12月28日 16:32；不是今年的写年份，不写几点。和 main.ts 的 when 一致
pub fn when(t: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    t.format(if t.year() == chrono::Local::now().year() { "%-m月%-d日 %H:%M" } else { "%Y年%-m月%-d日" }).to_string()
}

/// 与访达一致，按 1000 进位。
pub fn file_size(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.0} KB", b / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", b / 1e6),
        _ => format!("{:.2} GB", b / 1e9),
    }
}

/// PNG 的宽高固定在第 16–23 字节。
pub fn png_dimensions(png: &[u8]) -> (u32, u32) {
    let at = |i: usize| png.get(i..i + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    (at(16), at(20))
}
pub fn png_size(png: &[u8]) -> String {
    let (w, h) = png_dimensions(png);
    format!("{w}×{h}")
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};
    use objc2_app_kit::{NSPasteboard, NSWorkspace};
    use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSObjectProtocol, NSString};

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const AnyObject) -> bool;
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
    }

    /// 未授权时，系统会弹出一次引导窗口。
    pub fn can_paste() -> bool {
        let options = NSDictionary::<NSString, NSNumber>::from_slices(
            &[ns_string!("AXTrustedCheckOptionPrompt")], &[&*NSNumber::new_bool(true)]);
        unsafe { AXIsProcessTrustedWithOptions((&raw const *options).cast()) }
    }

    pub fn paste() -> Result<(), String> { paste_into(None) }
    /// to：只有这个应用还在最前面时才发按键
    pub fn paste_into(to: Option<i32>) -> Result<(), String> {
        let modifiers = (CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift
            | CGEventFlags::CGEventFlagAlternate | CGEventFlags::CGEventFlagControl).bits();
        std::thread::sleep(Duration::from_millis(60)); // 等原窗口重新接收键盘
        if !wait_until(|| unsafe { CGEventSourceFlagsState(0) } & modifiers == 0) {
            return Err("已复制，但修饰键未松开，请手动粘贴".into());
        }
        if to.is_some_and(|pid| i64::from(pid) != frontmost_pid()) { return Err("已复制，但前台应用变了，请手动粘贴".into()); }
        let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| "无法创建按键事件")?;
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source.clone(), 9, down).map_err(|_| "无法创建按键事件")?; // 9 = V
            event.set_flags(CGEventFlags::CGEventFlagCommand);
            event.post(CGEventTapLocation::HID);
        }
        Ok(())
    }

    /// 用户在系统设置里拒绝了剪贴板读取（macOS 15.4+ 才有此设置）。
    pub fn clipboard_denied() -> bool {
        const ALWAYS_DENY: isize = 3;
        let board = NSPasteboard::generalPasteboard();
        if !board.respondsToSelector(sel!(accessBehavior)) { return false; }
        let state: isize = unsafe { msg_send![&*board, accessBehavior] };
        state == ALWAYS_DENY
    }

    /// 只查询，不弹窗。
    pub fn permissions() -> Option<(bool, bool)> { Some(unsafe { (AXIsProcessTrusted(), CGPreflightScreenCaptureAccess()) }) }

    pub fn open_permission(name: &str) -> Result<(), String> {
        // 先请求一次，系统才会把本应用列进名单
        let page = match name { "paste" => { can_paste(); "Accessibility" } "screen" => { can_record_screen(); "ScreenCapture" } _ => "FilesAndFolders" };
        tauri_plugin_opener::open_url(format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{page}"), None::<&str>)
            .map_err(|e| format!("无法打开系统设置：{e}"))
    }

    /// iCloud 等网盘里还没下载到本机的文件。
    pub fn in_cloud(meta: &std::fs::Metadata) -> bool {
        use std::os::macos::fs::MetadataExt;
        meta.st_flags() & 0x4000_0000 != 0 // SF_DATALESS
    }

    /// 系统“快速查看”生成的缩略图：PDF 首页、图片、视频、文稿等。
    pub fn thumbnail(path: &str, size: f64) -> Option<Vec<u8>> {
        use objc2::AnyThread;
        use objc2_foundation::{NSError, NSSize, NSURL};
        use objc2_quick_look_thumbnailing::*;
        if path.is_empty() { return None; }
        let (tx, rx) = std::sync::mpsc::channel();
        objc2::rc::autoreleasepool(|_| unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let request = QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                QLThumbnailGenerationRequest::alloc(), &url, NSSize::new(size, size), 1.0, QLThumbnailGenerationRequestRepresentationTypes::Thumbnail);
            let done = block2::RcBlock::new(move |found: *mut QLThumbnailRepresentation, _: *mut NSError| {
                let png = found.as_ref().and_then(|r| image_png(&r.NSImage(), None));
                let _ = tx.send(png);
            });
            QLThumbnailGenerator::sharedGenerator().generateBestRepresentationForRequest_completionHandler(&request, &done);
        });
        rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
    }

    /// 没有录屏权限时，系统会弹出一次引导窗口。
    /// 屏幕上的一个窗口，位置以屏幕左上角为原点。
    #[derive(Clone, serde::Serialize)]
    pub struct Window { pub id: u32, pub rect: [f64; 4] }

    /// 这块屏幕上看得见的普通窗口，从前到后。不含本应用自己的。
    pub fn windows_on(screen: [f64; 4]) -> Vec<Window> {
        use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};
        let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0) else { return Vec::new() };
        let list: &objc2_foundation::NSArray<NSDictionary<NSString, AnyObject>> = unsafe { &*(&raw const *list).cast() };
        let me = std::process::id() as i64;
        list.iter().filter_map(|w| {
            let number = |k: &NSString| w.objectForKey(k).and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.as_f64()));
            if number(ns_string!("kCGWindowLayer"))? != 0.0 || number(ns_string!("kCGWindowAlpha"))? < 0.1 || number(ns_string!("kCGWindowOwnerPID"))? as i64 == me { return None; }
            let bounds = w.objectForKey(ns_string!("kCGWindowBounds"))?;
            let bounds: &NSDictionary<NSString, NSNumber> = unsafe { &*(&raw const *bounds).cast() };
            let [x, y, w, h] = [ns_string!("X"), ns_string!("Y"), ns_string!("Width"), ns_string!("Height")].map(|k| bounds.objectForKey(k).map_or(0.0, |n| n.as_f64()));
            // 只取落在这块屏幕里的部分
            let (l, t, r, b) = (x.max(screen[0]), y.max(screen[1]), (x + w).min(screen[0] + screen[2]), (y + h).min(screen[1] + screen[3]));
            (r - l >= 60.0 && b - t >= 40.0).then(|| Window { id: number(ns_string!("kCGWindowNumber")).unwrap_or(0.0) as u32, rect: [l - screen[0], t - screen[1], r - l, b - t] })
        }).collect()
    }

    /// 移到废纸篓。
    pub fn trash(path: &str) -> Result<(), String> {
        let url = objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(path));
        objc2_foundation::NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None).map_err(|e| format!("无法删除：{}", e.localizedDescription()))
    }

    pub fn can_record_screen() -> bool {
        unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }
    }

    /// 前台应用的（标识，名称）。
    pub fn frontmost_app() -> Option<(String, String)> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let id = app.bundleIdentifier()?.to_string();
        let name = app.localizedName().map_or_else(|| id.clone(), |n| n.to_string());
        Some((id, name))
    }

    /// 可以往里粘贴的应用
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    pub struct Front { pub pid: i32, pub name: String }
    /// 最前面的应用。访达不算：往桌面粘贴图片没有反应。
    pub fn front_app() -> Option<Front> {
        use objc2_app_kit::NSApplicationActivationPolicy;
        objc2::rc::autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            let pid = app.processIdentifier();
            if pid <= 0 || pid == std::process::id() as i32 || app.activationPolicy() != NSApplicationActivationPolicy::Regular { return None; }
            if app.bundleIdentifier().is_some_and(|id| id.to_string() == "com.apple.finder") { return None; }
            Some(Front { pid, name: app.localizedName()?.to_string() })
        })
    }
    pub fn alive(pid: i32) -> bool {
        objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|a| !a.isTerminated())
    }
    /// 把应用切到最前面，等它真的到了才算数。
    pub fn bring_front(pid: i32) -> bool {
        let there = || frontmost_pid() == i64::from(pid);
        if there() { return true; }
        let Some(app) = objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return false };
        #[allow(deprecated)]
        app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::ActivateIgnoringOtherApps);
        let until = |ms: u64| { let end = Instant::now() + Duration::from_millis(ms); while !there() && Instant::now() < end { std::thread::sleep(Duration::from_millis(15)); } there() };
        if until(500) { return true; }
        // 系统不一定听从后台应用的请求，再当作“打开这个应用”试一次
        let Some(path) = app_path(&app) else { return false };
        tauri_plugin_opener::open_path(path, None::<&str>).is_ok() && until(1200)
    }
    /// 剪贴板的变化次数。
    pub fn clipboard_stamp() -> isize { if crate::diag::leave_clipboard_alone() { 0 } else { NSPasteboard::generalPasteboard().changeCount() } }
    /// 自测时假装鼠标在这里，不用真的去动它
    pub static PRETEND: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);
    /// 鼠标的位置，以主屏幕左上角为原点。
    pub fn mouse() -> Option<(f64, f64)> {
        if let Some(at) = *PRETEND.lock().unwrap() { return Some(at); }
        let at = CGEvent::new(CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?).ok()?.location();
        Some((at.x, at.y))
    }
    pub fn button_down() -> bool { objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0 }
    pub fn free_space(path: &str) -> Option<u64> {
        let path = std::ffi::CString::new(path).ok()?;
        unsafe {
            let mut out: libc::statvfs = std::mem::zeroed();
            (libc::statvfs(path.as_ptr(), &mut out) == 0).then(|| u64::from(out.f_bavail) * out.f_frsize as u64)
        }
    }
    /// 正在打字的输入框在哪里，好让卡片避开它。没有权限或问不到时为空。
    pub fn typing_at() -> Option<[f64; 4]> {
        use std::ffi::c_void;
        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn AXUIElementCreateSystemWide() -> *const c_void;
            fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> i32;
            fn AXUIElementCopyAttributeValue(element: *const c_void, name: *const c_void, out: *mut *const c_void) -> i32;
            fn AXValueGetValue(value: *const c_void, kind: u32, out: *mut c_void) -> bool;
            fn CFRelease(value: *const c_void);
        }
        struct Held(*const c_void);
        impl Drop for Held { fn drop(&mut self) { unsafe { CFRelease(self.0) } } }
        let get = |from: &Held, name: &NSString| unsafe {
            let mut out = std::ptr::null();
            (AXUIElementCopyAttributeValue(from.0, (name as *const NSString).cast(), &mut out) == 0 && !out.is_null()).then(|| Held(out))
        };
        if !permissions()?.0 { return None; }
        let all = Held(unsafe { AXUIElementCreateSystemWide() });
        unsafe { AXUIElementSetMessagingTimeout(all.0, 0.2); }
        let field = get(&all, ns_string!("AXFocusedUIElement"))?;
        let role = get(&field, ns_string!("AXRole"))?;
        let role = unsafe { &*role.0.cast::<AnyObject>() }.downcast_ref::<NSString>()?.to_string();
        if !["AXTextArea", "AXTextField", "AXComboBox"].contains(&role.as_str()) { return None; }
        let pair = |name: &NSString, kind: u32| { let v = get(&field, name)?; let mut out = [0f64; 2]; unsafe { AXValueGetValue(v.0, kind, out.as_mut_ptr().cast()) }.then_some(out) };
        let ([x, y], [w, h]) = (pair(ns_string!("AXPosition"), 1)?, pair(ns_string!("AXSize"), 2)?);
        Some([x, y, w, h])
    }

    pub fn image_to_png(data: &[u8]) -> Option<Vec<u8>> {
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
        use objc2_foundation::NSData;
        objc2::rc::autoreleasepool(|_| {
            let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(data))?;
            let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
            Some(png.to_vec())
        })
    }

    /// 应用所在路径。Safari 实际装在系统的 Cryptexes 里，换算成用户看到的位置。
    fn app_path(app: &objc2_app_kit::NSRunningApplication) -> Option<String> {
        let path = app.bundleURL()?.path()?.to_string();
        Some(match path.strip_prefix("/System/Cryptexes/App/System/") { Some(rest) => format!("/{rest}"), None => path })
    }

    pub fn running_paths() -> std::collections::HashSet<String> {
        objc2::rc::autoreleasepool(|_| NSWorkspace::sharedWorkspace().runningApplications().iter()
            .filter_map(|a| app_path(&a)).collect())
    }

    /// 有界面的应用的（标识，名称）。
    pub fn running_apps() -> Vec<(String, String)> {
        use objc2_app_kit::NSApplicationActivationPolicy;
        objc2::rc::autoreleasepool(|_| NSWorkspace::sharedWorkspace().runningApplications().iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter_map(|a| Some((a.bundleIdentifier()?.to_string(), a.localizedName()?.to_string()))).collect())
    }

    pub fn is_running(path: &str) -> bool {
        NSWorkspace::sharedWorkspace().runningApplications().iter()
            .any(|a| app_path(&a).as_deref() == Some(path))
    }

    /// 请应用正常退出，返回它的进程号；没在运行时为空。
    pub fn quit_app(path: &str) -> Vec<i32> {
        objc2::rc::autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace().runningApplications().iter()
                .filter(|a| app_path(a).as_deref() == Some(path))
                .map(|a| { a.terminate(); a.processIdentifier() })
                .filter(|pid| *pid > 0)
                .collect()
        })
    }

    pub fn wait_exit(pids: &[i32], limit: Duration) -> bool {
        let start = std::time::Instant::now();
        loop {
            // 信号 0 只检查进程是否存在，不会影响它
            if pids.iter().all(|pid| unsafe { libc::kill(*pid, 0) } != 0) { return true; }
            if start.elapsed() > limit { return false; }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// 版本、大小、时间取自系统的 Spotlight 索引，不用自己遍历整个应用目录。
    pub fn app_info(path: &str) -> Vec<(&'static str, String)> {
        use objc2::rc::Retained;
        use objc2::AnyThread;
        use objc2_foundation::{NSDate, NSMetadataItem, NSURL};
        if path.is_empty() { return Vec::new(); } // 空路径会让系统接口返回空指针
        objc2::rc::autoreleasepool(|_| {
            let mut out = Vec::new();
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let Some(item) = NSMetadataItem::initWithURL(NSMetadataItem::alloc(), &url) else { return out };
            let get = |key: &str| item.valueForAttribute(&NSString::from_str(key));
            let date = |v: Retained<AnyObject>| {
                let secs = v.downcast::<NSDate>().ok()?.timeIntervalSince1970();
                Some(chrono::DateTime::from_timestamp(secs as i64, 0)?.with_timezone(&chrono::Local)).map(super::when)
            };
            if let Some(v) = get("kMDItemVersion").and_then(|v| v.downcast::<NSString>().ok()) { out.push(("版本", v.to_string())); }
            if let Some(v) = get("kMDItemLastUsedDate").and_then(date) { out.push(("上次打开", v)); }
            out
        })
    }

    pub fn icon_png(path: &str, size: f64) -> Option<Vec<u8>> {
        // 替身的图标带小箭头（Safari 就是），所以先找到真正的位置
        let real = std::fs::canonicalize(path).ok().and_then(|p| p.into_os_string().into_string().ok());
        let path = NSString::from_str(real.as_deref().unwrap_or(path));
        objc2::rc::autoreleasepool(|_| image_png(&NSWorkspace::sharedWorkspace().iconForFile(&path), Some(size)))
    }

    /// size 为 None 时用图片自己的大小。
    fn image_png(image: &objc2_app_kit::NSImage, size: Option<f64>) -> Option<Vec<u8>> {
        use objc2::AnyThread;
        use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        objc2::rc::autoreleasepool(|_| {
            let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), size.map_or(image.size(), |s| NSSize::new(s, s)));
            let image = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
            let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
            let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
            Some(png.to_vec())
        })
    }

    pub fn frontmost_pid() -> i64 {
        NSWorkspace::sharedWorkspace().frontmostApplication().map_or(-1, |a| a.processIdentifier() as i64)
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow};

    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);

    fn foreground() -> isize { unsafe { GetForegroundWindow() }.0 as isize }

    pub fn remember_foreground() { PREVIOUS.store(foreground(), Relaxed) }
    pub fn restore_foreground() {
        let _ = unsafe { SetForegroundWindow(HWND(PREVIOUS.load(Relaxed) as *mut _)) };
    }
    pub fn can_paste() -> bool { true }
    pub fn button_down() -> bool { unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 } }

    /// 移到回收站。
    pub fn trash(path: &str) -> Result<(), String> {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
        let from: Vec<u16> = path.encode_utf16().chain([0, 0]).collect(); // 这个接口要求以两个 0 结尾
        let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
        if unsafe { SHFileOperationW(&mut op) } == 0 && !op.fAnyOperationsAborted.as_bool() { Ok(()) } else { Err("无法删除，文件可能正在使用".into()) }
    }

    pub fn paste() -> Result<(), String> {
        let previous = PREVIOUS.load(Relaxed);
        // 原窗口没回到前台就不发按键，避免粘错地方
        if previous == 0 || !wait_until(|| foreground() == previous) {
            return Err("已复制，但原窗口未恢复，请手动粘贴".into());
        }
        press(&[VK_CONTROL, VK_V]).map_err(|e| format!("已复制，但{e}，请手动粘贴"))
    }

    pub fn press_snipping_keys() -> Result<(), String> { press(&[VK_LWIN, VK_SHIFT, VK_S]).map_err(Into::into) }

    /// 依次按下再反序松开。
    fn press(keys: &[VIRTUAL_KEY]) -> Result<(), &'static str> {
        let released = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } >= 0;
        if !wait_until(|| [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().all(released)) {
            return Err("修饰键未松开");
        }
        let key = |k: &VIRTUAL_KEY, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: flags, ..Default::default() } },
        };
        let events: Vec<INPUT> = keys.iter().map(|k| key(k, KEYBD_EVENT_FLAGS(0)))
            .chain(keys.iter().rev().map(|k| key(k, KEYEVENTF_KEYUP))).collect();
        let sent = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
        if sent as usize == events.len() { Ok(()) } else { Err("系统拦截了模拟按键") }
    }

    pub fn icon_png(path: &str, size: f64) -> Option<Vec<u8>> { shell_image(path, size, true) }
    /// 图片、PDF、视频等由资源管理器提供的缩略图；没有时返回 None。
    pub fn thumbnail(path: &str, size: f64) -> Option<Vec<u8>> { shell_image(path, size, false) }

    fn shell_image(path: &str, size: f64, icon: bool) -> Option<Vec<u8>> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::SIZE;
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY};
        unsafe {
            let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok(); // 失败说明这个线程已用别的方式初始化过，可以直接用
            let load = || -> Option<Vec<u8>> {
                let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
                let bitmap = factory.GetImage(SIZE { cx: size as i32, cy: size as i32 }, if icon { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY }).ok()?;
                let mut info = BITMAP::default();
                GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast()));
                let (w, h) = (info.bmWidth, info.bmHeight.abs());
                let mut header = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() // 负高度：从上到下
                }, ..Default::default() };
                let mut data = vec![0u8; (w * h * 4).max(0) as usize];
                let dc = GetDC(None);
                let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(data.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
                ReleaseDC(None, dc);
                let _ = DeleteObject(bitmap.into());
                if lines == 0 || w < 1 { return None; }
                super::bgra_to_png(data, w as u32, h as u32)
            };
            let png = load();
            if started { CoUninitialize(); }
            png
        }
    }

    pub fn permissions() -> Option<(bool, bool)> { None }
    pub fn open_permission(_: &str) -> Result<(), String> { Ok(()) }
    /// OneDrive 里还没下载到本机的文件。
    pub fn in_cloud(meta: &std::fs::Metadata) -> bool {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & (0x0040_0000 | 0x0004_0000 | 0x1000) != 0 // RECALL_ON_DATA_ACCESS、RECALL_ON_OPEN、OFFLINE
    }
    pub fn running_paths() -> std::collections::HashSet<String> { Default::default() }
    pub fn running_apps() -> Vec<(String, String)> { Vec::new() }
    pub fn app_info(_path: &str) -> Vec<(&'static str, String)> { Vec::new() }

    /// 前台应用的（程序路径，名称）。
    pub fn frontmost_app() -> Option<(String, String)> {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, frontmost_pid() as u32).ok()?;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(process);
            ok.ok()?;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = std::path::Path::new(&path).file_stem()?.to_string_lossy().into_owned();
        Some((path, name))
    }

    pub fn clipboard_denied() -> bool { false }

    pub fn frontmost_pid() -> i64 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        pid as i64
    }
}

pub use imp::*;

/// Windows 位图是预乘透明度的 BGRA，PNG 要不预乘的 RGBA。
#[cfg(any(windows, test))]
fn bgra_to_png(mut data: Vec<u8>, w: u32, h: u32) -> Option<Vec<u8>> {
    // 没有透明通道的缩略图，透明度全是 0
    let opaque = data.chunks_exact(4).all(|p| p[3] == 0);
    for p in data.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque { p[3] = 255; }
        let a = p[3] as u32;
        if a > 0 && a < 255 { for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8; } }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(w, h, data)?.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats_file_size() {
        assert_eq!([999, 1_500, 2_340_000, 1_580_000_000].map(super::file_size), ["999 B", "2 KB", "2.3 MB", "1.58 GB"]);
    }

    #[test]
    fn converts_windows_bitmaps() {
        let read = |data: Vec<u8>| image::load_from_memory(&super::bgra_to_png(data, 2, 1).unwrap()).unwrap().into_rgba8().into_raw();
        assert_eq!(read(vec![1, 2, 3, 255, 0, 0, 64, 128]), [3, 2, 1, 255, 127, 0, 0, 128]);
        assert_eq!(read(vec![1, 2, 3, 0, 4, 5, 6, 0]), [3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn reads_png_size() {
        let mut png = vec![0u8; 24];
        png[18] = 5; // 0x0500
        png[23] = 7;
        assert_eq!(super::png_size(&png), "1280×7");
        assert_eq!(super::png_size(&[]), "0×0");
    }
}
