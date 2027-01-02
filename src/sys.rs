use crate::prelude::*;
use crate::*;

pub(crate) fn reveal_path(path: &Path) -> Result<()> {
    let mut command = Command::new("open");
    command.arg("-R").arg(path);
    run_system_command(&mut command)
        .with_context(|| tf!("{p0} を Finder で開く処理", p0 = path.display()))
}
pub(crate) fn open_path(path: &Path) -> Result<()> {
    let mut command = Command::new("open");
    command.arg(path);
    run_system_command(&mut command).with_context(|| format!("opening {}", path.display()))
}
pub(crate) fn is_allowed_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(crate) fn open_url(url: &str) -> Result<()> {
    if !is_allowed_external_url(url) {
        return Err(anyhow!("blocked unsupported external URL scheme"));
    }
    let mut command = Command::new("open");
    command.arg(url.trim());
    run_system_command(&mut command).with_context(|| format!("opening {url}"))
}
use anyhow::bail;
use std::ffi::{c_char, c_void, CStr, CString};

/// Extract the default web browser bundle identifier from LaunchServices JSON
/// produced by `plutil -convert json -o - com.apple.launchservices.secure.plist`.
pub(crate) fn parse_default_browser_bundle_id(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let handlers = value.get("LSHandlers")?.as_array()?;
    let mut last_https: Option<String> = None;
    let mut last_http: Option<String> = None;
    for entry in handlers {
        let Some(scheme) = entry.get("LSHandlerURLScheme").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(role) = entry
            .get("LSHandlerRoleAll")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if scheme.eq_ignore_ascii_case("https") {
            last_https = Some(role.to_owned());
        } else if scheme.eq_ignore_ascii_case("http") {
            last_http = Some(role.to_owned());
        }
    }
    last_https.or(last_http)
}

/// Thread-safe, zero-`unsafe` lookup of the default macOS HTTPS browser bundle
/// identifier using `plutil` on LaunchServices preferences.
fn default_browser_bundle_id() -> Option<String> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let plist_path = home
        .join("Library")
        .join("Preferences")
        .join("com.apple.LaunchServices")
        .join("com.apple.launchservices.secure.plist");
    if !plist_path.exists() {
        return Some("com.apple.Safari".to_owned());
    }
    let mut command = Command::new("plutil");
    command
        .args(["-convert", "json", "-o", "-"])
        .arg(&plist_path);
    let limited =
        run_command_with_output_limit(&mut command, Duration::from_secs(2), 512 * 1024, 64 * 1024)
            .ok()?;
    if !limited.output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(limited.output.stdout).ok()?;
    Some(parse_default_browser_bundle_id(&stdout).unwrap_or_else(|| "com.apple.Safari".to_owned()))
}

/// Open a local HTML file in the user's default web browser (not an arbitrary
/// HTML editor that may claim `.html`), falling back to `open <path>`.
pub(crate) fn open_html_in_browser(path: &Path) -> Result<()> {
    if let Some(bundle_id) = default_browser_bundle_id() {
        let mut command = Command::new("open");
        command.arg("-b").arg(&bundle_id).arg(path);
        if run_system_command(&mut command).is_ok() {
            return Ok(());
        }
    }
    let mut command = Command::new("open");
    command.arg(path);
    run_system_command(&mut command).with_context(|| format!("opening {}", path.display()))
}

#[repr(C)]
struct BlockDescriptor {
    reserved: libc::c_ulong,
    size: libc::c_ulong,
}

static BLOCK_DESCRIPTOR: BlockDescriptor = BlockDescriptor {
    reserved: 0,
    size: std::mem::size_of::<BlockLiteral>() as libc::c_ulong,
};

#[repr(C)]
pub(crate) struct BlockLiteral {
    isa: *const c_void,
    flags: libc::c_int,
    reserved: libc::c_int,
    invoke: unsafe extern "C" fn(*mut BlockLiteral, libc::c_int, *mut c_void),
    descriptor: *const BlockDescriptor,
}

/// What macOS last answered when it was asked whether Operon may notify: 0
/// before the first answer, 1 for no, 2 for yes.
static NOTIFICATION_PERMISSION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// macOS's answer, on a queue of its own. A refused notification is accepted
/// and never shown, so this is the only place that says so (change 409).
pub(crate) extern "C" fn auth_completion_invoke(
    _block: *mut BlockLiteral,
    granted: libc::c_int,
    _error: *mut c_void,
) {
    // The answer is a `BOOL`: one byte of what is read here.
    let answer = if granted & 0xff == 0 { 1 } else { 2 };
    NOTIFICATION_PERMISSION.store(answer, Ordering::SeqCst);
    if let Ok(listener) = NOTIFICATION_CLICKS.lock() {
        if let Some((_, Some(ctx))) = listener.as_ref() {
            ctx.request_repaint();
        }
    }
}

/// Whether macOS shows Operon's notifications; `None` until it has answered.
pub(crate) fn notification_permission() -> Option<bool> {
    match NOTIFICATION_PERMISSION.load(Ordering::SeqCst) {
        0 => None,
        answer => Some(answer == 2),
    }
}

extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_allocateClassPair(
        superclass: *mut c_void,
        name: *const c_char,
        extra: usize,
    ) -> *mut c_void;
    fn objc_registerClassPair(class: *mut c_void);
    fn class_addMethod(
        class: *mut c_void,
        selector: *mut c_void,
        implementation: *const c_void,
        types: *const c_char,
    ) -> bool;
    static _NSConcreteGlobalBlock: c_void;
}

type MsgSend0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
type MsgSend1 = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
type MsgSend2 =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
type MsgSend3 = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> *mut c_void;
type MsgSend4 = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> *mut c_void;

enum NativeNotificationAction<'a> {
    CheckBundle,
    /// Hands clicks to `notification_clicked`; asks for no permission.
    WatchClicks,
    /// Finishes launching a second bundle instance long enough to catch a click.
    CatchLaunchClick {
        wait: Duration,
        clicks: &'a std::sync::mpsc::Receiver<Uuid>,
        found: &'a mut Option<Uuid>,
    },
    /// Brings the already-running process forward by PID.
    ActivateProcess {
        pid: i32,
    },
    RequestAuthorization,
    Send {
        title: &'a str,
        body: &'a str,
        session: Uuid,
    },
    Viewer(ViewerNativeAction<'a>),
}

enum ViewerNativeAction<'a> {
    PdfInspect {
        path: &'a Path,
        out: &'a mut Option<Result<PdfDocMetadata>>,
    },
    PdfRenderPage {
        path: &'a Path,
        page_index: usize,
        scale: f32,
        out: &'a mut Option<Result<PdfPagePixels>>,
    },
    PdfExtractText {
        path: &'a Path,
        page_index: usize,
        out: &'a mut Option<Result<String>>,
    },
    PdfSearch {
        path: &'a Path,
        query: &'a str,
        out: &'a mut Option<Result<Vec<usize>>>,
    },
    IosSimulatorAxTree {
        device_name: &'a str,
        out: &'a mut Option<Result<AxTreeResult>>,
    },
    WebViewSync {
        tab_id: Uuid,
        ctx: &'a egui::Context,
        cmd: WebViewCommand<'a>,
        out: &'a mut Option<WebViewSnapshot>,
    },
    WebViewPoll {
        tab_id: Uuid,
        out: &'a mut Option<WebViewSnapshot>,
    },
    WebViewHideAll,
    WebViewDestroy {
        tab_id: Uuid,
    },
    MediaProbe {
        path: &'a Path,
        out: &'a mut Option<Result<MediaMetadata>>,
    },
    MediaSync {
        tab_id: Uuid,
        path: &'a Path,
        play: Option<bool>,
        seek_seconds: Option<f64>,
        volume: Option<f32>,
        video_rect: Option<egui::Rect>,
        visible: bool,
        out: &'a mut Option<MediaPlaybackSnapshot>,
    },
    MediaStop {
        tab_id: Uuid,
    },
    MediaStopAll,
}

unsafe fn to_nsstring(s: &str) -> *mut c_void {
    let cls_nsstring = objc_getClass(c"NSString".as_ptr());
    let sel_string_with_utf8 = sel_registerName(c"stringWithUTF8String:".as_ptr());
    let c_str = match CString::new(s) {
        Ok(c) => c,
        Err(_) => {
            let sanitized: String = s.chars().filter(|&c| c != '\0').collect();
            CString::new(sanitized).unwrap_or_default()
        }
    };
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    msg_send_1(
        cls_nsstring,
        sel_string_with_utf8,
        c_str.as_ptr() as *mut c_void,
    )
}

/// Where a notification keeps the session it is about.
const NOTIFICATION_SESSION_KEY: &str = "session";

/// Who hears about a clicked notification, and the window that then has to
/// draw (none while a second launch waits to hand off).
static NOTIFICATION_CLICKS: std::sync::Mutex<
    Option<(std::sync::mpsc::Sender<Uuid>, Option<egui::Context>)>,
> = std::sync::Mutex::new(None);

/// The request macOS is handed for one notification, autoreleased.
///
/// # Safety
/// Inside an autorelease pool, with UserNotifications loaded; `main_bundle` is
/// an `NSBundle`.
pub(crate) unsafe fn notification_request(
    main_bundle: *mut c_void,
    title: &str,
    body: &str,
    session: Uuid,
) -> Result<*mut c_void> {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_2: MsgSend2 = std::mem::transmute(objc_msgSend as *const ());
    let cls_content = objc_getClass(c"UNMutableNotificationContent".as_ptr());
    if cls_content.is_null() {
        bail!("UNMutableNotificationContent class not available");
    }
    let sel_alloc = sel_registerName(c"alloc".as_ptr());
    let sel_init = sel_registerName(c"init".as_ptr());
    let content_alloc = msg_send_0(cls_content, sel_alloc);
    let content = msg_send_0(content_alloc, sel_init);
    if content.is_null() {
        bail!("Failed to allocate UNMutableNotificationContent");
    }
    let sel_autorelease = sel_registerName(c"autorelease".as_ptr());
    msg_send_0(content, sel_autorelease);

    let sel_set_title = sel_registerName(c"setTitle:".as_ptr());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    msg_send_1(content, sel_set_title, to_nsstring(title));

    let sel_set_body = sel_registerName(c"setBody:".as_ptr());
    msg_send_1(content, sel_set_body, to_nsstring(body));

    let user_info = msg_send_2(
        objc_getClass(c"NSDictionary".as_ptr()),
        sel_registerName(c"dictionaryWithObject:forKey:".as_ptr()),
        to_nsstring(&session.to_string()),
        to_nsstring(NOTIFICATION_SESSION_KEY),
    );
    msg_send_1(
        content,
        sel_registerName(c"setUserInfo:".as_ptr()),
        user_info,
    );

    let cls_sound = objc_getClass(c"UNNotificationSound".as_ptr());
    if !cls_sound.is_null() {
        let sel_default_sound = sel_registerName(c"defaultSound".as_ptr());
        let sound = msg_send_0(cls_sound, sel_default_sound);
        if !sound.is_null() {
            let sel_set_sound = sel_registerName(c"setSound:".as_ptr());
            msg_send_1(content, sel_set_sound, sound);
        }
    }

    let sel_path_for_res = sel_registerName(c"pathForResource:ofType:".as_ptr());
    let name_str = to_nsstring(concat!("operon", "-icon-1024"));
    let type_str = to_nsstring("png");
    let icon_path = msg_send_2(main_bundle, sel_path_for_res, name_str, type_str);
    if !icon_path.is_null() {
        let cls_url = objc_getClass(c"NSURL".as_ptr());
        let sel_file_url = sel_registerName(c"fileURLWithPath:".as_ptr());
        let file_url = msg_send_1(cls_url, sel_file_url, icon_path);
        if !file_url.is_null() {
            let cls_attachment = objc_getClass(c"UNNotificationAttachment".as_ptr());
            if !cls_attachment.is_null() {
                let sel_attach =
                    sel_registerName(c"attachmentWithIdentifier:URL:options:error:".as_ptr());
                let attach_id = to_nsstring("notification-icon");
                let msg_send_4: MsgSend4 = std::mem::transmute(objc_msgSend as *const ());
                let attachment = msg_send_4(
                    cls_attachment,
                    sel_attach,
                    attach_id,
                    file_url,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if !attachment.is_null() {
                    let cls_array = objc_getClass(c"NSArray".as_ptr());
                    let sel_array_with_obj = sel_registerName(c"arrayWithObject:".as_ptr());
                    let attachments_array = msg_send_1(cls_array, sel_array_with_obj, attachment);
                    if !attachments_array.is_null() {
                        let sel_set_attachments = sel_registerName(c"setAttachments:".as_ptr());
                        msg_send_1(content, sel_set_attachments, attachments_array);
                    }
                }
            }
        }
    }

    let req_id_str = Uuid::new_v4().to_string();
    let req_id = to_nsstring(&req_id_str);
    let cls_req = objc_getClass(c"UNNotificationRequest".as_ptr());
    if cls_req.is_null() {
        bail!("UNNotificationRequest class not available");
    }
    let sel_req_with_id = sel_registerName(c"requestWithIdentifier:content:trigger:".as_ptr());
    let msg_send_3: MsgSend3 = std::mem::transmute(objc_msgSend as *const ());
    let request = msg_send_3(
        cls_req,
        sel_req_with_id,
        req_id,
        content,
        std::ptr::null_mut(),
    );
    if request.is_null() {
        bail!("Failed to allocate UNNotificationRequest");
    }
    Ok(request)
}

/// The session a clicked notification is about; none for one that an Operon
/// before change 401 left in Notification Center.
///
/// # Safety
/// `response` is a `UNNotificationResponse`.
unsafe fn notified_session(response: *mut c_void) -> Option<Uuid> {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let is_kind: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
    // A message to nil answers nil, so one check at the end is enough.
    let mut object = response;
    for step in [c"notification", c"request", c"content", c"userInfo"] {
        object = msg_send_0(object, sel_registerName(step.as_ptr()));
    }
    let value = msg_send_1(
        object,
        sel_registerName(c"objectForKey:".as_ptr()),
        to_nsstring(NOTIFICATION_SESSION_KEY),
    );
    let is_string = is_kind(
        value,
        sel_registerName(c"isKindOfClass:".as_ptr()),
        objc_getClass(c"NSString".as_ptr()),
    );
    is_string
        .then(|| nsstring_to_string(value))
        .and_then(|session| Uuid::parse_str(&session).ok())
}

/// `userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:`.
/// A notification without buttons has one response: it was clicked.
unsafe extern "C" fn notification_clicked(
    _this: *mut c_void,
    _selector: *mut c_void,
    _center: *mut c_void,
    response: *mut c_void,
    completion: *mut c_void,
) {
    if let Some(session) = notified_session(response) {
        if let Ok(listener) = NOTIFICATION_CLICKS.lock() {
            if let Some((sender, ctx)) = listener.as_ref() {
                let _ = sender.send(session);
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            }
        }
    }
    // macOS waits to be told that the response was handled.
    if !completion.is_null() {
        let invoke: unsafe extern "C" fn(*mut c_void) =
            std::mem::transmute((*completion.cast::<BlockLiteral>()).invoke);
        invoke(completion);
    }
}

/// The object macOS tells about clicks. The notification center holds it
/// weakly, so it is never released.
///
/// # Safety
/// Main thread only: the class is registered on the first call.
pub(crate) unsafe fn notification_delegate() -> *mut c_void {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let name = c"OperonNotificationDelegate";
    let mut class = objc_getClass(name.as_ptr());
    if class.is_null() {
        class = objc_allocateClassPair(objc_getClass(c"NSObject".as_ptr()), name.as_ptr(), 0);
        if class.is_null() {
            return class;
        }
        class_addMethod(
            class,
            sel_registerName(
                c"userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:"
                    .as_ptr(),
            ),
            notification_clicked as *const c_void,
            c"v@:@@@?".as_ptr(),
        );
        objc_registerClassPair(class);
    }
    let delegate = msg_send_0(class, sel_registerName(c"alloc".as_ptr()));
    msg_send_0(delegate, sel_registerName(c"init".as_ptr()))
}

/// Where the sessions of clicked notifications arrive.
pub(crate) fn listen_for_notification_clicks(
    ctx: &egui::Context,
) -> std::sync::mpsc::Receiver<Uuid> {
    let (sender, receiver) = std::sync::mpsc::channel();
    if let Ok(mut listener) = NOTIFICATION_CLICKS.lock() {
        *listener = Some((sender, Some(ctx.clone())));
    }
    receiver
}

fn listen_for_notification_clicks_without_window() -> std::sync::mpsc::Receiver<Uuid> {
    let (sender, receiver) = std::sync::mpsc::channel();
    if let Ok(mut listener) = NOTIFICATION_CLICKS.lock() {
        *listener = Some((sender, None));
    }
    receiver
}

type MsgSendF64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64) -> *mut c_void;
type MsgSendPid = unsafe extern "C" fn(*mut c_void, *mut c_void, libc::pid_t) -> *mut c_void;
type MsgSendActivate = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> bool;
type MsgSendNextEvent = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    usize,
    *mut c_void,
    *mut c_void,
    bool,
) -> *mut c_void;

