//! The puppy in the notification area (Windows, Linux) or the Mac's menu bar, for as long as the analyzer runs: Open the page, the
//! running job's line, the log, a problem report, Quit. The art is packaging/icon/make_tray.py's. Everything here is on the main thread, as both
//! systems want it; the supervising loop, the status polls and Quit have their own threads and talk to it over a
//! channel.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::page::{self, Quit, Status};
use crate::{Run, TITLE};

/// make_tray.py's SIZES: each size's RGBA pixels, one after another.
const SIZES: [usize; 8] = [16, 20, 24, 28, 32, 36, 40, 48];
const IDLE: &[u8] = include_bytes!("../icons/tray.rgba");
const BUSY: &[u8] = include_bytes!("../icons/tray-busy.rgba");

const ISSUES: &str = "https://github.com/puppi3-music/puppi3s-track-analyzer/issues/new";

enum Msg {
    /// None: the server hasn't answered yet, or doesn't any more; the text says which
    Status(Result<Status, &'static str>),
    Quit(Quit),
    /// the supervising loop ended with this exit code
    End(u8),
}

/// Runs `work` (the supervising loop) on a thread with the icon beside it, and gives its exit code. Without an icon
/// (no desktop session, or the system refuses one) the analyzer runs all the same: the page has its own Quit.
pub fn beside(run: &Arc<Run>, work: impl FnOnce() -> u8 + Send + 'static) -> u8 {
    let (tx, rx) = channel();
    let end = tx.clone();
    let worker = std::thread::spawn(move || {
        let code = work();
        let _ = end.send(Msg::End(code));
        // the main thread takes the icon away and ends the program; an open menu or question would hold that up, and
        // with it the Windows setup that replaces this file
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(code.into());
    });
    match catch_unwind(AssertUnwindSafe(|| icon_loop(run, &tx, &rx))) {
        Ok(Some(code)) => code,
        _ => {
            let _ = worker.join(); // ends the program itself
            1
        }
    }
}

fn icon_loop(run: &Arc<Run>, tx: &Sender<Msg>, rx: &Receiver<Msg>) -> Option<u8> {
    system::start();
    let mut puppy = Puppy::new(run.log.is_some())?;
    {
        let (run, tx) = (run.clone(), tx.clone());
        std::thread::spawn(move || poll(&run, &tx));
    }
    loop {
        system::pump(Duration::from_millis(200));
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::End(code) => return Some(code), // the icon goes with `puppy`
                Msg::Status(s) => puppy.show(s),
                Msg::Quit(Quit::Done) => {}
                Msg::Quit(Quit::Ask(s)) => {
                    puppy.quitting(false);
                    if system::ask(&format!("{} Stop it and quit?", s.ask), "What it finished so far is kept where it can be.") {
                        puppy.quitting(true);
                        quit(run, tx, true);
                    }
                }
                Msg::Quit(Quit::Failed(why)) => {
                    puppy.quitting(false);
                    crate::alert(&format!("Couldn't quit: {why}"));
                }
            }
        }
        // read on every system, so they don't pile up; Windows and the Mac open the menu on any click by themselves
        while let Ok(e) = TrayIconEvent::receiver().try_recv() {
            if cfg!(target_os = "linux") && matches!(e, TrayIconEvent::Click { button: MouseButton::Left, .. }) {
                std::thread::spawn(crate::open_page);
            }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            if e.id == *puppy.open.id() {
                std::thread::spawn(crate::open_page);
            } else if e.id == *puppy.log.id() {
                show_log(run);
            } else if e.id == *puppy.debug.id() {
                // from what the server said last: the item's own tick may have changed with the click or not yet
                puppy.debug_on = !puppy.debug_on;
                puppy.debug.set_checked(puppy.debug_on);
                let on = puppy.debug_on;
                std::thread::spawn(move || page::debug_log(on));
            } else if e.id == *puppy.report.id() {
                if puppy.answers {
                    std::thread::spawn(|| crate::open_at("#report")); // the page puts the report together
                } else {
                    show_log(run); // to attach by hand
                    std::thread::spawn(|| crate::open_any(ISSUES));
                }
            } else if e.id == *puppy.quit.id() {
                puppy.quitting(true);
                quit(run, tx, false);
            }
        }
    }
}

