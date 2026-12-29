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
pub(crate) fn open_url(url: &str) -> Result<()> {
    let mut command = Command::new("open");
    command.arg(url);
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
            | NativeNotificationAction::ActivateProcess { .. } => unreachable!(),
            NativeNotificationAction::RequestAuthorization
            | NativeNotificationAction::Send { .. } => {}
        }

        let sel_request_auth =
            sel_registerName(c"requestAuthorizationWithOptions:completionHandler:".as_ptr());
        let msg_send_2: MsgSend2 = std::mem::transmute(objc_msgSend as *const ());

        let auth_block = Box::leak(Box::new(BlockLiteral {
            isa: &raw const _NSConcreteGlobalBlock,
            flags: (1 << 28) | (1 << 29),
            reserved: 0,
            invoke: auth_completion_invoke,
            descriptor: &BLOCK_DESCRIPTOR,
        }));
        let options: usize = 7; // Alert | Sound | Badge
        msg_send_2(
            center,
            sel_request_auth,
            options as *mut c_void,
            auth_block as *mut _ as *mut c_void,
        );

        match action {
            NativeNotificationAction::CheckBundle
            | NativeNotificationAction::WatchClicks
            | NativeNotificationAction::CatchLaunchClick { .. }
            | NativeNotificationAction::ActivateProcess { .. } => {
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