/// Finishes launching AppKit just long enough to catch a notification click
/// handed to a second instance of the bundle.
///
/// # Safety
/// Main thread only, inside an autorelease pool, before any window or event
/// loop exists; UserNotifications is loaded and `center` is a valid
/// `UNUserNotificationCenter`.
unsafe fn catch_launch_click_impl(
    center: *mut c_void,
    wait: Duration,
    clicks: &std::sync::mpsc::Receiver<Uuid>,
    found: &mut Option<Uuid>,
) -> Result<bool> {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_f64: MsgSendF64 = std::mem::transmute(objc_msgSend as *const ());
    let next_event: MsgSendNextEvent = std::mem::transmute(objc_msgSend as *const ());
    let cls_app = objc_getClass(c"NSApplication".as_ptr());
    let cls_date = objc_getClass(c"NSDate".as_ptr());
    if cls_app.is_null() || cls_date.is_null() {
        return Ok(false);
    }
    let app = msg_send_0(cls_app, sel_registerName(c"sharedApplication".as_ptr()));
    if app.is_null() {
        return Ok(false);
    }
    install_notification_delegate(center)?;
    msg_send_0(app, sel_registerName(c"finishLaunching".as_ptr()));
    let sel_next = sel_registerName(c"nextEventMatchingMask:untilDate:inMode:dequeue:".as_ptr());
    let sel_send = sel_registerName(c"sendEvent:".as_ptr());
    let sel_date = sel_registerName(c"dateWithTimeIntervalSinceNow:".as_ptr());
    let mode = to_nsstring("kCFRunLoopDefaultMode");
    let deadline = Instant::now() + wait;
    loop {
        if let Ok(session) = clicks.try_recv() {
            *found = Some(session);
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        let until = msg_send_f64(cls_date, sel_date, 0.05);
        let event = next_event(app, sel_next, usize::MAX, until, mode, true);
        if !event.is_null() {
            msg_send_1(app, sel_send, event);
        }
    }
}

/// Catches the notification click that launched a second instance of this
/// bundle. Returns `None` outside a bundle or when no click arrives in `wait`.
pub(crate) fn launch_notification_click(wait: Duration) -> Option<Uuid> {
    if !is_bundled_app() {
        return None;
    }
    let clicks = listen_for_notification_clicks_without_window();
    let mut found = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::CatchLaunchClick {
        wait,
        clicks: &clicks,
        found: &mut found,
    });
    found
}

/// # Safety
/// Main thread only, inside an autorelease pool: calls `NSRunningApplication`
/// and `NSApplication`.
unsafe fn activate_process_impl(pid: i32) -> bool {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_pid: MsgSendPid = std::mem::transmute(objc_msgSend as *const ());
    let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
    let activate: MsgSendActivate = std::mem::transmute(objc_msgSend as *const ());
    let cls_running = objc_getClass(c"NSRunningApplication".as_ptr());
    if cls_running.is_null() {
        return false;
    }
    let target = msg_send_pid(
        cls_running,
        sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr()),
        pid,
    );
    if target.is_null() {
        return false;
    }
    let cls_app = objc_getClass(c"NSApplication".as_ptr());
    if !cls_app.is_null() {
        let app = msg_send_0(cls_app, sel_registerName(c"sharedApplication".as_ptr()));
        let sel_yield = sel_registerName(c"yieldActivationToApplication:".as_ptr());
        if !app.is_null()
            && responds(
                app,
                sel_registerName(c"respondsToSelector:".as_ptr()),
                sel_yield,
            )
        {
            msg_send_1(app, sel_yield, target);
        }
    }
    // NSApplicationActivateAllWindows (1) | NSApplicationActivateIgnoringOtherApps (2)
    activate(
        target,
        sel_registerName(c"activateWithOptions:".as_ptr()),
        1 | 2,
    )
}

/// Brings the running process `pid` forward instead of launching another copy.
pub(crate) fn activate_process(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    matches!(
        dispatch_macos_notification_native(NativeNotificationAction::ActivateProcess { pid }),
        Ok(true)
    )
}

/// # Safety
/// Main thread only: `center` is a valid `UNUserNotificationCenter`.
unsafe fn install_notification_delegate(center: *mut c_void) -> Result<()> {
    let delegate = notification_delegate();
    if delegate.is_null() {
        bail!("Failed to create the notification delegate");
    }
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    msg_send_1(center, sel_registerName(c"setDelegate:".as_ptr()), delegate);
    Ok(())
}

/// Starts hearing which notification was clicked. Called while the application
/// is still launching: macOS drops the click that launched it when nobody
/// listens by the end of that. None outside the bundle, which has no
/// notifications of its own.
pub(crate) fn watch_notification_clicks(
    ctx: &egui::Context,
) -> Option<std::sync::mpsc::Receiver<Uuid>> {
    if !is_bundled_app() {
        return None;
    }
    let clicks = listen_for_notification_clicks(ctx);
    match dispatch_macos_notification_native(NativeNotificationAction::WatchClicks) {
        Ok(true) => Some(clicks),
        _ => None,
    }
}

unsafe fn dispatch_macos_notification_native_impl(
    action: NativeNotificationAction<'_>,
) -> Result<bool> {
    let pool = objc_autoreleasePoolPush();
    if let NativeNotificationAction::Viewer(viewer_action) = action {
        let outcome = dispatch_viewer_native_impl(viewer_action);
        objc_autoreleasePoolPop(pool);
        return outcome;
    }
    let result = (|| -> Result<bool> {
        let cls_bundle = objc_getClass(c"NSBundle".as_ptr());
        if cls_bundle.is_null() {
            return Ok(false);
        }
        let sel_main_bundle = sel_registerName(c"mainBundle".as_ptr());
        let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
        let main_bundle = msg_send_0(cls_bundle, sel_main_bundle);
        if main_bundle.is_null() {
            return Ok(false);
        }
        let sel_bundle_id = sel_registerName(c"bundleIdentifier".as_ptr());
        let bundle_id = msg_send_0(main_bundle, sel_bundle_id);
        if bundle_id.is_null() {
            return Ok(false);
        }
        if matches!(action, NativeNotificationAction::CheckBundle) {
            return Ok(true);
        }
        if let NativeNotificationAction::ActivateProcess { pid } = action {
            return Ok(activate_process_impl(pid));
        }

        libc::dlopen(
            c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications".as_ptr(),
            libc::RTLD_LAZY,
        );

        let cls_center = objc_getClass(c"UNUserNotificationCenter".as_ptr());
        if cls_center.is_null() {
            bail!("UNUserNotificationCenter class not available");
        }
        let sel_current_center = sel_registerName(c"currentNotificationCenter".as_ptr());
        let center = msg_send_0(cls_center, sel_current_center);
        if center.is_null() {
            bail!("currentNotificationCenter returned nil");
        }
        match action {
            NativeNotificationAction::WatchClicks => {
                install_notification_delegate(center)?;
                return Ok(true);
            }
            NativeNotificationAction::CatchLaunchClick {
                wait,
                clicks,
                found,
            } => {
                return catch_launch_click_impl(center, wait, clicks, found);
            }
            NativeNotificationAction::CheckBundle
            | NativeNotificationAction::ActivateProcess { .. }
            | NativeNotificationAction::Viewer(_) => unreachable!(),
            NativeNotificationAction::RequestAuthorization
            | NativeNotificationAction::Send { .. } => {}
        }

        let sel_request_auth =
            sel_registerName(c"requestAuthorizationWithOptions:completionHandler:".as_ptr());
        let msg_send_2: MsgSend2 = std::mem::transmute(objc_msgSend as *const ());

        static AUTH_BLOCK_PTR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let auth_block_ptr = *AUTH_BLOCK_PTR.get_or_init(|| {
            Box::into_raw(Box::new(BlockLiteral {
                isa: &raw const _NSConcreteGlobalBlock,
                flags: 1 << 28,
                reserved: 0,
                invoke: auth_completion_invoke,
                descriptor: &BLOCK_DESCRIPTOR,
            })) as usize
        });
        let options: usize = 7; // Alert | Sound | Badge
        msg_send_2(
            center,
            sel_request_auth,
            options as *mut c_void,
            auth_block_ptr as *mut c_void,
        );

        match action {
            NativeNotificationAction::CheckBundle
            | NativeNotificationAction::WatchClicks
            | NativeNotificationAction::CatchLaunchClick { .. }
            | NativeNotificationAction::ActivateProcess { .. }
            | NativeNotificationAction::Viewer(_) => {
                unreachable!()
            }
            NativeNotificationAction::RequestAuthorization => Ok(true),
            NativeNotificationAction::Send {
                title,
                body,
                session,
            } => {
                let request = notification_request(main_bundle, title, body, session)?;
                let sel_add_req =
                    sel_registerName(c"addNotificationRequest:withCompletionHandler:".as_ptr());
                msg_send_2(center, sel_add_req, request, std::ptr::null_mut());
                Ok(true)
            }
        }
    })();
    objc_autoreleasePoolPop(pool);
    result
}

fn dispatch_macos_notification_native(action: NativeNotificationAction<'_>) -> Result<bool> {
    // SAFETY: Interacts with macOS UserNotifications and AppKit Objective-C
    // runtime via FFI within an autorelease pool. `CatchLaunchClick` and
    // `ActivateProcess` run only on the main thread from `main()` before
    // `eframe` opens a window; every class and object is checked for nil before
    // it is messaged, `yieldActivationToApplication:` is guarded by
    // `respondsToSelector:`, and each `objc_msgSend` cast matches its
    // selector's signature (`f64`, `usize`, `bool`, `pid_t`).
    unsafe { dispatch_macos_notification_native_impl(action) }
}

/// Sets or clears (`None`) the Dock tile's badge.
///
/// # Safety
/// Main thread only: `NSApplication` and its Dock tile are AppKit objects.
unsafe fn set_dock_badge_impl(label: Option<&str>) {
    let pool = objc_autoreleasePoolPush();
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let cls_application = objc_getClass(c"NSApplication".as_ptr());
    if !cls_application.is_null() {
        let application = msg_send_0(
            cls_application,
            sel_registerName(c"sharedApplication".as_ptr()),
        );
        if !application.is_null() {
            let tile = msg_send_0(application, sel_registerName(c"dockTile".as_ptr()));
            if !tile.is_null() {
                // A nil label is how AppKit is told to remove the badge.
                let text = label.map_or(std::ptr::null_mut(), |label| to_nsstring(label));
                msg_send_1(tile, sel_registerName(c"setBadgeLabel:".as_ptr()), text);
            }
        }
    }
    objc_autoreleasePoolPop(pool);
}

/// The number on the Dock icon, or none. Only the bundled app has a Dock tile
/// of its own to mark, and a test binary must not start AppKit; call from the
/// frame, which eframe runs on the main thread.
pub(crate) fn set_dock_badge(label: Option<&str>) {
    if !is_bundled_app() {
        return;
    }
    // SAFETY: called from `OperonApp::update`, which eframe runs on the main
    // thread, as AppKit requires; every receiver is checked for nil before it
    // is messaged; `to_nsstring` returns an autoreleased string that the pool
    // opened inside keeps alive until `setBadgeLabel:` has copied it; the
    // selectors' signatures (no argument, one object argument) match the
    // `MsgSend0` and `MsgSend1` casts, and what the cast reads back from the
    // void `setBadgeLabel:` is discarded unread.
    unsafe { set_dock_badge_impl(label) }
}

// --- the keyboard and the input method (change 367) --------------------------
//
// winit's view class keeps its window, pointer and drawing methods; the eight
// below are replaced on it with these, which report to `crate::text_input`
// instead of winit's own state machine. `firstRectForCharacterRange:` stays
// winit's, so the candidate window still follows the caret egui reports.

#[repr(C)]
#[derive(Clone, Copy)]
struct NSRange {
    location: usize,
    length: usize,
}

/// `NSNotFound`.
const NS_NOT_FOUND: usize = isize::MAX as usize;

extern "C" {
    fn object_getClass(object: *mut c_void) -> *mut c_void;
    fn class_getName(class: *mut c_void) -> *const c_char;
    fn class_getSuperclass(class: *mut c_void) -> *mut c_void;
    fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
    fn method_getTypeEncoding(method: *mut c_void) -> *const c_char;
    fn class_replaceMethod(
        class: *mut c_void,
        selector: *mut c_void,
        implementation: *const c_void,
        types: *const c_char,
    ) -> *const c_void;
}

type MsgSendCount = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
type MsgSendIndex = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
type MsgSendTest = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool;
type MsgSendKeyCode = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u16;
type MsgSendUtf8 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char;

/// # Safety
/// `string` is nil or an `NSString`.
unsafe fn nsstring_to_string(string: *mut c_void) -> String {
    if string.is_null() {
        return String::new();
    }
    let utf8: MsgSendUtf8 = std::mem::transmute(objc_msgSend as *const ());
    let bytes = utf8(string, sel_registerName(c"UTF8String".as_ptr()));
    if bytes.is_null() {
        return String::new();
    }
    CStr::from_ptr(bytes).to_string_lossy().into_owned()
}

/// The text AppKit handed over, which is an `NSString` or an
/// `NSAttributedString` and says so only at run time.
///
/// # Safety
/// `object` is nil or one of those two.
unsafe fn text_of(object: *mut c_void) -> String {
    if object.is_null() {
        return String::new();
    }
    let is_kind: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let attributed = objc_getClass(c"NSAttributedString".as_ptr());
    if !attributed.is_null()
        && is_kind(
            object,
            sel_registerName(c"isKindOfClass:".as_ptr()),
            attributed,
        )
    {
        return nsstring_to_string(msg_send_0(object, sel_registerName(c"string".as_ptr())));
    }
    nsstring_to_string(object)
}

/// # Safety
/// `event` is a key-down or key-up `NSEvent`; `characters` raises on any other.
unsafe fn key_stroke_of(event: *mut c_void) -> text_input::KeyStroke {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let key_code: MsgSendKeyCode = std::mem::transmute(objc_msgSend as *const ());
    let flags: MsgSendCount = std::mem::transmute(objc_msgSend as *const ());
    let characters =
        nsstring_to_string(msg_send_0(event, sel_registerName(c"characters".as_ptr())));
    let unmodified = nsstring_to_string(msg_send_0(
        event,
        sel_registerName(c"charactersIgnoringModifiers".as_ptr()),
    ));
    text_input::KeyStroke::from_appkit(
        key_code(event, sel_registerName(c"keyCode".as_ptr())),
        &characters,
        &unmodified,
        flags(event, sel_registerName(c"modifierFlags".as_ptr())) as u64,
    )
}

/// The general pasteboard's text, for ⌘V.
///
/// # Safety
/// Main thread only.
unsafe fn pasteboard_string() -> Option<String> {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let class = objc_getClass(c"NSPasteboard".as_ptr());
    if class.is_null() {
        return None;
    }
    let board = msg_send_0(class, sel_registerName(c"generalPasteboard".as_ptr()));
    if board.is_null() {
        return None;
    }
    let text = msg_send_1(
        board,
        sel_registerName(c"stringForType:".as_ptr()),
        to_nsstring("public.utf8-plain-text"),
    );
    (!text.is_null()).then(|| nsstring_to_string(text))
}

/// `keyDown:`. Asks the input method about the key while a field wants it,
/// and reports the key as a key otherwise.
unsafe extern "C" fn text_input_key_down(
    view: *mut c_void,
    _selector: *mut c_void,
    event: *mut c_void,
) {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let stroke = key_stroke_of(event);
    let pasted = if stroke.clipboard_chord() == Some(text_input::ClipboardChord::Paste) {
        pasteboard_string()
    } else {
        None
    };
    let (asks, discard) = text_input::with(|input| (input.ime_allowed(), input.take_discard()))
        .unwrap_or((false, false));
    if discard {
        let context = msg_send_0(view, sel_registerName(c"inputContext".as_ptr()));
        if !context.is_null() {
            msg_send_0(context, sel_registerName(c"discardMarkedText".as_ptr()));
        }
    }
    if asks {
        text_input::with(|input| input.begin_press(stroke, pasted));
        let events = msg_send_1(
            objc_getClass(c"NSArray".as_ptr()),
            sel_registerName(c"arrayWithObject:".as_ptr()),
            event,
        );
        // Calls back into the methods below, none of which is inside
        // `text_input::with` while this runs.
        msg_send_1(
            view,
            sel_registerName(c"interpretKeyEvents:".as_ptr()),
            events,
        );
        text_input::with(text_input::TextInput::end_press);
    } else {
        text_input::with(|input| input.press_without_ime(stroke, pasted));
    }
    text_input::request_repaint();
}

/// `kTSMDocumentSupportDocumentAccessPropertyTag`: AppKit marks the document of
/// every input context with it, and to the Korean input method it says that text
/// already typed can be read back and replaced. A terminal has no such text, so
/// the mark is taken off: with it, the first syllable after switching to Korean
/// arrived as the letters it is made of (ㅎㅏㄴ).
const TSM_DOCUMENT_ACCESS: u32 = u32::from_be_bytes(*b"dapy");

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn TSMGetActiveDocument() -> *mut c_void;
    fn TSMRemoveDocumentProperty(document: *mut c_void, tag: u32) -> i32;
}

/// Takes that mark off the document of `view`'s input context.
///
/// # Safety
/// `view` answers `inputContext`, and what it answers with is nil or answers
/// `activate`. In the application, main thread only.
pub(crate) unsafe fn withdraw_document_access(view: *mut c_void) {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let context = msg_send_0(view, sel_registerName(c"inputContext".as_ptr()));
    if context.is_null() {
        return;
    }
    // The document is made by the first `activate` and marked then, once.
    msg_send_0(context, sel_registerName(c"activate".as_ptr()));
    let document = TSMGetActiveDocument();
    if !document.is_null() {
        TSMRemoveDocumentProperty(document, TSM_DOCUMENT_ACCESS);
    }
}

/// `keyUp:`.
unsafe extern "C" fn text_input_key_up(
    _view: *mut c_void,
    _selector: *mut c_void,
    event: *mut c_void,
) {
    let stroke = key_stroke_of(event);
    text_input::with(|input| input.release(&stroke));
    text_input::request_repaint();
}

/// `insertText:replacementRange:`.
unsafe extern "C" fn text_input_insert_text(
    _view: *mut c_void,
    _selector: *mut c_void,
    string: *mut c_void,
    _replacement: NSRange,
) {
    let text = text_of(string);
    text_input::with(|input| input.insert_text(&text));
    text_input::request_repaint();
}

/// `setMarkedText:selectedRange:replacementRange:`.
unsafe extern "C" fn text_input_set_marked_text(
    _view: *mut c_void,
    _selector: *mut c_void,
    string: *mut c_void,
    selected: NSRange,
    _replacement: NSRange,
) {
    let text = text_of(string);
    text_input::with(|input| input.set_marked_text(&text, (selected.location, selected.length)));
    text_input::request_repaint();
}