/// The file itself, so it can be read when the page doesn't answer.
fn show_log(run: &Arc<Run>) {
    let Some(log) = run.log.as_ref().map(|l| l.display().to_string()) else { return };
    std::thread::spawn(move || crate::open_any(&log));
}

fn quit(run: &Arc<Run>, tx: &Sender<Msg>, stop: bool) {
    let (run, tx) = (run.clone(), tx.clone());
    std::thread::spawn(move || tx.send(Msg::Quit(page::quit(&run, stop))));
}

/// Asks the server for its status every 2 s. One late answer (a busy computer) changes nothing, three do.
fn poll(run: &Run, tx: &Sender<Msg>) {
    let (mut starts, mut answered, mut missed) = (0, false, 0);
    loop {
        let n = run.starts.load(Ordering::SeqCst);
        if n != starts {
            (starts, answered, missed) = (n, false, 0);
        }
        let t = Instant::now();
        let m = match page::poll(system::seen()) {
            Some(s) => {
                (answered, missed) = (true, 0);
                Some(Ok(s))
            }
            None if !answered => Some(Err("Starting…")),
            None => {
                missed += 1;
                (missed >= 3).then_some(Err("Not answering"))
            }
        };
        if m.is_some_and(|m| tx.send(Msg::Status(m)).is_err()) {
            return;
        }
        let every = Duration::from_millis(if answered { 2000 } else { 500 });
        std::thread::sleep(every.saturating_sub(t.elapsed()).max(Duration::from_millis(200)));
    }
}

struct Puppy {
    /// None: hidden by the Setup tab's switch. Taken away, not made invisible: KDE would keep it in its overflow list
    icon: Option<TrayIcon>,
    menu: Menu,
    open: MenuItem,
    /// the job's line, in the menu only while it says something
    line: MenuItem,
    log: MenuItem,
    debug: CheckMenuItem,
    debug_on: bool,
    report: MenuItem,
    quit: MenuItem,
    idle: Icon,
    busy: Icon,
    now: Look,
    /// the server answered the last poll
    answers: bool,
    quitting: bool,
}

/// What the icon shows now, so only a change touches it.
#[derive(Clone, PartialEq)]
struct Look {
    show: bool,
    busy: bool,
    line: String,
    quitting: bool,
}

impl Puppy {
    /// `logged`: there's a log file to view (else the lines are only in the launcher's window).
    fn new(logged: bool) -> Option<Puppy> {
        let (open, line) = (MenuItem::new("Open the page", true, None), MenuItem::new("Starting…", false, None));
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        let debug = CheckMenuItem::new("Debugging", false, false, None);
        let (log, report) = (MenuItem::new("View log", true, None), MenuItem::new("Report a problem…", true, None));
        let logging = Submenu::with_items("Logging", true, &[&debug]).ok()?;
        if logged {
            logging.insert(&log, 0).ok()?;
        }
        menu.append_items(&[&open, &line, &PredefinedMenuItem::separator(), &logging, &report, &PredefinedMenuItem::separator(), &quit]).ok()?;
        let (idle, busy) = (icon(IDLE)?, icon(BUSY)?);
        let now = Look { show: true, busy: false, line: "Starting…".into(), quitting: false };
        let mut p = Puppy { icon: None, menu, open, line, log, debug, debug_on: false, report, quit, idle, busy, now, answers: false, quitting: false };
        p.icon = Some(p.build()?);
        Some(p)
    }

    /// The icon as `now` says.
    fn build(&self) -> Option<TrayIcon> {
        let icon = TrayIconBuilder::new().with_id("puppi3s-track-analyzer").with_menu(Box::new(self.menu.clone()))
            .with_title(system::NAME).with_tooltip(tooltip(&self.now))
            .with_icon(if self.now.busy { &self.busy } else { &self.idle }.clone()).build().ok()?;
        system::attach(&icon, &self.menu);
        Some(icon)
    }

    fn show(&mut self, s: Result<Status, &'static str>) {
        self.answers = s.is_ok();
        // the Setup tab's switch may have changed it, and TRACK_ANALYZER_DEBUG keeps it on
        self.debug.set_enabled(self.answers);
        if let Ok(s) = &s && (s.debug != self.debug_on || s.debug != self.debug.is_checked()) {
            self.debug_on = s.debug;
            self.debug.set_checked(s.debug);
        }
        let look = match s {
            Ok(s) => Look { show: s.show, busy: s.busy, line: s.line, quitting: self.quitting },
            Err(why) => Look { busy: false, line: why.into(), quitting: self.quitting, ..self.now.clone() },
        };
        self.look(look);
    }

    fn quitting(&mut self, on: bool) {
        self.quitting = on;
        self.look(Look { quitting: on, ..self.now.clone() });
    }

    fn look(&mut self, l: Look) {
        if l == self.now {
            return;
        }
        let (was, is) = (said(&self.now).to_string(), said(&l).to_string());
        if was != is {
            self.line.set_text(menu_text(&is));
            if was.is_empty() {
                let _ = self.menu.insert(&self.line, 1);
            } else if is.is_empty() {
                let _ = self.menu.remove(&self.line);
            }
            if let Some(i) = &self.icon {
                let _ = i.set_tooltip(Some(tooltip(&l)));
            }
        }
        if l.busy != self.now.busy && let Some(i) = &self.icon {
            let _ = i.set_icon(Some(if l.busy { &self.busy } else { &self.idle }.clone()));
        }
        self.quit.set_text(if l.busy { "Quit…" } else { "Quit" });
        self.quit.set_enabled(!l.quitting);
        self.now = l;
        if self.now.show != self.icon.is_some() {
            self.icon = if self.now.show { self.build() } else { None };
        }
    }
}

/// The menu's grey line.
fn said(l: &Look) -> &str {
    if l.quitting { "Stopping…" } else { &l.line }
}