/// `unmarkText`.
unsafe extern "C" fn text_input_unmark_text(_view: *mut c_void, _selector: *mut c_void) {
    text_input::with(text_input::TextInput::unmark_text);
    text_input::request_repaint();
}

/// `hasMarkedText`.
unsafe extern "C" fn text_input_has_marked_text(
    _view: *mut c_void,
    _selector: *mut c_void,
) -> bool {
    text_input::with(|input| input.marked_utf16_len() > 0).unwrap_or(false)
}

/// `markedRange`.
unsafe extern "C" fn text_input_marked_range(
    _view: *mut c_void,
    _selector: *mut c_void,
) -> NSRange {
    match text_input::with(|input| input.marked_utf16_len()) {
        Some(length) if length > 0 => NSRange {
            location: 0,
            length,
        },
        _ => NSRange {
            location: NS_NOT_FOUND,
            length: 0,
        },
    }
}

/// `doCommandBySelector:`. The command is not performed: the key it stands
/// for is what egui is told about.
unsafe extern "C" fn text_input_do_command(
    _view: *mut c_void,
    _selector: *mut c_void,
    _command: *mut c_void,
) {
    text_input::with(text_input::TextInput::do_command);
}

/// Puts the eight methods above on the class of the window's content view.
/// All of them or none: half of winit's reading and half of this one is worse
/// than either.
///
/// # Safety
/// Main thread only, after the window exists.
unsafe fn install_text_input_impl() -> bool {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let count: MsgSendCount = std::mem::transmute(objc_msgSend as *const ());
    let object_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
    let cls_application = objc_getClass(c"NSApplication".as_ptr());
    if cls_application.is_null() {
        return false;
    }
    let application = msg_send_0(
        cls_application,
        sel_registerName(c"sharedApplication".as_ptr()),
    );
    if application.is_null() {
        return false;
    }
    let windows = msg_send_0(application, sel_registerName(c"windows".as_ptr()));
    if windows.is_null() {
        return false;
    }
    let marks = sel_registerName(c"setMarkedText:selectedRange:replacementRange:".as_ptr());
    let mut class = std::ptr::null_mut();
    let mut view = std::ptr::null_mut();
    for index in 0..count(windows, sel_registerName(c"count".as_ptr())) {
        let window = object_at(windows, sel_registerName(c"objectAtIndex:".as_ptr()), index);
        let content = msg_send_0(window, sel_registerName(c"contentView".as_ptr()));
        if content.is_null()
            || !responds(
                content,
                sel_registerName(c"respondsToSelector:".as_ptr()),
                marks,
            )
        {
            continue;
        }
        // winit's own class, by name, wherever it sits above the view's:
        // AccessKit puts a subclass of its own on the instance, and an
        // AppKit class must never be written to.
        let mut candidate = object_getClass(content);
        while !candidate.is_null() && CStr::from_ptr(class_getName(candidate)) != c"WinitView" {
            candidate = class_getSuperclass(candidate);
        }
        if !candidate.is_null() {
            class = candidate;
            view = content;
            break;
        }
    }
    if class.is_null() {
        return false;
    }
    let methods: [(&CStr, *const c_void); 8] = [
        (c"keyDown:", text_input_key_down as *const c_void),
        (c"keyUp:", text_input_key_up as *const c_void),
        (
            c"insertText:replacementRange:",
            text_input_insert_text as *const c_void,
        ),
        (
            c"setMarkedText:selectedRange:replacementRange:",
            text_input_set_marked_text as *const c_void,
        ),
        (c"unmarkText", text_input_unmark_text as *const c_void),
        (
            c"hasMarkedText",
            text_input_has_marked_text as *const c_void,
        ),
        (c"markedRange", text_input_marked_range as *const c_void),
        (
            c"doCommandBySelector:",
            text_input_do_command as *const c_void,
        ),
    ];
    let mut replacements = Vec::with_capacity(methods.len());
    for (name, implementation) in methods {
        let selector = sel_registerName(name.as_ptr());
        let method = class_getInstanceMethod(class, selector);
        if method.is_null() {
            return false;
        }
        replacements.push((selector, implementation, method_getTypeEncoding(method)));
    }
    for (selector, implementation, types) in replacements {
        class_replaceMethod(class, selector, implementation, types);
    }
    withdraw_document_access(view);
    true
}

/// Hands the keyboard and the input method to `crate::text_input`. False when
/// the view is not the one this was written against, and then nothing was
/// changed: winit goes on reading the keyboard as before.
pub(crate) fn install_text_input(ctx: &egui::Context) -> bool {
    // SAFETY: called from eframe's creation callback, which runs on the main
    // thread after the window and its content view exist. Every receiver is
    // checked for nil before it is messaged, and each `objc_msgSend` cast
    // matches its selector's signature. Only the class named `WinitView` is
    // written to, with `class_replaceMethod`, which adds to that class and
    // never to its superclass; each replacement takes the type
    // encoding of the method it replaces, and its parameters are that
    // method's (`NSRange` is two machine words, passed and returned in
    // registers on arm64 and x86_64). The replacements touch only
    // thread-local state through `text_input::with`, which refuses a nested
    // borrow instead of panicking, so nothing unwinds into AppKit.
    let installed = unsafe { install_text_input_impl() };
    if installed {
        text_input::keyboard_installed(ctx);
    }
    installed
}

pub(crate) fn is_bundled_app() -> bool {
    dispatch_macos_notification_native(NativeNotificationAction::CheckBundle).unwrap_or(false)
}

pub(crate) fn request_notification_authorization() {
    if is_bundled_app() {
        let _ = dispatch_macos_notification_native(NativeNotificationAction::RequestAuthorization);
    }
}

/// A click on it opens `session`, unless AppleScript had to send it.
pub(crate) fn send_macos_notification(title: &str, body: &str, session: Uuid) -> Result<()> {
    if is_bundled_app() {
        if let Ok(true) = dispatch_macos_notification_native(NativeNotificationAction::Send {
            title,
            body,
            session,
        }) {
            return Ok(());
        }
    }
    send_macos_notification_osascript(title, body)
}

pub(crate) fn send_macos_notification_osascript(title: &str, body: &str) -> Result<()> {
    let title = escape_applescript_string(title);
    let body = escape_applescript_string(body);
    let script = format!("display notification \"{body}\" with title \"{title}\"");
    let mut command = Command::new("osascript");
    command.args(["-e", &script]);
    run_system_command(&mut command).context(tr("macOS 通知の送信"))
}
pub(crate) fn run_system_command(command: &mut Command) -> Result<()> {
    let output = run_command_with_timeout(command, Duration::from_secs(10))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()))
    }
}
pub(crate) fn escape_applescript_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], " ")
}
pub(crate) fn command_output_in_dir<const N: usize>(
    program: &str,
    args: [&str; N],
    cwd: &Path,
) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(20))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()))
    }
}
pub(crate) fn git_output(path: &Path, arguments: &[&str]) -> Result<String> {
    let mut command = crate::git::git_command(path);
    command.args(arguments);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(20))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(anyhow!(String::from_utf8_lossy(&output.stderr).to_string()))
    }
}

// --- macOS Rich Viewer Native Bridges (WebKit / CoreGraphics PDF / PDFKit / AVFoundation) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PdfDocMetadata {
    pub(crate) page_count: usize,
    pub(crate) encrypted: bool,
}

#[derive(Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PdfPagePixels {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

impl std::fmt::Debug for PdfPagePixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfPagePixels")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct WebViewSnapshot {
    pub(crate) current_url: String,
    pub(crate) title: String,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    pub(crate) is_loading: bool,
    pub(crate) estimated_progress: f64,
    pub(crate) find_matches: Option<(usize, usize)>,
    pub(crate) error: Option<String>,
    pub(crate) has_keyboard: bool,
}

#[allow(dead_code)]
pub(crate) enum WebViewCommand<'a> {
    SyncViewport {
        visible: bool,
        rect: egui::Rect,
    },
    LoadUrl(&'a str),
    LoadFile(&'a Path),
    LoadHtml {
        html: &'a str,
        base_url: Option<&'a str>,
    },
    GoBack,
    GoForward,
    Reload,
    StopLoading,
    SetZoom(f64),
    Find {
        query: &'a str,
        forward: bool,
    },
    ClearFind,
    SetFindOpen(bool),
    FocusHost,
    EvaluateJs(&'a str),
    CaptureSnapshot {
        request_id: u64,
        rect: Option<egui::Rect>,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AxNodeRaw {
    pub(crate) role: String,
    pub(crate) title: Option<String>,
    pub(crate) identifier: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) frame: [f32; 4],
    pub(crate) children: Vec<AxNodeRaw>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AxTreeResult {
    pub(crate) trusted: bool,
    pub(crate) content_bounds: Option<[f32; 4]>,
    pub(crate) nodes: Vec<AxNodeRaw>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MediaMetadata {
    pub(crate) duration_seconds: Option<f64>,
    pub(crate) has_video: bool,
    pub(crate) has_audio: bool,
    pub(crate) is_playable: bool,
    pub(crate) natural_size: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MediaPlaybackSnapshot {
    pub(crate) is_playing: bool,
    pub(crate) current_seconds: f64,
    pub(crate) duration_seconds: Option<f64>,
    pub(crate) volume: f32,
}

#[allow(dead_code)]
pub(crate) fn pdf_inspect_file(path: &Path) -> Result<PdfDocMetadata> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::PdfInspect {
            path,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("PDF bridge unavailable")))
}

#[allow(dead_code)]
pub(crate) fn pdf_render_page(path: &Path, page_index: usize, scale: f32) -> Result<PdfPagePixels> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::PdfRenderPage {
            path,
            page_index,
            scale,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("PDF render bridge unavailable")))
}

#[allow(dead_code)]
pub(crate) fn pdf_extract_page_text(path: &Path, page_index: usize) -> Result<String> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::PdfExtractText {
            path,
            page_index,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("PDFKit text bridge unavailable")))
}

#[allow(dead_code)]
pub(crate) fn pdf_search_text(path: &Path, query: &str) -> Result<Vec<usize>> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::PdfSearch {
            path,
            query,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("PDFKit search bridge unavailable")))
}

pub(crate) fn webview_set_local_preview(tab_id: Uuid, local_preview: bool) {
    if let Ok(mut set) = LOCAL_PREVIEW_TABS.lock() {
        if local_preview {
            set.insert(tab_id);
        } else {
            set.remove(&tab_id);
        }
    }
}

#[allow(dead_code)]
pub(crate) fn webview_ensure_and_sync(
    tab_id: Uuid,
    ctx: &egui::Context,
    cmd: WebViewCommand<'_>,
) -> Option<WebViewSnapshot> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::WebViewSync {
            tab_id,
            ctx,
            cmd,
            out: &mut out,
        },
    ));
    out
}

#[allow(dead_code)]
pub(crate) fn webview_poll_snapshot(tab_id: Uuid) -> Option<WebViewSnapshot> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::WebViewPoll {
            tab_id,
            out: &mut out,
        },
    ));
    out
}

/// Takes one page's native view off the window; the others stay.
pub(crate) fn webview_hide(tab_id: Uuid, ctx: &egui::Context) {
    let _ = webview_ensure_and_sync(
        tab_id,
        ctx,
        WebViewCommand::SyncViewport {
            visible: false,
            rect: egui::Rect::NOTHING,
        },
    );
}

/// Whether the keyboard is in this page's native view.
pub(crate) fn webview_has_keyboard(tab_id: Uuid) -> bool {
    webview_poll_snapshot(tab_id).is_some_and(|snapshot| snapshot.has_keyboard)
}

#[allow(dead_code)]
pub(crate) fn webview_hide_all() {
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::WebViewHideAll,
    ));
}

#[allow(dead_code)]
pub(crate) fn webview_destroy(tab_id: Uuid) {
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::WebViewDestroy { tab_id },
    ));
}

#[allow(dead_code)]
pub(crate) fn webview_take_visual_messages(tab_id: Uuid) -> Vec<String> {
    VISUAL_JS_MESSAGES
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&tab_id))
        .unwrap_or_default()
}

#[allow(dead_code)]
pub(crate) fn webview_take_snapshot_results(
    tab_id: Uuid,
) -> Vec<(u64, std::result::Result<Vec<u8>, String>)> {
    WEB_SNAPSHOT_RESULTS
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&tab_id))
        .unwrap_or_default()
}

#[allow(dead_code)]
pub(crate) fn ios_simulator_ax_tree(device_name: &str) -> Result<AxTreeResult> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::IosSimulatorAxTree {
            device_name,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("ApplicationServices AX bridge unavailable")))
}

#[allow(dead_code)]
pub(crate) fn media_probe_file(path: &Path) -> Result<MediaMetadata> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::MediaProbe {
            path,
            out: &mut out,
        },
    ))?;
    out.unwrap_or_else(|| Err(anyhow!("AVFoundation probe bridge unavailable")))
}

#[allow(dead_code)]
pub(crate) fn media_player_sync(
    tab_id: Uuid,
    path: &Path,
    play: Option<bool>,
    seek_seconds: Option<f64>,
    volume: Option<f32>,
    video_rect: Option<egui::Rect>,
    visible: bool,
) -> Option<MediaPlaybackSnapshot> {
    let mut out = None;
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::MediaSync {
            tab_id,
            path,
            play,
            seek_seconds,
            volume,
            video_rect,
            visible,
            out: &mut out,
        },
    ));
    out
}

#[allow(dead_code)]
pub(crate) fn media_player_stop(tab_id: Uuid) {
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::MediaStop { tab_id },
    ));
}

#[allow(dead_code)]
pub(crate) fn media_player_stop_all() {
    let _ = dispatch_macos_notification_native(NativeNotificationAction::Viewer(
        ViewerNativeAction::MediaStopAll,
    ));
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGAffineTransform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn objc_msgSend_stret();
}

type MsgSendVoid = unsafe extern "C" fn(*mut c_void, *mut c_void);
type MsgSendVoid1 = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
type MsgSendVoid2 = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);
type MsgSendVoid3 =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, *mut c_void);
type MsgSendBool = unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool;
type MsgSendSetBool = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
type MsgSendUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
type MsgSendSetUsize = unsafe extern "C" fn(*mut c_void, *mut c_void, usize);
type MsgSendSetIsize = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
type MsgSendF64Ret = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
type MsgSendSetF64 = unsafe extern "C" fn(*mut c_void, *mut c_void, f64);
type MsgSendF32Ret = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f32;
type MsgSendSetF32 = unsafe extern "C" fn(*mut c_void, *mut c_void, f32);
type MsgSendInitWithFrame = unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect) -> *mut c_void;
type MsgSendInitWithFrameConfig =
    unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect, *mut c_void) -> *mut c_void;
type MsgSendInitWithContentRect =
    unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect, usize, usize, bool) -> *mut c_void;
type MsgSendSetFrameDisplay = unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect, bool);
type MsgSendSetRect = unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect);
type MsgSendUsizePtr =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void) -> *mut c_void;
type MsgSendPtr = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_void;
type MsgSendPidRet = unsafe extern "C" fn(*mut c_void, *mut c_void) -> libc::pid_t;
type MsgSendAddChildWindow = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize);
type MsgSendFindWithOpts =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, usize) -> *mut c_void;
type MsgSend1RetUsize = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> usize;
type MsgSendCMTime1 = unsafe extern "C" fn(*mut c_void, *mut c_void, CMTime);
type MsgSendSize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGSize;

#[cfg(target_arch = "aarch64")]
unsafe fn msg_send_rect(obj: *mut c_void, sel: *mut c_void) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect =
        std::mem::transmute(objc_msgSend as *const ());
    f(obj, sel)
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_rect(obj: *mut c_void, sel: *mut c_void) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect =
        std::mem::transmute(objc_msgSend_stret as *const ());
    f(obj, sel)
}

#[cfg(target_arch = "aarch64")]
unsafe fn msg_send_convert_rect_to_screen(
    obj: *mut c_void,
    sel: *mut c_void,
    rect: CGRect,
) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect) -> CGRect =
        std::mem::transmute(objc_msgSend as *const ());
    f(obj, sel, rect)
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_convert_rect_to_screen(
    obj: *mut c_void,
    sel: *mut c_void,
    rect: CGRect,
) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect) -> CGRect =
        std::mem::transmute(objc_msgSend_stret as *const ());
    f(obj, sel, rect)
}

#[cfg(target_arch = "aarch64")]
unsafe fn msg_send_convert_rect_from_view(
    obj: *mut c_void,
    sel: *mut c_void,
    rect: CGRect,
    to_view: *mut c_void,
) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect, *mut c_void) -> CGRect =
        std::mem::transmute(objc_msgSend as *const ());
    f(obj, sel, rect, to_view)
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_convert_rect_from_view(
    obj: *mut c_void,
    sel: *mut c_void,
    rect: CGRect,
    to_view: *mut c_void,
) -> CGRect {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect, *mut c_void) -> CGRect =
        std::mem::transmute(objc_msgSend_stret as *const ());
    f(obj, sel, rect, to_view)
}

#[cfg(target_arch = "aarch64")]
unsafe fn msg_send_cmtime(obj: *mut c_void, sel: *mut c_void) -> CMTime {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> CMTime =
        std::mem::transmute(objc_msgSend as *const ());
    f(obj, sel)
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_cmtime(obj: *mut c_void, sel: *mut c_void) -> CMTime {
    let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> CMTime =
        std::mem::transmute(objc_msgSend_stret as *const ());
    f(obj, sel)
}

struct CoreGraphicsFns {
    cg_pdf_document_create_with_url: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    cg_pdf_document_release: unsafe extern "C" fn(*mut c_void),
    cg_pdf_document_get_number_of_pages: unsafe extern "C" fn(*mut c_void) -> usize,
    cg_pdf_document_is_encrypted: unsafe extern "C" fn(*mut c_void) -> bool,
    cg_pdf_document_is_unlocked: unsafe extern "C" fn(*mut c_void) -> bool,
    cg_pdf_document_get_page: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    cg_pdf_page_get_box_rect: unsafe extern "C" fn(*mut c_void, i32) -> CGRect,
    cg_pdf_page_get_rotation_angle: unsafe extern "C" fn(*mut c_void) -> i32,
    cg_pdf_page_get_drawing_transform:
        unsafe extern "C" fn(*mut c_void, i32, CGRect, i32, bool) -> CGAffineTransform,
    cg_color_space_create_device_rgb: unsafe extern "C" fn() -> *mut c_void,
    cg_color_space_release: unsafe extern "C" fn(*mut c_void),
    cg_bitmap_context_create: unsafe extern "C" fn(
        *mut c_void,
        usize,
        usize,
        usize,
        usize,
        *mut c_void,
        u32,
    ) -> *mut c_void,
    cg_context_set_rgb_fill_color: unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64),
    cg_context_fill_rect: unsafe extern "C" fn(*mut c_void, CGRect),
    cg_context_concat_ctm: unsafe extern "C" fn(*mut c_void, CGAffineTransform),
    cg_context_draw_pdf_page: unsafe extern "C" fn(*mut c_void, *mut c_void),
    cg_context_release: unsafe extern "C" fn(*mut c_void),
}

static CORE_GRAPHICS_FNS: std::sync::OnceLock<Option<CoreGraphicsFns>> = std::sync::OnceLock::new();

unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Option<T> {
    let ptr = libc::dlsym(handle, name.as_ptr());
    if ptr.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&ptr))
}

unsafe fn core_graphics() -> Option<&'static CoreGraphicsFns> {
    CORE_GRAPHICS_FNS
        .get_or_init(|| {
            let handle = libc::dlopen(
                c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics".as_ptr(),
                libc::RTLD_LAZY,
            );
            if handle.is_null() {
                return None;
            }
            Some(CoreGraphicsFns {
                cg_pdf_document_create_with_url: load_sym(handle, c"CGPDFDocumentCreateWithURL")?,
                cg_pdf_document_release: load_sym(handle, c"CGPDFDocumentRelease")?,
                cg_pdf_document_get_number_of_pages: load_sym(
                    handle,
                    c"CGPDFDocumentGetNumberOfPages",
                )?,
                cg_pdf_document_is_encrypted: load_sym(handle, c"CGPDFDocumentIsEncrypted")?,
                cg_pdf_document_is_unlocked: load_sym(handle, c"CGPDFDocumentIsUnlocked")?,
                cg_pdf_document_get_page: load_sym(handle, c"CGPDFDocumentGetPage")?,
                cg_pdf_page_get_box_rect: load_sym(handle, c"CGPDFPageGetBoxRect")?,
                cg_pdf_page_get_rotation_angle: load_sym(handle, c"CGPDFPageGetRotationAngle")?,
                cg_pdf_page_get_drawing_transform: load_sym(
                    handle,
                    c"CGPDFPageGetDrawingTransform",
                )?,
                cg_color_space_create_device_rgb: load_sym(handle, c"CGColorSpaceCreateDeviceRGB")?,
                cg_color_space_release: load_sym(handle, c"CGColorSpaceRelease")?,
                cg_bitmap_context_create: load_sym(handle, c"CGBitmapContextCreate")?,
                cg_context_set_rgb_fill_color: load_sym(handle, c"CGContextSetRGBFillColor")?,
                cg_context_fill_rect: load_sym(handle, c"CGContextFillRect")?,
                cg_context_concat_ctm: load_sym(handle, c"CGContextConcatCTM")?,
                cg_context_draw_pdf_page: load_sym(handle, c"CGContextDrawPDFPage")?,
                cg_context_release: load_sym(handle, c"CGContextRelease")?,
            })
        })
        .as_ref()
}

unsafe fn nsurl_for_path(path: &Path) -> *mut c_void {
    let cls_url = objc_getClass(c"NSURL".as_ptr());
    if cls_url.is_null() {
        return std::ptr::null_mut();
    }
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let path_str = path.to_string_lossy();
    msg_send_1(
        cls_url,
        sel_registerName(c"fileURLWithPath:".as_ptr()),
        to_nsstring(&path_str),
    )
}

unsafe fn pdf_inspect_impl(path: &Path) -> Result<PdfDocMetadata> {
    let cg = core_graphics().ok_or_else(|| anyhow!("CoreGraphics framework unavailable"))?;
    let url = nsurl_for_path(path);
    if url.is_null() {
        bail!("Invalid file URL");
    }
    let doc = (cg.cg_pdf_document_create_with_url)(url);
    if doc.is_null() {
        bail!("Could not parse PDF document");
    }
    let encrypted =
        (cg.cg_pdf_document_is_encrypted)(doc) && !(cg.cg_pdf_document_is_unlocked)(doc);
    let page_count = (cg.cg_pdf_document_get_number_of_pages)(doc);
    (cg.cg_pdf_document_release)(doc);
    Ok(PdfDocMetadata {
        page_count,
        encrypted,
    })
}