/// Linux shows the icon's own name above it.
fn tooltip(l: &Look) -> String {
    let name = if system::NAME.is_empty() { TITLE } else { "" };
    [name, said(l)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
}

/// A menu takes "&" for the next letter's underline: a doubled one is the sign itself.
fn menu_text(s: &str) -> String {
    s.replace('&', "&&")
}

/// The size this system draws, cut out of the art.
fn icon(art: &[u8]) -> Option<Icon> {
    let (size, scale) = system::icon_size();
    let (px, at) = cut(size);
    Icon::from_rgba_with_scale(art.get(at..at + px * px * 4)?.to_vec(), px as u32, px as u32, scale).ok()
}

/// The art's size for `want` pixels (the next bigger one, else the biggest), and where it begins.
fn cut(want: usize) -> (usize, usize) {
    let i = SIZES.iter().position(|&s| s >= want).unwrap_or(SIZES.len() - 1);
    (SIZES[i], SIZES[..i].iter().map(|s| s * s * 4).sum())
}

#[cfg(target_os = "macos")]
mod system {
    use std::time::Duration;

    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
                        NSEventMask, NSMenu};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSObject, NSObjectProtocol, NSString};
    use tray_icon::TrayIcon;
    use tray_icon::menu::{ContextMenu, Menu};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this has no Drop
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl NSApplicationDelegate for Delegate {
            /// The app opened again: with an icon macOS knows this process as the running app, and tells it instead
            /// of starting another starter (which would open the page).
            #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
            fn reopen(&self, _app: &NSApplication, _windows: bool) -> bool {
                std::thread::spawn(crate::open_page);
                false
            }
        }
    );

    /// No words beside the icon.
    pub const NAME: &str = "";

    /// Whether the system shows such icons.
    pub fn seen() -> bool {
        true
    }

    fn main_thread() -> MainThreadMarker {
        MainThreadMarker::new().expect("on the main thread")
    }

    pub fn start() {
        let mtm = main_thread();
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        // SAFETY: NSObject's init takes nothing and gives the object back
        let d: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
        app.setDelegate(Some(ProtocolObject::from_ref(&*d)));
        std::mem::forget(d); // the app holds its delegate weakly, and needs it to the end
        app.finishLaunching();
    }

    /// The menu belongs to the item itself. tray-icon hangs it there only for a mouse click, caught by a view of its
    /// own over the button, so VoiceOver and the keyboard couldn't open it; that view goes.
    pub fn attach(icon: &TrayIcon, menu: &Menu) {
        let Some(item) = icon.ns_status_item() else { return };
        if let Some(b) = item.button(main_thread()) {
            for v in b.subviews().iter().filter(|v| v.class().name().to_string_lossy().contains("TrayTarget")) {
                v.removeFromSuperview();
            }
        }
        // SAFETY: muda's pointer is its NSMenu, alive as long as `menu`; the item keeps its own reference
        item.setMenu(unsafe { menu.ns_menu().cast::<NSMenu>().as_ref() });
    }

    /// Handles what comes in for `wait`.
    pub fn pump(wait: Duration) {
        let app = NSApplication::sharedApplication(main_thread());
        let until = NSDate::dateWithTimeIntervalSinceNow(wait.as_secs_f64());
        // SAFETY: the mode is AppKit's own constant
        while let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until),
                                                                              unsafe { NSDefaultRunLoopMode }, true) {
            app.sendEvent(&e);
        }
    }

    /// 18 points, at 2x (macOS scales it down on the rare screen without Retina).
    pub fn icon_size() -> (usize, f64) {
        (36, 2.0)
    }

    /// True: stop it and quit.
    pub fn ask(question: &str, more: &str) -> bool {
        let mtm = main_thread();
        #[allow(deprecated)] // activate() leaves a background app's box behind the other windows
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        let a = NSAlert::new(mtm);
        a.setMessageText(&NSString::from_str(question));
        a.setInformativeText(&NSString::from_str(more));
        a.addButtonWithTitle(&NSString::from_str("Keep running"));
        a.addButtonWithTitle(&NSString::from_str("Stop and quit"));
        a.runModal() == NSAlertSecondButtonReturn
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::process::{Command, Stdio};
    use std::sync::LazyLock;
    use std::time::Duration;

    use zbus::blocking::{Connection, Proxy};

    /// The icon's name in the desktop's own list of icons.
    pub const NAME: &str = crate::TITLE;

    pub fn start() {}

    /// The menu is served over D-Bus on a thread of its own.
    pub fn attach(_: &tray_icon::TrayIcon, _: &tray_icon::menu::Menu) {}

    pub fn pump(wait: Duration) {
        std::thread::sleep(wait);
    }

    /// The biggest: the panel scales it to its own height.
    pub fn icon_size() -> (usize, f64) {
        (48, 1.0)
    }

    /// Whether a panel shows such icons now. GNOME has none without an extension (Ubuntu comes with one).
    pub fn seen() -> bool {
        static BUS: LazyLock<Option<Connection>> = LazyLock::new(|| Connection::session().ok());
        const WATCHER: &str = "org.kde.StatusNotifierWatcher";
        BUS.as_ref().and_then(|b| Proxy::new(b, WATCHER, "/StatusNotifierWatcher", WATCHER).ok())
            .and_then(|p| p.get_property::<bool>("IsStatusNotifierHostRegistered").ok()).unwrap_or(false)
    }

    /// True: stop it and quit. Without a program for the question the page asks it (jobs-update.js, #quit).
    pub fn ask(question: &str, more: &str) -> bool {
        let text = format!("{question}\n\n{more}");
        let zenity = ["--question", "--no-markup", "--default-cancel", "--ok-label=Stop and quit", "--cancel-label=Keep running"];
        let mut tries = [Command::new("zenity"), Command::new("kdialog")];
        tries[0].args(zenity).args([format!("--title={}", crate::TITLE), format!("--text={text}")]);
        tries[1].args(["--title", crate::TITLE, "--yes-label", "Stop and quit", "--no-label", "Keep running", "--warningyesno", &text]);
        for c in &mut tries {
            // 0: yes, 1: no or closed; anything else: it couldn't show
            match c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.code()) {
                Ok(Some(0)) => return true,
                Ok(Some(1)) => return false,
                _ => {}
            }
        }
        crate::open_at("#quit");
        false
    }
}