unsafe fn pdf_render_page_impl(
    path: &Path,
    page_index: usize,
    scale: f32,
) -> Result<PdfPagePixels> {
    let cg = core_graphics().ok_or_else(|| anyhow!("CoreGraphics framework unavailable"))?;
    let url = nsurl_for_path(path);
    if url.is_null() {
        bail!("Invalid file URL");
    }
    let doc = (cg.cg_pdf_document_create_with_url)(url);
    if doc.is_null() {
        bail!("Could not parse PDF document");
    }
    let page_count = (cg.cg_pdf_document_get_number_of_pages)(doc);
    if page_index >= page_count {
        (cg.cg_pdf_document_release)(doc);
        bail!("PDF page index {page_index} out of bounds ({page_count})");
    }
    let page = (cg.cg_pdf_document_get_page)(doc, page_index + 1);
    if page.is_null() {
        (cg.cg_pdf_document_release)(doc);
        bail!("PDF page {} returned null", page_index + 1);
    }
    let mut box_rect = (cg.cg_pdf_page_get_box_rect)(page, 1); // kCGPDFCropBox
    if box_rect.size.width <= 0.0 || box_rect.size.height <= 0.0 {
        box_rect = (cg.cg_pdf_page_get_box_rect)(page, 0); // kCGPDFMediaBox
    }
    let rot = (cg.cg_pdf_page_get_rotation_angle)(page).rem_euclid(360);
    let (raw_w, raw_h) = if rot == 90 || rot == 270 {
        (box_rect.size.height.abs(), box_rect.size.width.abs())
    } else {
        (box_rect.size.width.abs(), box_rect.size.height.abs())
    };
    let clamped_scale = f64::from(scale.clamp(0.25, 4.0));
    let mut width = (raw_w * clamped_scale).round().max(1.0) as usize;
    let mut height = (raw_h * clamped_scale).round().max(1.0) as usize;
    const MAX_DIM: usize = 3072;
    if width > MAX_DIM || height > MAX_DIM {
        let ratio = (MAX_DIM as f64 / width as f64).min(MAX_DIM as f64 / height as f64);
        width = ((width as f64 * ratio).round() as usize).max(1);
        height = ((height as f64 * ratio).round() as usize).max(1);
    }
    let color_space = (cg.cg_color_space_create_device_rgb)();
    if color_space.is_null() {
        (cg.cg_pdf_document_release)(doc);
        bail!("Failed to create RGB color space");
    }
    let mut rgba = vec![0u8; width * height * 4];
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12)
    let bitmap_info: u32 = 1 | (4 << 12);
    let ctx = (cg.cg_bitmap_context_create)(
        rgba.as_mut_ptr().cast(),
        width,
        height,
        8,
        width * 4,
        color_space,
        bitmap_info,
    );
    (cg.cg_color_space_release)(color_space);
    if ctx.is_null() {
        (cg.cg_pdf_document_release)(doc);
        bail!("Failed to create CGBitmapContext");
    }
    let dest = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: width as f64,
            height: height as f64,
        },
    };
    (cg.cg_context_set_rgb_fill_color)(ctx, 1.0, 1.0, 1.0, 1.0);
    (cg.cg_context_fill_rect)(ctx, dest);
    let transform = (cg.cg_pdf_page_get_drawing_transform)(page, 1, dest, 0, true);
    (cg.cg_context_concat_ctm)(ctx, transform);
    (cg.cg_context_draw_pdf_page)(ctx, page);
    (cg.cg_context_release)(ctx);
    (cg.cg_pdf_document_release)(doc);
    Ok(PdfPagePixels {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

unsafe fn open_pdfkit_document(path: &Path) -> Result<*mut c_void> {
    libc::dlopen(
        c"/System/Library/Frameworks/PDFKit.framework/PDFKit".as_ptr(),
        libc::RTLD_LAZY,
    );
    let cls_pdf = objc_getClass(c"PDFDocument".as_ptr());
    if cls_pdf.is_null() {
        bail!("PDFKit PDFDocument unavailable");
    }
    let url = nsurl_for_path(path);
    if url.is_null() {
        bail!("Invalid file URL");
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let alloc = msg_send_0(cls_pdf, sel_registerName(c"alloc".as_ptr()));
    let doc = msg_send_1(alloc, sel_registerName(c"initWithURL:".as_ptr()), url);
    if doc.is_null() {
        bail!("PDFKit failed to open PDF");
    }
    msg_send_0(doc, sel_registerName(c"autorelease".as_ptr()));
    Ok(doc)
}

unsafe fn pdf_extract_text_impl(path: &Path, page_index: usize) -> Result<String> {
    let doc = open_pdfkit_document(path)?;
    let count_fn: MsgSendUsize = std::mem::transmute(objc_msgSend as *const ());
    let page_count = count_fn(doc, sel_registerName(c"pageCount".as_ptr()));
    if page_index >= page_count {
        return Ok(String::new());
    }
    let page_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let page = page_at(doc, sel_registerName(c"pageAtIndex:".as_ptr()), page_index);
    if page.is_null() {
        return Ok(String::new());
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let ns_text = msg_send_0(page, sel_registerName(c"string".as_ptr()));
    Ok(nsstring_to_string(ns_text))
}

unsafe fn pdf_search_impl(path: &Path, query: &str) -> Result<Vec<usize>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let doc = open_pdfkit_document(path)?;
    let find_fn: MsgSendFindWithOpts = std::mem::transmute(objc_msgSend as *const ());
    // NSCaseInsensitiveSearch = 1
    let selections = find_fn(
        doc,
        sel_registerName(c"findString:withOptions:".as_ptr()),
        to_nsstring(query),
        1,
    );
    if selections.is_null() {
        return Ok(Vec::new());
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let count_fn: MsgSendUsize = std::mem::transmute(objc_msgSend as *const ());
    let object_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let index_for_page: MsgSend1RetUsize = std::mem::transmute(objc_msgSend as *const ());
    let sel_count = sel_registerName(c"count".as_ptr());
    let sel_object_at = sel_registerName(c"objectAtIndex:".as_ptr());
    let sel_pages = sel_registerName(c"pages".as_ptr());
    let sel_index_for_page = sel_registerName(c"indexForPage:".as_ptr());
    let total = count_fn(selections, sel_count).min(500);
    let mut hits = Vec::new();
    for i in 0..total {
        let sel = object_at(selections, sel_object_at, i);
        let pages = msg_send_0(sel, sel_pages);
        if pages.is_null() {
            continue;
        }
        let p_count = count_fn(pages, sel_count);
        for p in 0..p_count {
            let page = object_at(pages, sel_object_at, p);
            if !page.is_null() {
                let idx = index_for_page(doc, sel_index_for_page, page);
                if idx != NS_NOT_FOUND && !hits.contains(&idx) {
                    hits.push(idx);
                }
            }
        }
    }
    hits.sort_unstable();
    Ok(hits)
}

unsafe fn find_parent_winit_window() -> Option<(*mut c_void, *mut c_void)> {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let count: MsgSendCount = std::mem::transmute(objc_msgSend as *const ());
    let object_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let cls_app = objc_getClass(c"NSApplication".as_ptr());
    if cls_app.is_null() {
        return None;
    }
    let app = msg_send_0(cls_app, sel_registerName(c"sharedApplication".as_ptr()));
    if app.is_null() {
        return None;
    }
    let windows = msg_send_0(app, sel_registerName(c"windows".as_ptr()));
    if windows.is_null() {
        return None;
    }
    for index in 0..count(windows, sel_registerName(c"count".as_ptr())) {
        let window = object_at(windows, sel_registerName(c"objectAtIndex:".as_ptr()), index);
        if window.is_null() {
            continue;
        }
        let content = msg_send_0(window, sel_registerName(c"contentView".as_ptr()));
        if content.is_null() {
            continue;
        }
        let mut candidate = object_getClass(content);
        while !candidate.is_null() {
            if CStr::from_ptr(class_getName(candidate)) == c"WinitView" {
                return Some((window, content));
            }
            candidate = class_getSuperclass(candidate);
        }
    }
    None
}

unsafe fn egui_rect_to_screen(
    parent_window: *mut c_void,
    content_view: *mut c_void,
    rect: egui::Rect,
) -> CGRect {
    let bounds = msg_send_rect(content_view, sel_registerName(c"bounds".as_ptr()));
    let is_flipped_fn: MsgSendBool = std::mem::transmute(objc_msgSend as *const ());
    let is_flipped = is_flipped_fn(content_view, sel_registerName(c"isFlipped".as_ptr()));
    let y = if is_flipped {
        f64::from(rect.min.y)
    } else {
        bounds.size.height - f64::from(rect.max.y)
    };
    let view_rect = CGRect {
        origin: CGPoint {
            x: f64::from(rect.min.x),
            y,
        },
        size: CGSize {
            width: f64::from(rect.width().max(1.0)),
            height: f64::from(rect.height().max(1.0)),
        },
    };
    let win_rect = msg_send_convert_rect_from_view(
        content_view,
        sel_registerName(c"convertRect:toView:".as_ptr()),
        view_rect,
        std::ptr::null_mut(),
    );
    msg_send_convert_rect_to_screen(
        parent_window,
        sel_registerName(c"convertRectToScreen:".as_ptr()),
        win_rect,
    )
}

unsafe extern "C" fn overlay_can_become_key(_self: *mut c_void, _sel: *mut c_void) -> bool {
    true
}

/// Whether a press inside a native view is Operon's rather than the page's:
/// the chords of `handle_app_shortcuts` that matter beside a page, and Esc
/// while its find bar is open.
pub(crate) fn overlay_key_is_operons(
    key: Option<egui::Key>,
    modifiers: egui::Modifiers,
    find_open: bool,
) -> bool {
    if modifiers.command {
        return matches!(
            key,
            Some(
                egui::Key::K
                    | egui::Key::L
                    | egui::Key::F
                    | egui::Key::R
                    | egui::Key::W
                    | egui::Key::T
                    | egui::Key::OpenBracket
                    | egui::Key::CloseBracket
                    | egui::Key::OpenCurlyBracket
                    | egui::Key::CloseCurlyBracket
                    | egui::Key::Comma
                    | egui::Key::Num1
                    | egui::Key::Num2
                    | egui::Key::Num3
                    | egui::Key::Num4
            )
        );
    }
    if modifiers.ctrl {
        // ⌃Tab and ⌃⇧Tab step through the row the page is a tab of.
        return !modifiers.alt && key == Some(egui::Key::Tab);
    }
    !modifiers.alt && find_open && key == Some(egui::Key::Escape)
}

unsafe extern "C" fn overlay_perform_key_equivalent(
    this: *mut c_void,
    _sel: *mut c_void,
    event: *mut c_void,
) -> bool {
    if event.is_null() {
        return false;
    }
    let stroke = key_stroke_of(event);
    let find_open = WEBVIEW_SLOTS
        .try_with(|cell| {
            cell.try_borrow().is_ok_and(|slots| {
                slots
                    .values()
                    .any(|slot| slot.overlay_window == this && slot.find_open)
            })
        })
        .unwrap_or(false);
    if overlay_key_is_operons(stroke.key, stroke.modifiers, find_open) {
        if let Some((parent_win, parent_content)) = find_parent_winit_window() {
            let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
            let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
            void0(parent_win, sel_registerName(c"makeKeyWindow".as_ptr()));
            void1(
                parent_win,
                sel_registerName(c"makeFirstResponder:".as_ptr()),
                parent_content,
            );
        }
        text_input::with(|input| input.press_without_ime(stroke, None));
        text_input::request_repaint();
        return true;
    }
    false
}

unsafe fn overlay_window_class() -> *mut c_void {
    let name = c"OperonOverlayWindow";
    let mut cls = objc_getClass(name.as_ptr());
    if !cls.is_null() {
        return cls;
    }
    let superclass = objc_getClass(c"NSWindow".as_ptr());
    if superclass.is_null() {
        return std::ptr::null_mut();
    }
    cls = objc_allocateClassPair(superclass, name.as_ptr(), 0);
    if cls.is_null() {
        return std::ptr::null_mut();
    }
    class_addMethod(
        cls,
        sel_registerName(c"canBecomeKeyWindow".as_ptr()),
        overlay_can_become_key as *const c_void,
        c"B@:".as_ptr(),
    );
    class_addMethod(
        cls,
        sel_registerName(c"performKeyEquivalent:".as_ptr()),
        overlay_perform_key_equivalent as *const c_void,
        c"B@:@".as_ptr(),
    );
    objc_registerClassPair(cls);
    cls
}

unsafe fn create_overlay_window(frame: CGRect) -> *mut c_void {
    let cls = overlay_window_class();
    if cls.is_null() {
        return std::ptr::null_mut();
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let init_fn: MsgSendInitWithContentRect = std::mem::transmute(objc_msgSend as *const ());
    let set_bool: MsgSendSetBool = std::mem::transmute(objc_msgSend as *const ());
    let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
    let alloc = msg_send_0(cls, sel_registerName(c"alloc".as_ptr()));
    // styleMask = 0 (NSWindowStyleMaskBorderless), backing = 2 (NSBackingStoreBuffered)
    let win = init_fn(
        alloc,
        sel_registerName(c"initWithContentRect:styleMask:backing:defer:".as_ptr()),
        frame,
        0,
        2,
        false,
    );
    if win.is_null() {
        return win;
    }
    set_bool(win, sel_registerName(c"setOpaque:".as_ptr()), false);
    set_bool(win, sel_registerName(c"setHasShadow:".as_ptr()), false);
    set_bool(
        win,
        sel_registerName(c"setIgnoresMouseEvents:".as_ptr()),
        false,
    );
    set_bool(
        win,
        sel_registerName(c"setReleasedWhenClosed:".as_ptr()),
        false,
    );
    let cls_color = objc_getClass(c"NSColor".as_ptr());
    if !cls_color.is_null() {
        let clear = msg_send_0(cls_color, sel_registerName(c"clearColor".as_ptr()));
        void1(
            win,
            sel_registerName(c"setBackgroundColor:".as_ptr()),
            clear,
        );
    }
    win
}

struct WebViewSlot {
    overlay_window: *mut c_void,
    webview: *mut c_void,
    delegate: *mut c_void,
    ctx: egui::Context,
    snapshot: WebViewSnapshot,
    visible: bool,
    find_open: bool,
    local_preview: bool,
    last_rect: Option<egui::Rect>,
}

static LOCAL_PREVIEW_TABS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<Uuid>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

std::thread_local! {
    static WEBVIEW_SLOTS: std::cell::RefCell<HashMap<Uuid, WebViewSlot>> =
        std::cell::RefCell::new(HashMap::new());
}

static WEB_FIND_STATE: std::sync::Mutex<Option<(Uuid, bool)>> = std::sync::Mutex::new(None);
static WEB_FIND_CTX: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

const VISUAL_HANDLER_NAME: &str = "operonVisual";
const MAX_VISUAL_MESSAGES_PER_TAB: usize = 64;
const MAX_SNAPSHOT_QUEUE: usize = 32;

static VISUAL_JS_MESSAGES: std::sync::LazyLock<std::sync::Mutex<HashMap<Uuid, Vec<String>>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

type SnapshotQueueItem = (Uuid, u64, Option<egui::Rect>, egui::Context);
type SnapshotOutcome = (u64, std::result::Result<Vec<u8>, String>);

struct WebSnapshotActive {
    tab_id: Uuid,
    request_id: u64,
    ctx: egui::Context,
    orphaned: bool,
}

static WEB_SNAPSHOT_QUEUE: std::sync::LazyLock<std::sync::Mutex<VecDeque<SnapshotQueueItem>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(VecDeque::new()));
static WEB_SNAPSHOT_ACTIVE: std::sync::LazyLock<std::sync::Mutex<Option<WebSnapshotActive>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));
static WEB_SNAPSHOT_RESULTS: std::sync::LazyLock<
    std::sync::Mutex<HashMap<Uuid, Vec<SnapshotOutcome>>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

#[repr(C)]
struct WebSnapshotBlock {
    isa: *const c_void,
    flags: libc::c_int,
    reserved: libc::c_int,
    invoke: unsafe extern "C" fn(*mut BlockLiteral, *mut c_void, *mut c_void),
    descriptor: *const BlockDescriptor,
}

// SAFETY: `WebSnapshotBlock` holds immutable Objective-C `_NSConcreteGlobalBlock`
// metadata, static descriptor, and stateless function pointer.
unsafe impl Sync for WebSnapshotBlock {}

static WEB_SNAPSHOT_BLOCK: WebSnapshotBlock = WebSnapshotBlock {
    isa: &raw const _NSConcreteGlobalBlock,
    flags: 1 << 28,
    reserved: 0,
    invoke: web_snapshot_completion_invoke,
    descriptor: &BLOCK_DESCRIPTOR,
};

unsafe fn nsimage_to_png_bytes(image: *mut c_void) -> std::result::Result<Vec<u8>, String> {
    if image.is_null() {
        return Err(String::from("WKWebView snapshot returned nil image"));
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let tiff = msg_send_0(image, sel_registerName(c"TIFFRepresentation".as_ptr()));
    if tiff.is_null() {
        return Err(String::from("NSImage TIFFRepresentation returned nil"));
    }
    let cls_rep = objc_getClass(c"NSBitmapImageRep".as_ptr());
    if cls_rep.is_null() {
        return Err(String::from("NSBitmapImageRep unavailable"));
    }
    let rep = msg_send_1(
        cls_rep,
        sel_registerName(c"imageRepWithData:".as_ptr()),
        tiff,
    );
    if rep.is_null() {
        return Err(String::from(
            "NSBitmapImageRep imageRepWithData returned nil",
        ));
    }
    let cls_dict = objc_getClass(c"NSDictionary".as_ptr());
    let empty_dict = msg_send_0(cls_dict, sel_registerName(c"dictionary".as_ptr()));
    if empty_dict.is_null() {
        return Err(String::from("NSDictionary dictionary returned nil"));
    }
    let rep_fn: MsgSendUsizePtr = std::mem::transmute(objc_msgSend as *const ());
    // NSBitmapImageFileTypePNG = 4
    let png_data = rep_fn(
        rep,
        sel_registerName(c"representationUsingType:properties:".as_ptr()),
        4,
        empty_dict,
    );
    if png_data.is_null() {
        return Err(String::from("PNG representation returned nil"));
    }
    let bytes_fn: MsgSendPtr = std::mem::transmute(objc_msgSend as *const ());
    let len_fn: MsgSendUsize = std::mem::transmute(objc_msgSend as *const ());
    let ptr = bytes_fn(png_data, sel_registerName(c"bytes".as_ptr()));
    let len = len_fn(png_data, sel_registerName(c"length".as_ptr()));
    if ptr.is_null() || len == 0 || len > 64 * 1024 * 1024 {
        return Err(String::from("Empty or oversized PNG data"));
    }
    Ok(std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec())
}

unsafe extern "C" fn web_snapshot_completion_invoke(
    _block: *mut BlockLiteral,
    image: *mut c_void,
    error: *mut c_void,
) {
    let pool = objc_autoreleasePoolPush();
    let active = WEB_SNAPSHOT_ACTIVE
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(active) = active {
        if !active.orphaned {
            let result = if !error.is_null() {
                let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
                let desc = nsstring_to_string(msg_send_0(
                    error,
                    sel_registerName(c"localizedDescription".as_ptr()),
                ));
                Err(if desc.is_empty() {
                    String::from("WKWebView snapshot failed")
                } else {
                    desc
                })
            } else {
                nsimage_to_png_bytes(image)
            };
            if let Ok(mut guard) = WEB_SNAPSHOT_RESULTS.lock() {
                guard
                    .entry(active.tab_id)
                    .or_default()
                    .push((active.request_id, result));
            }
            active.ctx.request_repaint();
        }
    }
    objc_autoreleasePoolPop(pool);
    dispatch_next_web_snapshot_if_idle();
}

unsafe fn dispatch_next_web_snapshot_if_idle() {
    loop {
        let is_busy = WEB_SNAPSHOT_ACTIVE
            .lock()
            .is_ok_and(|guard| guard.is_some());
        if is_busy {
            return;
        }
        let next = WEB_SNAPSHOT_QUEUE
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front());
        let Some((tab_id, request_id, rect_opt, ctx)) = next else {
            return;
        };

        let webview_opt = WEBVIEW_SLOTS
            .try_with(|cell| {
                cell.try_borrow()
                    .ok()
                    .and_then(|map| map.get(&tab_id).map(|s| s.webview))
            })
            .ok()
            .flatten();
        let Some(wv) = webview_opt else {
            continue;
        };

        let bounds = msg_send_rect(wv, sel_registerName(c"bounds".as_ptr()));
        if bounds.size.width < 1.0 || bounds.size.height < 1.0 {
            if let Ok(mut guard) = WEB_SNAPSHOT_RESULTS.lock() {
                guard
                    .entry(tab_id)
                    .or_default()
                    .push((request_id, Err(String::from("WebView bounds empty"))));
            }
            ctx.request_repaint();
            continue;
        }

        let snap_rect = match rect_opt {
            Some(r) => {
                let x = f64::from(r.min.x)
                    .max(0.0)
                    .min((bounds.size.width - 1.0).max(0.0));
                let y = f64::from(r.min.y)
                    .max(0.0)
                    .min((bounds.size.height - 1.0).max(0.0));
                let avail_w = (bounds.size.width - x).max(1.0);
                let avail_h = (bounds.size.height - y).max(1.0);
                let w = f64::from(r.width()).clamp(1.0, avail_w);
                let h = f64::from(r.height()).clamp(1.0, avail_h);
                CGRect {
                    origin: CGPoint { x, y },
                    size: CGSize {
                        width: w,
                        height: h,
                    },
                }
            }
            None => bounds,
        };

        let cls_sc = objc_getClass(c"WKSnapshotConfiguration".as_ptr());
        let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
        let sel_take =
            sel_registerName(c"takeSnapshotWithConfiguration:completionHandler:".as_ptr());
        if cls_sc.is_null()
            || !responds(
                wv,
                sel_registerName(c"respondsToSelector:".as_ptr()),
                sel_take,
            )
        {
            if let Ok(mut guard) = WEB_SNAPSHOT_RESULTS.lock() {
                guard.entry(tab_id).or_default().push((
                    request_id,
                    Err(String::from("WKSnapshotConfiguration unavailable")),
                ));
            }
            ctx.request_repaint();
            continue;
        }

        let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
        let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
        let void2: MsgSendVoid2 = std::mem::transmute(objc_msgSend as *const ());
        let sc_alloc = msg_send_0(cls_sc, sel_registerName(c"alloc".as_ptr()));
        let sc = msg_send_0(sc_alloc, sel_registerName(c"init".as_ptr()));
        if sc.is_null() {
            if let Ok(mut guard) = WEB_SNAPSHOT_RESULTS.lock() {
                guard.entry(tab_id).or_default().push((
                    request_id,
                    Err(String::from("Failed to allocate WKSnapshotConfiguration")),
                ));
            }
            ctx.request_repaint();
            continue;
        }
        let set_rect: MsgSendSetRect = std::mem::transmute(objc_msgSend as *const ());
        set_rect(sc, sel_registerName(c"setRect:".as_ptr()), snap_rect);

        if let Ok(mut active) = WEB_SNAPSHOT_ACTIVE.lock() {
            *active = Some(WebSnapshotActive {
                tab_id,
                request_id,
                ctx: ctx.clone(),
                orphaned: false,
            });
        }
        void2(
            wv,
            sel_take,
            sc,
            (&raw const WEB_SNAPSHOT_BLOCK).cast_mut().cast(),
        );
        void0(sc, sel_registerName(c"release".as_ptr()));
        return;
    }
}

unsafe extern "C" fn visual_script_message_received(
    _self: *mut c_void,
    _sel: *mut c_void,
    _controller: *mut c_void,
    message: *mut c_void,
) {
    if message.is_null() {
        return;
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let is_kind: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
    let body = msg_send_0(message, sel_registerName(c"body".as_ptr()));
    let cls_str = objc_getClass(c"NSString".as_ptr());
    if body.is_null()
        || cls_str.is_null()
        || !is_kind(body, sel_registerName(c"isKindOfClass:".as_ptr()), cls_str)
    {
        return;
    }
    let webview = msg_send_0(message, sel_registerName(c"webView".as_ptr()));
    if webview.is_null() {
        return;
    }
    let json_str = nsstring_to_string(body);
    let target = WEBVIEW_SLOTS
        .try_with(|cell| {
            cell.try_borrow().ok().and_then(|map| {
                map.iter()
                    .find(|(_, s)| s.webview == webview)
                    .map(|(id, s)| (*id, s.ctx.clone()))
            })
        })
        .ok()
        .flatten();
    if let Some((tab_id, ctx)) = target {
        if let Ok(mut guard) = VISUAL_JS_MESSAGES.lock() {
            let queue = guard.entry(tab_id).or_default();
            if queue.len() >= MAX_VISUAL_MESSAGES_PER_TAB {
                queue.remove(0);
            }
            queue.push(json_str);
        }
        ctx.request_repaint();
    }
}

unsafe fn visual_script_handler() -> *mut c_void {
    let name = c"OperonVisualScriptHandler";
    let mut cls = objc_getClass(name.as_ptr());
    if cls.is_null() {
        let ns_obj = objc_getClass(c"NSObject".as_ptr());
        if ns_obj.is_null() {
            return std::ptr::null_mut();
        }
        cls = objc_allocateClassPair(ns_obj, name.as_ptr(), 0);
        if cls.is_null() {
            return std::ptr::null_mut();
        }
        class_addMethod(
            cls,
            sel_registerName(c"userContentController:didReceiveScriptMessage:".as_ptr()),
            visual_script_message_received as *const c_void,
            c"v@:@@".as_ptr(),
        );
        objc_registerClassPair(cls);
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let alloc = msg_send_0(cls, sel_registerName(c"alloc".as_ptr()));
    msg_send_0(alloc, sel_registerName(c"init".as_ptr()))
}

#[repr(C)]
struct WebFindBlock {
    isa: *const c_void,
    flags: libc::c_int,
    reserved: libc::c_int,
    invoke: unsafe extern "C" fn(*mut BlockLiteral, *mut c_void),
    descriptor: *const BlockDescriptor,
}

// SAFETY: `WebFindBlock` holds immutable Objective-C `_NSConcreteGlobalBlock`
// runtime metadata (`BLOCK_IS_GLOBAL`), a static descriptor, and a stateless
// function pointer, so sharing it across threads is safe.
unsafe impl Sync for WebFindBlock {}

static WEB_FIND_BLOCK: WebFindBlock = WebFindBlock {
    isa: &raw const _NSConcreteGlobalBlock,
    flags: 1 << 28,
    reserved: 0,
    invoke: web_find_completion_ptr_invoke,
    descriptor: &BLOCK_DESCRIPTOR,
};

unsafe extern "C" fn web_find_completion_ptr_invoke(
    _block: *mut BlockLiteral,
    result_obj: *mut c_void,
) {
    if !result_obj.is_null() {
        let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
        let sel_match = sel_registerName(c"matchFound".as_ptr());
        if responds(
            result_obj,
            sel_registerName(c"respondsToSelector:".as_ptr()),
            sel_match,
        ) {
            let match_fn: MsgSendBool = std::mem::transmute(objc_msgSend as *const ());
            let found = match_fn(result_obj, sel_match);
            if let Ok(mut guard) = WEB_FIND_STATE.lock() {
                if let Some((tab_id, _)) = *guard {
                    *guard = Some((tab_id, found));
                }
            }
        }
    }
    if let Ok(guard) = WEB_FIND_CTX.lock() {
        if let Some(ctx) = guard.as_ref() {
            ctx.request_repaint();
        }
    }
}

#[repr(C)]
struct DecisionBlockLiteral {
    isa: *const c_void,
    flags: libc::c_int,
    reserved: libc::c_int,
    invoke: unsafe extern "C" fn(*mut c_void, isize),
}

fn is_allowed_browser_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower == "about:blank"
        || lower.starts_with("about:blank#")
}

pub(crate) fn is_allowed_webview_navigation(
    abs_url: &str,
    current_url: &str,
    local_preview: bool,
) -> bool {
    let trimmed = abs_url.trim();
    if trimmed.is_empty() || !is_allowed_browser_url(trimmed) {
        return false;
    }
    let next_lower = trimmed.to_ascii_lowercase();
    let cur_lower = current_url.trim().to_ascii_lowercase();
    let next_is_http = next_lower.starts_with("http://") || next_lower.starts_with("https://");
    let cur_is_http = cur_lower.starts_with("http://") || cur_lower.starts_with("https://");
    if local_preview && next_is_http {
        return false;
    }
    if cur_is_http && next_lower.starts_with("file://") {
        return false;
    }
    true
}

unsafe extern "C" fn webview_decide_policy(
    _self: *mut c_void,
    _sel: *mut c_void,
    webview: *mut c_void,
    action: *mut c_void,
    decision_handler: *mut c_void,
) {
    let mut allowed = false;
    let (current_url, local_preview) = WEBVIEW_SLOTS
        .try_with(|cell| {
            cell.try_borrow().ok().and_then(|map| {
                map.values()
                    .find(|s| s.webview == webview)
                    .map(|s| (s.snapshot.current_url.clone(), s.local_preview))
            })
        })
        .ok()
        .flatten()
        .unwrap_or_default();
    if !action.is_null() {
        let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
        let request = msg_send_0(action, sel_registerName(c"request".as_ptr()));
        if !request.is_null() {
            let url = msg_send_0(request, sel_registerName(c"URL".as_ptr()));
            if !url.is_null() {
                let abs = nsstring_to_string(msg_send_0(
                    url,
                    sel_registerName(c"absoluteString".as_ptr()),
                ));
                allowed = is_allowed_webview_navigation(&abs, &current_url, local_preview);
            }
        }
    }
    if !decision_handler.is_null() {
        let invoke = (*decision_handler.cast::<DecisionBlockLiteral>()).invoke;
        // WKNavigationActionPolicyAllow = 1, WKNavigationActionPolicyCancel = 0
        invoke(decision_handler, if allowed { 1 } else { 0 });
    }
}

unsafe fn update_webview_slot_state(
    webview: *mut c_void,
    is_loading_override: Option<bool>,
    err: Option<String>,
) {
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let bool_fn: MsgSendBool = std::mem::transmute(objc_msgSend as *const ());
    let f64_fn: MsgSendF64Ret = std::mem::transmute(objc_msgSend as *const ());
    let url_obj = msg_send_0(webview, sel_registerName(c"URL".as_ptr()));
    let current_url = if url_obj.is_null() {
        String::new()
    } else {
        nsstring_to_string(msg_send_0(
            url_obj,
            sel_registerName(c"absoluteString".as_ptr()),
        ))
    };
    let title = nsstring_to_string(msg_send_0(webview, sel_registerName(c"title".as_ptr())));
    let can_go_back = bool_fn(webview, sel_registerName(c"canGoBack".as_ptr()));
    let can_go_forward = bool_fn(webview, sel_registerName(c"canGoForward".as_ptr()));
    let is_loading = is_loading_override
        .unwrap_or_else(|| bool_fn(webview, sel_registerName(c"isLoading".as_ptr())));
    let estimated_progress = f64_fn(webview, sel_registerName(c"estimatedProgress".as_ptr()));

    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(slot) = map.values_mut().find(|s| s.webview == webview) {
                if !current_url.is_empty() {
                    slot.snapshot.current_url = current_url;
                }
                if !title.is_empty() {
                    slot.snapshot.title = title;
                }
                slot.snapshot.can_go_back = can_go_back;
                slot.snapshot.can_go_forward = can_go_forward;
                slot.snapshot.is_loading = is_loading;
                slot.snapshot.estimated_progress = estimated_progress;
                if let Some(e) = err {
                    slot.snapshot.error = Some(e);
                } else if !is_loading {
                    slot.snapshot.error = None;
                }
                slot.ctx.request_repaint();
            }
        }
    });
}

unsafe extern "C" fn webview_did_start_navigation(
    _self: *mut c_void,
    _sel: *mut c_void,
    webview: *mut c_void,
    _nav: *mut c_void,
) {
    if !webview.is_null() {
        update_webview_slot_state(webview, Some(true), None);
    }
}

unsafe extern "C" fn webview_did_finish_navigation(
    _self: *mut c_void,
    _sel: *mut c_void,
    webview: *mut c_void,
    _nav: *mut c_void,
) {
    if !webview.is_null() {
        update_webview_slot_state(webview, Some(false), None);
    }
}

unsafe extern "C" fn webview_did_fail_navigation(
    _self: *mut c_void,
    _sel: *mut c_void,
    webview: *mut c_void,
    _nav: *mut c_void,
    error: *mut c_void,
) {
    if !webview.is_null() {
        let msg = if error.is_null() {
            "Navigation failed".to_owned()
        } else {
            let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
            nsstring_to_string(msg_send_0(
                error,
                sel_registerName(c"localizedDescription".as_ptr()),
            ))
        };
        update_webview_slot_state(webview, Some(false), Some(msg));
    }
}

unsafe extern "C" fn webview_create_new(
    _self: *mut c_void,
    _sel: *mut c_void,
    webview: *mut c_void,
    _config: *mut c_void,
    action: *mut c_void,
    _features: *mut c_void,
) -> *mut c_void {
    if !webview.is_null() && !action.is_null() {
        let (current_url, local_preview) = WEBVIEW_SLOTS
            .try_with(|cell| {
                cell.try_borrow().ok().and_then(|map| {
                    map.values()
                        .find(|s| s.webview == webview)
                        .map(|s| (s.snapshot.current_url.clone(), s.local_preview))
                })
            })
            .ok()
            .flatten()
            .unwrap_or_default();
        let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
        let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
        let request = msg_send_0(action, sel_registerName(c"request".as_ptr()));
        if !request.is_null() {
            let url = msg_send_0(request, sel_registerName(c"URL".as_ptr()));
            if !url.is_null() {
                let abs = nsstring_to_string(msg_send_0(
                    url,
                    sel_registerName(c"absoluteString".as_ptr()),
                ));
                if is_allowed_webview_navigation(&abs, &current_url, local_preview) {
                    msg_send_1(webview, sel_registerName(c"loadRequest:".as_ptr()), request);
                }
            }
        }
    }
    std::ptr::null_mut()
}

unsafe fn web_navigation_delegate() -> *mut c_void {
    let name = c"OperonWebNavigationDelegate";
    let mut cls = objc_getClass(name.as_ptr());
    if cls.is_null() {
        let ns_obj = objc_getClass(c"NSObject".as_ptr());
        if ns_obj.is_null() {
            return std::ptr::null_mut();
        }
        cls = objc_allocateClassPair(ns_obj, name.as_ptr(), 0);
        if cls.is_null() {
            return std::ptr::null_mut();
        }
        class_addMethod(
            cls,
            sel_registerName(c"webView:decidePolicyForNavigationAction:decisionHandler:".as_ptr()),
            webview_decide_policy as *const c_void,
            c"v@:@@@?".as_ptr(),
        );
        class_addMethod(
            cls,
            sel_registerName(c"webView:didStartProvisionalNavigation:".as_ptr()),
            webview_did_start_navigation as *const c_void,
            c"v@:@@".as_ptr(),
        );
        class_addMethod(
            cls,
            sel_registerName(c"webView:didFinishNavigation:".as_ptr()),
            webview_did_finish_navigation as *const c_void,
            c"v@:@@".as_ptr(),
        );
        class_addMethod(
            cls,
            sel_registerName(c"webView:didFailNavigation:withError:".as_ptr()),
            webview_did_fail_navigation as *const c_void,
            c"v@:@@@".as_ptr(),
        );
        class_addMethod(
            cls,
            sel_registerName(c"webView:didFailProvisionalNavigation:withError:".as_ptr()),
            webview_did_fail_navigation as *const c_void,
            c"v@:@@@".as_ptr(),
        );
        class_addMethod(
            cls,
            sel_registerName(
                c"webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:"
                    .as_ptr(),
            ),
            webview_create_new as *const c_void,
            c"@@:@@@@".as_ptr(),
        );
        objc_registerClassPair(cls);
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let alloc = msg_send_0(cls, sel_registerName(c"alloc".as_ptr()));
    msg_send_0(alloc, sel_registerName(c"init".as_ptr()))
}

unsafe fn ensure_webview_slot(tab_id: Uuid, ctx: &egui::Context) -> Option<()> {
    let exists = WEBVIEW_SLOTS
        .try_with(|cell| cell.borrow().contains_key(&tab_id))
        .ok()?;
    if exists {
        return Some(());
    }
    let (parent_win, _content_view) = find_parent_winit_window()?;
    libc::dlopen(
        c"/System/Library/Frameworks/WebKit.framework/WebKit".as_ptr(),
        libc::RTLD_LAZY,
    );
    let cls_cfg = objc_getClass(c"WKWebViewConfiguration".as_ptr());
    let cls_wv = objc_getClass(c"WKWebView".as_ptr());
    if cls_cfg.is_null() || cls_wv.is_null() {
        return None;
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let init_wv: MsgSendInitWithFrameConfig = std::mem::transmute(objc_msgSend as *const ());
    let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
    let set_mask: MsgSendSetUsize = std::mem::transmute(objc_msgSend as *const ());

    let cfg_alloc = msg_send_0(cls_cfg, sel_registerName(c"alloc".as_ptr()));
    let cfg = msg_send_0(cfg_alloc, sel_registerName(c"init".as_ptr()));
    if cfg.is_null() {
        return None;
    }
    let local_preview = LOCAL_PREVIEW_TABS
        .lock()
        .is_ok_and(|set| set.contains(&tab_id));
    if !local_preview {
        let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
        let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
        let void2: MsgSendVoid2 = std::mem::transmute(objc_msgSend as *const ());
        let sel_ucc = sel_registerName(c"userContentController".as_ptr());
        if responds(
            cfg,
            sel_registerName(c"respondsToSelector:".as_ptr()),
            sel_ucc,
        ) {
            let ucc = msg_send_0(cfg, sel_ucc);
            let sel_add = sel_registerName(c"addScriptMessageHandler:name:".as_ptr());
            if !ucc.is_null()
                && responds(
                    ucc,
                    sel_registerName(c"respondsToSelector:".as_ptr()),
                    sel_add,
                )
            {
                let handler = visual_script_handler();
                if !handler.is_null() {
                    void2(ucc, sel_add, handler, to_nsstring(VISUAL_HANDLER_NAME));
                    void0(handler, sel_registerName(c"release".as_ptr()));
                }
            }
        }
    } else {
        let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
        let set_bool: MsgSendSetBool = std::mem::transmute(objc_msgSend as *const ());
        let cls_ds = objc_getClass(c"WKWebsiteDataStore".as_ptr());
        if !cls_ds.is_null() {
            let ds = msg_send_0(cls_ds, sel_registerName(c"nonPersistentDataStore".as_ptr()));
            if !ds.is_null() {
                void1(cfg, sel_registerName(c"setWebsiteDataStore:".as_ptr()), ds);
            }
        }
        let sel_prefs = sel_registerName(c"defaultWebpagePreferences".as_ptr());
        let sel_set_js = sel_registerName(c"setAllowsContentJavaScript:".as_ptr());
        if responds(
            cfg,
            sel_registerName(c"respondsToSelector:".as_ptr()),
            sel_prefs,
        ) {
            let prefs = msg_send_0(cfg, sel_prefs);
            if !prefs.is_null()
                && responds(
                    prefs,
                    sel_registerName(c"respondsToSelector:".as_ptr()),
                    sel_set_js,
                )
            {
                set_bool(prefs, sel_set_js, false);
            }
        }
    }
    let initial_frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 640.0,
            height: 480.0,
        },
    };
    let overlay_window = create_overlay_window(initial_frame);
    let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
    if overlay_window.is_null() {
        void0(cfg, sel_registerName(c"release".as_ptr()));
        return None;
    }
    let wv_alloc = msg_send_0(cls_wv, sel_registerName(c"alloc".as_ptr()));
    let webview = init_wv(
        wv_alloc,
        sel_registerName(c"initWithFrame:configuration:".as_ptr()),
        initial_frame,
        cfg,
    );
    void0(cfg, sel_registerName(c"release".as_ptr()));
    if webview.is_null() {
        void0(overlay_window, sel_registerName(c"close".as_ptr()));
        void0(overlay_window, sel_registerName(c"release".as_ptr()));
        return None;
    }
    // NSViewWidthSizable (2) | NSViewHeightSizable (16) = 18
    set_mask(
        webview,
        sel_registerName(c"setAutoresizingMask:".as_ptr()),
        18,
    );
    let delegate = web_navigation_delegate();
    if !delegate.is_null() {
        void1(
            webview,
            sel_registerName(c"setNavigationDelegate:".as_ptr()),
            delegate,
        );
        void1(
            webview,
            sel_registerName(c"setUIDelegate:".as_ptr()),
            delegate,
        );
    }
    void1(
        overlay_window,
        sel_registerName(c"setContentView:".as_ptr()),
        webview,
    );
    let _ = parent_win;
    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            map.insert(
                tab_id,
                WebViewSlot {
                    overlay_window,
                    webview,
                    delegate,
                    ctx: ctx.clone(),
                    snapshot: WebViewSnapshot::default(),
                    visible: false,
                    find_open: false,
                    local_preview,
                    last_rect: None,
                },
            );
        }
    });
    Some(())
}

unsafe fn hide_webview_slot(
    slot: &mut WebViewSlot,
    parent_info: Option<(*mut c_void, *mut c_void)>,
) {
    if !slot.visible {
        return;
    }
    slot.visible = false;
    let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
    let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
    if let Some((parent_win, parent_content)) = parent_info {
        void1(
            parent_win,
            sel_registerName(c"removeChildWindow:".as_ptr()),
            slot.overlay_window,
        );
        void0(parent_win, sel_registerName(c"makeKeyWindow".as_ptr()));
        let make_first: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
        make_first(
            parent_win,
            sel_registerName(c"makeFirstResponder:".as_ptr()),
            parent_content,
        );
    }
    void1(
        slot.overlay_window,
        sel_registerName(c"orderOut:".as_ptr()),
        std::ptr::null_mut(),
    );
}

unsafe fn webview_sync_impl(
    tab_id: Uuid,
    ctx: &egui::Context,
    cmd: WebViewCommand<'_>,
) -> Option<WebViewSnapshot> {
    if let WebViewCommand::SyncViewport { visible: false, .. } = cmd {
        let parent_info = find_parent_winit_window();
        let mut snap = None;
        let _ = WEBVIEW_SLOTS.try_with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                if let Some(slot) = map.get_mut(&tab_id) {
                    hide_webview_slot(slot, parent_info);
                    snap = Some(slot.snapshot.clone());
                }
            }
        });
        return snap;
    }

    ensure_webview_slot(tab_id, ctx)?;
    let parent_info = find_parent_winit_window();
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_2: MsgSend2 = std::mem::transmute(objc_msgSend as *const ());
    let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
    let void2: MsgSendVoid2 = std::mem::transmute(objc_msgSend as *const ());
    let void3: MsgSendVoid3 = std::mem::transmute(objc_msgSend as *const ());
    let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());

    let mut out_snap = None;
    let mut should_dispatch_snapshot = false;
    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(slot) = map.get_mut(&tab_id) {
                let wv = slot.webview;
                match cmd {
                    WebViewCommand::SyncViewport { visible, rect } => {
                        if !visible || rect.width() < 32.0 || rect.height() < 32.0 {
                            hide_webview_slot(slot, parent_info);
                        } else if let Some((parent_win, parent_content)) = parent_info {
                            if !slot.visible || slot.last_rect != Some(rect) {
                                let screen_rect =
                                    egui_rect_to_screen(parent_win, parent_content, rect);
                                let set_frame: MsgSendSetFrameDisplay =
                                    std::mem::transmute(objc_msgSend as *const ());
                                set_frame(
                                    slot.overlay_window,
                                    sel_registerName(c"setFrame:display:".as_ptr()),
                                    screen_rect,
                                    true,
                                );
                                slot.last_rect = Some(rect);
                            }
                            if !slot.visible {
                                let add_child: MsgSendAddChildWindow =
                                    std::mem::transmute(objc_msgSend as *const ());
                                // NSWindowAbove = 1
                                add_child(
                                    parent_win,
                                    sel_registerName(c"addChildWindow:ordered:".as_ptr()),
                                    slot.overlay_window,
                                    1,
                                );
                                slot.visible = true;
                            }
                        }
                    }
                    WebViewCommand::LoadUrl(url) => {
                        if is_allowed_browser_url(url) {
                            let cls_url = objc_getClass(c"NSURL".as_ptr());
                            let cls_req = objc_getClass(c"NSURLRequest".as_ptr());
                            let ns_url = msg_send_1(
                                cls_url,
                                sel_registerName(c"URLWithString:".as_ptr()),
                                to_nsstring(url),
                            );
                            if !ns_url.is_null() && !cls_req.is_null() {
                                let req = msg_send_1(
                                    cls_req,
                                    sel_registerName(c"requestWithURL:".as_ptr()),
                                    ns_url,
                                );
                                if !req.is_null() {
                                    msg_send_1(wv, sel_registerName(c"loadRequest:".as_ptr()), req);
                                    slot.snapshot.is_loading = true;
                                    slot.snapshot.current_url = url.to_owned();
                                }
                            }
                        }
                    }
                    WebViewCommand::LoadFile(path) => {
                        let ns_url = nsurl_for_path(path);
                        if !ns_url.is_null() {
                            msg_send_2(
                                wv,
                                sel_registerName(c"loadFileURL:allowingReadAccessToURL:".as_ptr()),
                                ns_url,
                                ns_url,
                            );
                            slot.snapshot.is_loading = true;
                        }
                    }
                    WebViewCommand::LoadHtml { html, base_url } => {
                        let ns_base = match base_url {
                            Some(b) => {
                                let cls_url = objc_getClass(c"NSURL".as_ptr());
                                msg_send_1(
                                    cls_url,
                                    sel_registerName(c"URLWithString:".as_ptr()),
                                    to_nsstring(b),
                                )
                            }
                            None => std::ptr::null_mut(),
                        };
                        msg_send_2(
                            wv,
                            sel_registerName(c"loadHTMLString:baseURL:".as_ptr()),
                            to_nsstring(html),
                            ns_base,
                        );
                        slot.snapshot.is_loading = true;
                    }
                    WebViewCommand::GoBack => {
                        msg_send_0(wv, sel_registerName(c"goBack".as_ptr()));
                    }
                    WebViewCommand::GoForward => {
                        msg_send_0(wv, sel_registerName(c"goForward".as_ptr()));
                    }
                    WebViewCommand::Reload => {
                        msg_send_0(wv, sel_registerName(c"reload".as_ptr()));
                    }
                    WebViewCommand::StopLoading => {
                        void0(wv, sel_registerName(c"stopLoading".as_ptr()));
                        slot.snapshot.is_loading = false;
                    }
                    WebViewCommand::SetZoom(zoom) => {
                        let sel_zoom = sel_registerName(c"setPageZoom:".as_ptr());
                        if responds(
                            wv,
                            sel_registerName(c"respondsToSelector:".as_ptr()),
                            sel_zoom,
                        ) {
                            let set_f64: MsgSendSetF64 =
                                std::mem::transmute(objc_msgSend as *const ());
                            set_f64(wv, sel_zoom, zoom.clamp(0.25, 4.0));
                        }
                    }
                    WebViewCommand::Find { query, forward } => {
                        let sel_find = sel_registerName(
                            c"findString:withConfiguration:completionHandler:".as_ptr(),
                        );
                        let cls_fc = objc_getClass(c"WKFindConfiguration".as_ptr());
                        if !cls_fc.is_null()
                            && responds(
                                wv,
                                sel_registerName(c"respondsToSelector:".as_ptr()),
                                sel_find,
                            )
                        {
                            let fc_alloc = msg_send_0(cls_fc, sel_registerName(c"alloc".as_ptr()));
                            let fc = msg_send_0(fc_alloc, sel_registerName(c"init".as_ptr()));
                            if !fc.is_null() {
                                let set_bool: MsgSendSetBool =
                                    std::mem::transmute(objc_msgSend as *const ());
                                set_bool(fc, sel_registerName(c"setBackwards:".as_ptr()), !forward);
                                set_bool(fc, sel_registerName(c"setWraps:".as_ptr()), true);
                                if let Ok(mut guard) = WEB_FIND_STATE.lock() {
                                    *guard = Some((tab_id, false));
                                }
                                if let Ok(mut guard) = WEB_FIND_CTX.lock() {
                                    *guard = Some(ctx.clone());
                                }
                                void3(
                                    wv,
                                    sel_find,
                                    to_nsstring(query),
                                    fc,
                                    (&raw const WEB_FIND_BLOCK).cast_mut().cast(),
                                );
                                void0(fc, sel_registerName(c"release".as_ptr()));
                            }
                        }
                    }
                    WebViewCommand::ClearFind => {
                        let sel_eval =
                            sel_registerName(c"evaluateJavaScript:completionHandler:".as_ptr());
                        void2(
                            wv,
                            sel_eval,
                            to_nsstring("window.getSelection()?.removeAllRanges()"),
                            std::ptr::null_mut(),
                        );
                    }
                    WebViewCommand::SetFindOpen(open) => {
                        slot.find_open = open;
                    }
                    WebViewCommand::FocusHost => {
                        if let Some((parent_win, parent_content)) = parent_info {
                            let void1: MsgSendVoid1 =
                                std::mem::transmute(objc_msgSend as *const ());
                            void0(parent_win, sel_registerName(c"makeKeyWindow".as_ptr()));
                            void1(
                                parent_win,
                                sel_registerName(c"makeFirstResponder:".as_ptr()),
                                parent_content,
                            );
                        }
                    }
                    WebViewCommand::EvaluateJs(script) => {
                        let sel_eval =
                            sel_registerName(c"evaluateJavaScript:completionHandler:".as_ptr());
                        void2(wv, sel_eval, to_nsstring(script), std::ptr::null_mut());
                    }
                    WebViewCommand::CaptureSnapshot { request_id, rect } => {
                        if let Ok(mut queue) = WEB_SNAPSHOT_QUEUE.lock() {
                            if queue.len() < MAX_SNAPSHOT_QUEUE {
                                queue.push_back((tab_id, request_id, rect, ctx.clone()));
                            } else if let Ok(mut res) = WEB_SNAPSHOT_RESULTS.lock() {
                                res.entry(tab_id)
                                    .or_default()
                                    .push((request_id, Err(String::from("Snapshot queue full"))));
                            }
                        }
                        should_dispatch_snapshot = true;
                    }
                }
                if let Ok(guard) = WEB_FIND_STATE.lock() {
                    if let Some((tid, found)) = *guard {
                        if tid == tab_id {
                            slot.snapshot.find_matches =
                                Some((usize::from(found), usize::from(found)));
                        }
                    }
                }
                out_snap = Some(slot.snapshot.clone());
            }
        }
    });
    if should_dispatch_snapshot {
        dispatch_next_web_snapshot_if_idle();
    }
    out_snap
}