#[cfg(windows)]
mod system {
    use std::ptr::null_mut;
    use std::time::Duration;

    use windows_sys::Win32::UI::WindowsAndMessaging as w;

    /// No words beside the icon.
    pub const NAME: &str = "";

    /// Whether the system shows such icons.
    pub fn seen() -> bool {
        true
    }

    /// Sharp at 125 % and more: without it Windows stretches a 16 px icon.
    pub fn start() {
        // SAFETY: takes nothing; no window exists yet
        unsafe { w::SetProcessDPIAware() };
    }

    /// Handles what comes in for `wait`.
    pub fn pump(wait: Duration) {
        // SAFETY: MSG is plain data the calls fill in; no handles are passed
        unsafe {
            w::MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait.as_millis() as u32, w::QS_ALLINPUT);
            let mut m: w::MSG = std::mem::zeroed();
            while w::PeekMessageW(&mut m, null_mut(), 0, 0, w::PM_REMOVE) != 0 {
                w::TranslateMessage(&m);
                w::DispatchMessageW(&m);
            }
        }
    }

    /// The library's own window has the menu.
    pub fn attach(_: &tray_icon::TrayIcon, _: &tray_icon::menu::Menu) {}

    pub fn icon_size() -> (usize, f64) {
        // SAFETY: only reads a number
        (unsafe { w::GetSystemMetrics(w::SM_CXSMICON) }.max(16) as usize, 1.0)
    }

    /// True: stop it and quit. A message box has no buttons of its own words, so Yes and No; No is Enter's.
    pub fn ask(question: &str, more: &str) -> bool {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(&format!("{question}\n\n{more}")), wide(crate::TITLE));
        let kind = w::MB_YESNO | w::MB_ICONQUESTION | w::MB_DEFBUTTON2 | w::MB_SETFOREGROUND;
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; no owner window
        unsafe { w::MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), kind) == w::IDYES }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tray.rs and make_tray.py agree on the sizes, and every size the systems ask for is there.
    #[test]
    fn the_art_holds_every_size() {
        let all: usize = SIZES.iter().map(|s| s * s * 4).sum();
        assert_eq!((IDLE.len(), BUSY.len()), (all, all));
        assert_eq!((cut(16), cut(17), cut(36).0, cut(96)), ((16, 0), (20, 1024), 36, (48, all - 48 * 48 * 4)));
        for want in [16, 20, 24, 32, 36, 48] {
            let (px, at) = cut(want);
            let one = &IDLE[at..at + px * px * 4];
            // see-through corners and a solid middle: cut at the right place
            assert_eq!((one[3], one[px * px * 4 - 1]), (0, 0), "{want}");
            assert_eq!(one[(px / 2 * px + px / 2) * 4 + 3], 255, "{want}");
        }
    }

    #[test]
    fn a_labels_ampersand_stays_one() {
        assert_eq!(menu_text("Keys & BPM"), "Keys && BPM");
    }
}