unsafe fn webview_poll_impl(tab_id: Uuid) -> Option<WebViewSnapshot> {
    let mut out = None;
    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(slot) = map.get_mut(&tab_id) {
                if let Ok(guard) = WEB_FIND_STATE.lock() {
                    if let Some((tid, found)) = *guard {
                        if tid == tab_id {
                            slot.snapshot.find_matches =
                                Some((usize::from(found), usize::from(found)));
                        }
                    }
                }
                let is_key: MsgSendBool = std::mem::transmute(objc_msgSend as *const ());
                slot.snapshot.has_keyboard = slot.visible
                    && is_key(
                        slot.overlay_window,
                        sel_registerName(c"isKeyWindow".as_ptr()),
                    );
                out = Some(slot.snapshot.clone());
            }
        }
    });
    dispatch_next_web_snapshot_if_idle();
    out
}

unsafe fn webview_hide_all_impl() {
    let parent_info = find_parent_winit_window();
    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            for slot in map.values_mut() {
                hide_webview_slot(slot, parent_info);
            }
        }
    });
}

unsafe fn webview_destroy_impl(tab_id: Uuid) {
    if let Ok(mut set) = LOCAL_PREVIEW_TABS.lock() {
        set.remove(&tab_id);
    }
    if let Ok(mut msgs) = VISUAL_JS_MESSAGES.lock() {
        msgs.remove(&tab_id);
    }
    if let Ok(mut queue) = WEB_SNAPSHOT_QUEUE.lock() {
        queue.retain(|(tid, _, _, _)| *tid != tab_id);
    }
    if let Ok(mut active) = WEB_SNAPSHOT_ACTIVE.lock() {
        if let Some(entry) = active.as_mut() {
            if entry.tab_id == tab_id {
                entry.orphaned = true;
            }
        }
    }
    if let Ok(mut results) = WEB_SNAPSHOT_RESULTS.lock() {
        results.remove(&tab_id);
    }
    let parent_info = find_parent_winit_window();
    let _ = WEBVIEW_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(mut slot) = map.remove(&tab_id) {
                hide_webview_slot(&mut slot, parent_info);
                let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
                let responds: MsgSendTest = std::mem::transmute(objc_msgSend as *const ());
                let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
                let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
                let sel_release = sel_registerName(c"release".as_ptr());
                let sel_cfg = sel_registerName(c"configuration".as_ptr());
                if responds(
                    slot.webview,
                    sel_registerName(c"respondsToSelector:".as_ptr()),
                    sel_cfg,
                ) {
                    let cfg = msg_send_0(slot.webview, sel_cfg);
                    let sel_ucc = sel_registerName(c"userContentController".as_ptr());
                    if !cfg.is_null()
                        && responds(
                            cfg,
                            sel_registerName(c"respondsToSelector:".as_ptr()),
                            sel_ucc,
                        )
                    {
                        let ucc = msg_send_0(cfg, sel_ucc);
                        let sel_rm =
                            sel_registerName(c"removeScriptMessageHandlerForName:".as_ptr());
                        if !ucc.is_null()
                            && responds(
                                ucc,
                                sel_registerName(c"respondsToSelector:".as_ptr()),
                                sel_rm,
                            )
                        {
                            void1(ucc, sel_rm, to_nsstring(VISUAL_HANDLER_NAME));
                        }
                    }
                }
                void1(
                    slot.webview,
                    sel_registerName(c"setNavigationDelegate:".as_ptr()),
                    std::ptr::null_mut(),
                );
                void1(
                    slot.webview,
                    sel_registerName(c"setUIDelegate:".as_ptr()),
                    std::ptr::null_mut(),
                );
                void0(slot.webview, sel_registerName(c"stopLoading".as_ptr()));
                void1(
                    slot.overlay_window,
                    sel_registerName(c"setContentView:".as_ptr()),
                    std::ptr::null_mut(),
                );
                void0(slot.overlay_window, sel_registerName(c"close".as_ptr()));
                void0(slot.overlay_window, sel_release);
                void0(slot.webview, sel_release);
                if !slot.delegate.is_null() {
                    void0(slot.delegate, sel_release);
                }
            }
        }
    });
}

static CM_TIME_GET_SECONDS: std::sync::OnceLock<Option<unsafe extern "C" fn(CMTime) -> f64>> =
    std::sync::OnceLock::new();

unsafe fn cmtime_to_seconds(time: CMTime) -> Option<f64> {
    let f = *CM_TIME_GET_SECONDS.get_or_init(|| {
        let handle = libc::dlopen(
            c"/System/Library/Frameworks/CoreMedia.framework/CoreMedia".as_ptr(),
            libc::RTLD_LAZY,
        );
        if handle.is_null() {
            return None;
        }
        load_sym(handle, c"CMTimeGetSeconds")
    });
    let f = f?;
    let secs = f(time);
    (secs.is_finite() && secs >= 0.0).then_some(secs)
}

unsafe fn media_probe_impl(path: &Path) -> Result<MediaMetadata> {
    libc::dlopen(
        c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation".as_ptr(),
        libc::RTLD_LAZY,
    );
    let cls_asset = objc_getClass(c"AVURLAsset".as_ptr());
    if cls_asset.is_null() {
        bail!("AVFoundation AVURLAsset unavailable");
    }
    let url = nsurl_for_path(path);
    if url.is_null() {
        bail!("Invalid media URL");
    }
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_2: MsgSend2 = std::mem::transmute(objc_msgSend as *const ());
    let bool_fn: MsgSendBool = std::mem::transmute(objc_msgSend as *const ());
    let count_fn: MsgSendUsize = std::mem::transmute(objc_msgSend as *const ());
    let object_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let asset = msg_send_2(
        cls_asset,
        sel_registerName(c"URLAssetWithURL:options:".as_ptr()),
        url,
        std::ptr::null_mut(),
    );
    if asset.is_null() {
        bail!("Could not create AVURLAsset");
    }
    let is_playable = bool_fn(asset, sel_registerName(c"isPlayable".as_ptr()));
    let duration = msg_send_cmtime(asset, sel_registerName(c"duration".as_ptr()));
    let duration_seconds = cmtime_to_seconds(duration);
    let video_tracks = msg_send_1(
        asset,
        sel_registerName(c"tracksWithMediaType:".as_ptr()),
        to_nsstring("vide"),
    );
    let audio_tracks = msg_send_1(
        asset,
        sel_registerName(c"tracksWithMediaType:".as_ptr()),
        to_nsstring("soun"),
    );
    let sel_count = sel_registerName(c"count".as_ptr());
    let video_count = if video_tracks.is_null() {
        0
    } else {
        count_fn(video_tracks, sel_count)
    };
    let audio_count = if audio_tracks.is_null() {
        0
    } else {
        count_fn(audio_tracks, sel_count)
    };
    let natural_size = if video_count > 0 {
        let track = object_at(
            video_tracks,
            sel_registerName(c"objectAtIndex:".as_ptr()),
            0,
        );
        if track.is_null() {
            None
        } else {
            let size_fn: MsgSendSize = std::mem::transmute(objc_msgSend as *const ());
            let sz = size_fn(track, sel_registerName(c"naturalSize".as_ptr()));
            if sz.width > 0.0 && sz.height > 0.0 {
                Some((sz.width.round() as u32, sz.height.round() as u32))
            } else {
                None
            }
        }
    } else {
        None
    };
    Ok(MediaMetadata {
        duration_seconds,
        has_video: video_count > 0,
        has_audio: audio_count > 0,
        is_playable,
        natural_size,
    })
}

struct MediaPlayerSlot {
    path: PathBuf,
    player: *mut c_void,
    overlay_window: Option<*mut c_void>,
    visible: bool,
    last_rect: Option<egui::Rect>,
}

std::thread_local! {
    static MEDIA_SLOTS: std::cell::RefCell<HashMap<Uuid, MediaPlayerSlot>> =
        std::cell::RefCell::new(HashMap::new());
}

unsafe fn hide_media_overlay(
    slot: &mut MediaPlayerSlot,
    parent_info: Option<(*mut c_void, *mut c_void)>,
) {
    if !slot.visible {
        return;
    }
    slot.visible = false;
    if let Some(win) = slot.overlay_window {
        let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
        if let Some((parent_win, _)) = parent_info {
            void1(
                parent_win,
                sel_registerName(c"removeChildWindow:".as_ptr()),
                win,
            );
        }
        void1(
            win,
            sel_registerName(c"orderOut:".as_ptr()),
            std::ptr::null_mut(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn media_sync_impl(
    tab_id: Uuid,
    path: &Path,
    play: Option<bool>,
    seek_seconds: Option<f64>,
    volume: Option<f32>,
    video_rect: Option<egui::Rect>,
    visible: bool,
) -> Option<MediaPlaybackSnapshot> {
    libc::dlopen(
        c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation".as_ptr(),
        libc::RTLD_LAZY,
    );
    libc::dlopen(
        c"/System/Library/Frameworks/AVKit.framework/AVKit".as_ptr(),
        libc::RTLD_LAZY,
    );
    let parent_info = find_parent_winit_window();
    let cls_player = objc_getClass(c"AVPlayer".as_ptr());
    if cls_player.is_null() {
        return None;
    }
    let msg_send_0: MsgSend0 = std::mem::transmute(objc_msgSend as *const ());
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
    let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
    let f32_ret: MsgSendF32Ret = std::mem::transmute(objc_msgSend as *const ());
    let set_f32: MsgSendSetF32 = std::mem::transmute(objc_msgSend as *const ());

    let needs_create = MEDIA_SLOTS
        .try_with(|cell| cell.borrow().get(&tab_id).is_none_or(|s| s.path != path))
        .ok()?;
    if needs_create {
        media_stop_impl(tab_id);
        let url = nsurl_for_path(path);
        if url.is_null() {
            return None;
        }
        let player = msg_send_1(
            cls_player,
            sel_registerName(c"playerWithURL:".as_ptr()),
            url,
        );
        if player.is_null() {
            return None;
        }
        msg_send_0(player, sel_registerName(c"retain".as_ptr()));
        let overlay_window = if video_rect.is_some() && parent_info.is_some() {
            let cls_pv = objc_getClass(c"AVPlayerView".as_ptr());
            if !cls_pv.is_null() {
                let frame = CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: 320.0,
                        height: 180.0,
                    },
                };
                let win = create_overlay_window(frame);
                if !win.is_null() {
                    let pv_alloc = msg_send_0(cls_pv, sel_registerName(c"alloc".as_ptr()));
                    let init_pv: MsgSendInitWithFrame =
                        std::mem::transmute(objc_msgSend as *const ());
                    let pv = init_pv(
                        pv_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        frame,
                    );
                    if !pv.is_null() {
                        void1(pv, sel_registerName(c"setPlayer:".as_ptr()), player);
                        let set_ctrl: MsgSendSetIsize =
                            std::mem::transmute(objc_msgSend as *const ());
                        // AVPlayerViewControlsStyleInline = 1
                        set_ctrl(pv, sel_registerName(c"setControlsStyle:".as_ptr()), 1);
                        let set_mask: MsgSendSetUsize =
                            std::mem::transmute(objc_msgSend as *const ());
                        set_mask(pv, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                        void1(win, sel_registerName(c"setContentView:".as_ptr()), pv);
                        void0(pv, sel_registerName(c"release".as_ptr()));
                        Some(win)
                    } else {
                        void0(win, sel_registerName(c"close".as_ptr()));
                        void0(win, sel_registerName(c"release".as_ptr()));
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let _ = MEDIA_SLOTS.try_with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                map.insert(
                    tab_id,
                    MediaPlayerSlot {
                        path: path.to_path_buf(),
                        player,
                        overlay_window,
                        visible: false,
                        last_rect: None,
                    },
                );
            }
        });
    }

    let mut out = None;
    let _ = MEDIA_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(slot) = map.get_mut(&tab_id) {
                if let Some(should_play) = play {
                    if should_play {
                        void0(slot.player, sel_registerName(c"play".as_ptr()));
                    } else {
                        void0(slot.player, sel_registerName(c"pause".as_ptr()));
                    }
                }
                if let Some(vol) = volume {
                    set_f32(
                        slot.player,
                        sel_registerName(c"setVolume:".as_ptr()),
                        vol.clamp(0.0, 1.0),
                    );
                }
                if let Some(sec) = seek_seconds {
                    let target = CMTime {
                        value: (sec.max(0.0) * 600.0).round() as i64,
                        timescale: 600,
                        flags: 1,
                        epoch: 0,
                    };
                    let seek_fn: MsgSendCMTime1 = std::mem::transmute(objc_msgSend as *const ());
                    seek_fn(
                        slot.player,
                        sel_registerName(c"seekToTime:".as_ptr()),
                        target,
                    );
                }
                match (visible, video_rect, slot.overlay_window, parent_info) {
                    (true, Some(rect), Some(win), Some((parent_win, parent_content)))
                        if rect.width() >= 32.0 && rect.height() >= 32.0 =>
                    {
                        if !slot.visible || slot.last_rect != Some(rect) {
                            let screen_rect = egui_rect_to_screen(parent_win, parent_content, rect);
                            let set_frame: MsgSendSetFrameDisplay =
                                std::mem::transmute(objc_msgSend as *const ());
                            set_frame(
                                win,
                                sel_registerName(c"setFrame:display:".as_ptr()),
                                screen_rect,
                                true,
                            );
                            slot.last_rect = Some(rect);
                        }
                        if !slot.visible {
                            let add_child: MsgSendAddChildWindow =
                                std::mem::transmute(objc_msgSend as *const ());
                            add_child(
                                parent_win,
                                sel_registerName(c"addChildWindow:ordered:".as_ptr()),
                                win,
                                1,
                            );
                            slot.visible = true;
                        }
                    }
                    _ => hide_media_overlay(slot, parent_info),
                }
                let rate = f32_ret(slot.player, sel_registerName(c"rate".as_ptr()));
                let cur_vol = f32_ret(slot.player, sel_registerName(c"volume".as_ptr()));
                let cur_time =
                    msg_send_cmtime(slot.player, sel_registerName(c"currentTime".as_ptr()));
                let current_seconds = cmtime_to_seconds(cur_time).unwrap_or(0.0);
                let item = msg_send_0(slot.player, sel_registerName(c"currentItem".as_ptr()));
                let duration_seconds = if item.is_null() {
                    None
                } else {
                    cmtime_to_seconds(msg_send_cmtime(
                        item,
                        sel_registerName(c"duration".as_ptr()),
                    ))
                };
                out = Some(MediaPlaybackSnapshot {
                    is_playing: rate > 0.0,
                    current_seconds,
                    duration_seconds,
                    volume: cur_vol,
                });
            }
        }
    });
    out
}

unsafe fn media_stop_impl(tab_id: Uuid) {
    let parent_info = find_parent_winit_window();
    let _ = MEDIA_SLOTS.try_with(|cell| {
        if let Ok(mut map) = cell.try_borrow_mut() {
            if let Some(mut slot) = map.remove(&tab_id) {
                let void0: MsgSendVoid = std::mem::transmute(objc_msgSend as *const ());
                let void1: MsgSendVoid1 = std::mem::transmute(objc_msgSend as *const ());
                let sel_release = sel_registerName(c"release".as_ptr());
                void0(slot.player, sel_registerName(c"pause".as_ptr()));
                void1(
                    slot.player,
                    sel_registerName(c"replaceCurrentItemWithPlayerItem:".as_ptr()),
                    std::ptr::null_mut(),
                );
                hide_media_overlay(&mut slot, parent_info);
                if let Some(win) = slot.overlay_window {
                    void1(
                        win,
                        sel_registerName(c"setContentView:".as_ptr()),
                        std::ptr::null_mut(),
                    );
                    void0(win, sel_registerName(c"close".as_ptr()));
                    void0(win, sel_release);
                }
                void0(slot.player, sel_release);
            }
        }
    });
}

const MAX_AX_DEPTH: usize = 32;
const MAX_AX_NODES: usize = 1024;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_AX_VALUE_TYPE_CG_POINT: u32 = 1;
const K_AX_VALUE_TYPE_CG_SIZE: u32 = 2;

struct ApplicationServicesFns {
    ax_is_process_trusted: unsafe extern "C" fn() -> bool,
    ax_ui_element_create_application: unsafe extern "C" fn(libc::pid_t) -> *mut c_void,
    ax_ui_element_copy_attribute_value:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32,
    ax_ui_element_set_messaging_timeout: unsafe extern "C" fn(*mut c_void, f32) -> i32,
    ax_value_get_value: unsafe extern "C" fn(*mut c_void, u32, *mut c_void) -> bool,
    ax_ui_element_get_type_id: unsafe extern "C" fn() -> usize,
    ax_value_get_type_id: unsafe extern "C" fn() -> usize,
    cf_release: unsafe extern "C" fn(*mut c_void),
    cf_get_type_id: unsafe extern "C" fn(*mut c_void) -> usize,
    cf_array_get_type_id: unsafe extern "C" fn() -> usize,
    cf_array_get_count: unsafe extern "C" fn(*mut c_void) -> isize,
    cf_array_get_value_at_index: unsafe extern "C" fn(*mut c_void, isize) -> *mut c_void,
    cf_string_get_type_id: unsafe extern "C" fn() -> usize,
    cf_string_create_with_cstring:
        unsafe extern "C" fn(*mut c_void, *const c_char, u32) -> *mut c_void,
    cf_string_get_cstring: unsafe extern "C" fn(*mut c_void, *mut c_char, isize, u32) -> bool,
}

static APPLICATION_SERVICES_FNS: std::sync::OnceLock<Option<ApplicationServicesFns>> =
    std::sync::OnceLock::new();

unsafe fn application_services() -> Option<&'static ApplicationServicesFns> {
    APPLICATION_SERVICES_FNS
        .get_or_init(|| {
            let ax_handle = libc::dlopen(
                c"/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"
                    .as_ptr(),
                libc::RTLD_LAZY,
            );
            let cf_handle = libc::dlopen(
                c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation".as_ptr(),
                libc::RTLD_LAZY,
            );
            if ax_handle.is_null() || cf_handle.is_null() {
                return None;
            }
            Some(ApplicationServicesFns {
                ax_is_process_trusted: load_sym(ax_handle, c"AXIsProcessTrusted")?,
                ax_ui_element_create_application: load_sym(
                    ax_handle,
                    c"AXUIElementCreateApplication",
                )?,
                ax_ui_element_copy_attribute_value: load_sym(
                    ax_handle,
                    c"AXUIElementCopyAttributeValue",
                )?,
                ax_ui_element_set_messaging_timeout: load_sym(
                    ax_handle,
                    c"AXUIElementSetMessagingTimeout",
                )?,
                ax_value_get_value: load_sym(ax_handle, c"AXValueGetValue")?,
                ax_ui_element_get_type_id: load_sym(ax_handle, c"AXUIElementGetTypeID")?,
                ax_value_get_type_id: load_sym(ax_handle, c"AXValueGetTypeID")?,
                cf_release: load_sym(cf_handle, c"CFRelease")?,
                cf_get_type_id: load_sym(cf_handle, c"CFGetTypeID")?,
                cf_array_get_type_id: load_sym(cf_handle, c"CFArrayGetTypeID")?,
                cf_array_get_count: load_sym(cf_handle, c"CFArrayGetCount")?,
                cf_array_get_value_at_index: load_sym(cf_handle, c"CFArrayGetValueAtIndex")?,
                cf_string_get_type_id: load_sym(cf_handle, c"CFStringGetTypeID")?,
                cf_string_create_with_cstring: load_sym(cf_handle, c"CFStringCreateWithCString")?,
                cf_string_get_cstring: load_sym(cf_handle, c"CFStringGetCString")?,
            })
        })
        .as_ref()
}

unsafe fn cf_release(fns: &ApplicationServicesFns, obj: *mut c_void) {
    if !obj.is_null() {
        (fns.cf_release)(obj);
    }
}

unsafe fn ax_copy_attribute(
    fns: &ApplicationServicesFns,
    elem: *mut c_void,
    attr: &CStr,
) -> *mut c_void {
    if elem.is_null() {
        return std::ptr::null_mut();
    }
    let key = (fns.cf_string_create_with_cstring)(
        std::ptr::null_mut(),
        attr.as_ptr(),
        K_CF_STRING_ENCODING_UTF8,
    );
    if key.is_null() {
        return std::ptr::null_mut();
    }
    let mut out: *mut c_void = std::ptr::null_mut();
    let err = (fns.ax_ui_element_copy_attribute_value)(elem, key, &mut out);
    cf_release(fns, key);
    if err != 0 {
        cf_release(fns, out);
        return std::ptr::null_mut();
    }
    out
}

unsafe fn ax_copy_string(
    fns: &ApplicationServicesFns,
    elem: *mut c_void,
    attr: &CStr,
) -> Option<String> {
    let val = ax_copy_attribute(fns, elem, attr);
    if val.is_null() {
        return None;
    }
    let result = if (fns.cf_get_type_id)(val) == (fns.cf_string_get_type_id)() {
        let mut buf = [0u8; 2048];
        if (fns.cf_string_get_cstring)(
            val,
            buf.as_mut_ptr().cast(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        ) {
            let s = CStr::from_ptr(buf.as_ptr().cast())
                .to_string_lossy()
                .into_owned();
            (!s.is_empty()).then_some(s)
        } else {
            let s = nsstring_to_string(val);
            (!s.is_empty()).then_some(s)
        }
    } else {
        None
    };
    cf_release(fns, val);
    result
}

unsafe fn ax_copy_frame(fns: &ApplicationServicesFns, elem: *mut c_void) -> Option<[f32; 4]> {
    let pos_val = ax_copy_attribute(fns, elem, c"AXPosition");
    if pos_val.is_null() {
        return None;
    }
    let mut pt = CGPoint::default();
    let pos_ok = (fns.cf_get_type_id)(pos_val) == (fns.ax_value_get_type_id)()
        && (fns.ax_value_get_value)(pos_val, K_AX_VALUE_TYPE_CG_POINT, (&raw mut pt).cast());
    cf_release(fns, pos_val);
    if !pos_ok {
        return None;
    }

    let size_val = ax_copy_attribute(fns, elem, c"AXSize");
    if size_val.is_null() {
        return None;
    }
    let mut sz = CGSize::default();
    let size_ok = (fns.cf_get_type_id)(size_val) == (fns.ax_value_get_type_id)()
        && (fns.ax_value_get_value)(size_val, K_AX_VALUE_TYPE_CG_SIZE, (&raw mut sz).cast());
    cf_release(fns, size_val);
    if !size_ok {
        return None;
    }

    Some([
        pt.x as f32,
        pt.y as f32,
        (sz.width.max(0.0)) as f32,
        (sz.height.max(0.0)) as f32,
    ])
}

unsafe fn find_simulator_pid() -> Option<libc::pid_t> {
    let msg_send_1: MsgSend1 = std::mem::transmute(objc_msgSend as *const ());
    let count_fn: MsgSendUsize = std::mem::transmute(objc_msgSend as *const ());
    let object_at: MsgSendIndex = std::mem::transmute(objc_msgSend as *const ());
    let pid_fn: MsgSendPidRet = std::mem::transmute(objc_msgSend as *const ());
    let cls_running = objc_getClass(c"NSRunningApplication".as_ptr());
    if cls_running.is_null() {
        return None;
    }
    let apps = msg_send_1(
        cls_running,
        sel_registerName(c"runningApplicationsWithBundleIdentifier:".as_ptr()),
        to_nsstring("com.apple.iphonesimulator"),
    );
    if apps.is_null() {
        return None;
    }
    let total = count_fn(apps, sel_registerName(c"count".as_ptr()));
    if total == 0 {
        return None;
    }
    let app = object_at(apps, sel_registerName(c"objectAtIndex:".as_ptr()), 0);
    if app.is_null() {
        return None;
    }
    let pid = pid_fn(app, sel_registerName(c"processIdentifier".as_ptr()));
    (pid > 0).then_some(pid)
}

unsafe fn ax_find_content_bounds(
    fns: &ApplicationServicesFns,
    window_elem: *mut c_void,
    win_frame: [f32; 4],
) -> [f32; 4] {
    let children_val = ax_copy_attribute(fns, window_elem, c"AXChildren");
    let mut best: Option<[f32; 4]> = None;
    if !children_val.is_null() {
        if (fns.cf_get_type_id)(children_val) == (fns.cf_array_get_type_id)() {
            let count = (fns.cf_array_get_count)(children_val).max(0);
            for i in 0..count.min(32) {
                let child = (fns.cf_array_get_value_at_index)(children_val, i);
                if child.is_null()
                    || (fns.cf_get_type_id)(child) != (fns.ax_ui_element_get_type_id)()
                {
                    continue;
                }
                let role = ax_copy_string(fns, child, c"AXRole").unwrap_or_default();
                if matches!(role.as_str(), "AXGroup" | "AXScrollArea" | "AXApplication") {
                    if let Some(f) = ax_copy_frame(fns, child) {
                        let fits_content = f[2] >= win_frame[2] * 0.45
                            && f[3] >= win_frame[3] * 0.45
                            && f[1] >= win_frame[1] + 8.0;
                        if fits_content {
                            best = Some(f);
                            break;
                        }
                    }
                }
            }
        }
        cf_release(fns, children_val);
    }
    if let Some(b) = best {
        return b;
    }
    if win_frame[3] > 60.0 {
        let inset = 28.0_f32.min(win_frame[3] * 0.1);
        [
            win_frame[0],
            win_frame[1] + inset,
            win_frame[2],
            (win_frame[3] - inset).max(1.0),
        ]
    } else {
        win_frame
    }
}

unsafe fn ax_walk_node(
    fns: &ApplicationServicesFns,
    elem: *mut c_void,
    depth: usize,
    node_count: &mut usize,
) -> Option<AxNodeRaw> {
    if elem.is_null() || depth >= MAX_AX_DEPTH || *node_count >= MAX_AX_NODES {
        return None;
    }
    *node_count += 1;

    let role = ax_copy_string(fns, elem, c"AXRole").unwrap_or_else(|| String::from("AXElement"));
    let title = ax_copy_string(fns, elem, c"AXTitle")
        .or_else(|| ax_copy_string(fns, elem, c"AXDescription"));
    let identifier = ax_copy_string(fns, elem, c"AXIdentifier");
    let value = ax_copy_string(fns, elem, c"AXValue");
    let frame = ax_copy_frame(fns, elem).unwrap_or([0.0, 0.0, 0.0, 0.0]);

    let mut children = Vec::new();
    if depth + 1 < MAX_AX_DEPTH && *node_count < MAX_AX_NODES {
        let children_val = ax_copy_attribute(fns, elem, c"AXChildren");
        if !children_val.is_null() {
            if (fns.cf_get_type_id)(children_val) == (fns.cf_array_get_type_id)() {
                let count = (fns.cf_array_get_count)(children_val).max(0);
                for i in 0..count {
                    if *node_count >= MAX_AX_NODES {
                        break;
                    }
                    let child = (fns.cf_array_get_value_at_index)(children_val, i);
                    if child.is_null()
                        || (fns.cf_get_type_id)(child) != (fns.ax_ui_element_get_type_id)()
                    {
                        continue;
                    }
                    if let Some(parsed) = ax_walk_node(fns, child, depth + 1, node_count) {
                        children.push(parsed);
                    }
                }
            }
            cf_release(fns, children_val);
        }
    }

    Some(AxNodeRaw {
        role,
        title,
        identifier,
        value,
        frame,
        children,
    })
}

unsafe fn ios_simulator_ax_tree_impl(device_name: &str) -> Result<AxTreeResult> {
    let fns = application_services()
        .ok_or_else(|| anyhow!("ApplicationServices framework unavailable"))?;
    if !(fns.ax_is_process_trusted)() {
        return Ok(AxTreeResult {
            trusted: false,
            content_bounds: None,
            nodes: Vec::new(),
        });
    }
    let Some(pid) = find_simulator_pid() else {
        return Ok(AxTreeResult {
            trusted: true,
            content_bounds: None,
            nodes: Vec::new(),
        });
    };
    let app_elem = (fns.ax_ui_element_create_application)(pid);
    if app_elem.is_null() {
        bail!("AXUIElementCreateApplication returned null");
    }
    (fns.ax_ui_element_set_messaging_timeout)(app_elem, 1.0);

    let mut matched_win: *mut c_void = std::ptr::null_mut();
    let mut matched_owns_ref = false;
    let windows_val = ax_copy_attribute(fns, app_elem, c"AXWindows");
    if !windows_val.is_null() && (fns.cf_get_type_id)(windows_val) == (fns.cf_array_get_type_id)() {
        let count = (fns.cf_array_get_count)(windows_val).max(0);
        let needle = device_name.trim().to_ascii_lowercase();
        let mut first_win: *mut c_void = std::ptr::null_mut();
        for i in 0..count {
            let win = (fns.cf_array_get_value_at_index)(windows_val, i);
            if win.is_null() || (fns.cf_get_type_id)(win) != (fns.ax_ui_element_get_type_id)() {
                continue;
            }
            if first_win.is_null() {
                first_win = win;
            }
            if !needle.is_empty() {
                if let Some(title) = ax_copy_string(fns, win, c"AXTitle") {
                    if title.to_ascii_lowercase().contains(&needle) {
                        matched_win = win;
                        break;
                    }
                }
            }
        }
        if matched_win.is_null() {
            let focused = ax_copy_attribute(fns, app_elem, c"AXFocusedWindow");
            if !focused.is_null()
                && (fns.cf_get_type_id)(focused) == (fns.ax_ui_element_get_type_id)()
            {
                matched_win = focused;
                matched_owns_ref = true;
            } else {
                cf_release(fns, focused);
                matched_win = first_win;
            }
        }
    }

    let result = if !matched_win.is_null() {
        let win_frame = ax_copy_frame(fns, matched_win).unwrap_or([0.0, 0.0, 400.0, 800.0]);
        let content_bounds = ax_find_content_bounds(fns, matched_win, win_frame);
        let mut node_count = 0usize;
        let nodes = ax_walk_node(fns, matched_win, 0, &mut node_count)
            .map(|root| root.children)
            .unwrap_or_default();
        Ok(AxTreeResult {
            trusted: true,
            content_bounds: Some(content_bounds),
            nodes,
        })
    } else {
        Ok(AxTreeResult {
            trusted: true,
            content_bounds: None,
            nodes: Vec::new(),
        })
    };

    if matched_owns_ref {
        cf_release(fns, matched_win);
    }
    cf_release(fns, windows_val);
    cf_release(fns, app_elem);
    result
}

unsafe fn media_stop_all_impl() {
    let ids: Vec<Uuid> = MEDIA_SLOTS
        .try_with(|cell| cell.borrow().keys().copied().collect())
        .unwrap_or_default();
    for id in ids {
        media_stop_impl(id);
    }
}

unsafe fn dispatch_viewer_native_impl(action: ViewerNativeAction<'_>) -> Result<bool> {
    match action {
        ViewerNativeAction::PdfInspect { path, out } => {
            *out = Some(pdf_inspect_impl(path));
        }
        ViewerNativeAction::PdfRenderPage {
            path,
            page_index,
            scale,
            out,
        } => {
            *out = Some(pdf_render_page_impl(path, page_index, scale));
        }
        ViewerNativeAction::PdfExtractText {
            path,
            page_index,
            out,
        } => {
            *out = Some(pdf_extract_text_impl(path, page_index));
        }
        ViewerNativeAction::PdfSearch { path, query, out } => {
            *out = Some(pdf_search_impl(path, query));
        }
        ViewerNativeAction::IosSimulatorAxTree { device_name, out } => {
            *out = Some(ios_simulator_ax_tree_impl(device_name));
        }
        ViewerNativeAction::WebViewSync {
            tab_id,
            ctx,
            cmd,
            out,
        } => {
            *out = webview_sync_impl(tab_id, ctx, cmd);
        }
        ViewerNativeAction::WebViewPoll { tab_id, out } => {
            *out = webview_poll_impl(tab_id);
        }
        ViewerNativeAction::WebViewHideAll => {
            webview_hide_all_impl();
        }
        ViewerNativeAction::WebViewDestroy { tab_id } => {
            webview_destroy_impl(tab_id);
        }
        ViewerNativeAction::MediaProbe { path, out } => {
            *out = Some(media_probe_impl(path));
        }
        ViewerNativeAction::MediaSync {
            tab_id,
            path,
            play,
            seek_seconds,
            volume,
            video_rect,
            visible,
            out,
        } => {
            *out = media_sync_impl(
                tab_id,
                path,
                play,
                seek_seconds,
                volume,
                video_rect,
                visible,
            );
        }
        ViewerNativeAction::MediaStop { tab_id } => {
            media_stop_impl(tab_id);
        }
        ViewerNativeAction::MediaStopAll => {
            media_stop_all_impl();
        }
    }
    Ok(true)
}
