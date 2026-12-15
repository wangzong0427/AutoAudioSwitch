mod draw;
mod panel;
mod runtime;
mod system;
mod view;
use crate::{
    audio::{self, Audio},
    config::{Config, Rule},
    monitor,
    rules::Session,
};
use draw::{AMBER, Canvas, MINT, RED};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use system::wide;
use view::*;
use windows::core::{Error, Result};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const TRAY: u32 = WM_APP + 1;
pub const AUDIO: u32 = WM_APP + 2;
const FOCUS: u32 = WM_APP + 3;
const OPEN: u32 = WM_APP + 4;
const BLUR: u32 = WM_APP + 5;
const APPLY: usize = 1;
const REFRESH: usize = 2;
const SINGLE: usize = 3;
const VERIFY: usize = 4;
const RETRY: usize = 5;
const HOST: *const u16 = w!("AutoAudioSwitch.Host");
const PANEL_CLASS: *const u16 = w!("AutoAudioSwitch.Window");

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Main,
    Quick,
    Menu,
    Pick(Option<usize>, usize),
    Hidden,
    Apps,
}
#[derive(Clone)]
enum Action {
    Enable,
    Startup,
    Close,
    Minimize,
    Settings,
    Exit,
    Pick(Option<usize>, usize),
    Select(Option<String>),
    Delay(usize, i32),
    Scroll(isize),
    QuickScroll(usize, isize),
    Apps,
    Add(String),
    Browse,
    Delete,
    Hidden,
    Visibility(String),
    Manual(usize, String),
}
#[derive(Default)]
struct AudioIssues {
    read_failed: bool,
    // Only automatic requests are retried. A failed manual selection is
    // reported via failed[] without scheduling a switch to a different device.
    pending: [bool; 2],
    failed: [Option<windows::core::HRESULT>; 2],
}
impl AudioIssues {
    fn route(
        &mut self,
        audio: &Audio,
        ids: [Option<String>; 2],
        retry_only: bool,
        mut switch: impl FnMut(usize, &str) -> Result<()>,
    ) -> bool {
        let mut attempted = false;
        for (k, id) in ids.iter().enumerate() {
            let Some(id) = id else { continue };
            if self.read_failed {
                if !retry_only {
                    self.pending[k] = true;
                }
                continue;
            }
            let target = audio.target_id(k, id);
            if audio.find(k, target).is_none() {
                self.pending[k] = true;
                self.failed[k] = None;
            } else if !retry_only || self.pending[k] {
                attempted = true;
                self.failed[k] = switch(k, target).err().map(|e| e.code());
                self.pending[k] = self.failed[k].is_some();
            }
        }
        attempted
    }

    fn message(&self) -> String {
        if self.read_failed {
            return "无法读取音频设备".into();
        }
        let mut messages = Vec::new();
        for (k, label) in ["输出", "麦克风"].into_iter().enumerate() {
            if let Some(code) = self.failed[k] {
                messages.push(format!("{label}切换失败 · {code}"));
            } else if self.pending[k] {
                messages.push(format!("{label}已离线，等待重新连接"));
            }
        }
        messages.join(" / ")
    }
}
struct App {
    link: panel::Link,
    host: HWND,
    win: HWND,
    taskbar: u32,
    page: Page,
    canvas: Option<Canvas>,
    scale: f32,
    cfg: Config,
    audio: Audio,
    session: Session,
    warning: String,
    deadline: Option<Instant>,
    hardware: bool,
    issues: AudioIssues,
    startup: bool,
    rule: usize,
    scroll: usize,
    quick: [usize; 2],
    apps: Vec<String>,
    check_ms: u32,
    next_audio_check: Instant,
    double: bool,
    watch: Option<audio::Watch>,
}
impl App {
    fn new(host: HWND, cfg: Config) -> Self {
        let mut app = Self {
            link: panel::Link::default(),
            host,
            win: null_mut(),
            taskbar: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            page: Page::Main,
            canvas: None,
            scale: 1.,
            cfg,
            audio: Audio::default(),
            session: Session::default(),
            warning: String::new(),
            deadline: None,
            hardware: false,
            issues: AudioIssues::default(),
            startup: system::startup(),
            rule: 0,
            scroll: 0,
            quick: [0, 0],
            apps: vec![],
            check_ms: 5000,
            next_audio_check: Instant::now(),
            double: false,
            watch: audio::Watch::new(host as usize).ok(),
        };
        app.refresh();
        app
    }
    fn accent(&self) -> u32 {
        if !self.warning.is_empty() {
            RED
        } else if self.cfg.enabled {
            MINT
        } else {
            AMBER
        }
    }
    fn status(&self) -> &str {
        if !self.warning.is_empty() {
            "设备异常"
        } else if !self.cfg.enabled {
            "已暂停"
        } else if self.session.manual.contains(&true) {
            "手动选择中"
        } else {
            "自动切换中"
        }
    }
    fn tray(&self, cmd: u32) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: self.host,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: system::icon(match self.accent() {
                RED => 3,
                AMBER => 2,
                _ => 1,
            }),
            ..Default::default()
        };
        let tip = format!(
            "AutoAudioSwitch · {}\n输出：{}\n麦克风：{}{}",
            self.status(),
            self.audio.label(0),
            self.audio.label(1),
            if self.warning.is_empty() {
                String::new()
            } else {
                format!("\n{}", self.warning)
            }
        );
        for (dst, x) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *dst = x;
        }
        unsafe { Shell_NotifyIconW(cmd, &data) != 0 }
    }
    fn timer(&self, id: usize, ms: u32) {
        unsafe {
            SetTimer(self.host, id, ms.max(10), None);
        }
    }
    fn cancel(&mut self) {
        self.deadline = None;
        unsafe {
            KillTimer(self.host, APPLY);
        }
    }
    fn schedule(&mut self) {
        self.cancel();
        self.issues.pending = [false; 2];
        self.issues.failed = [None; 2];
        self.warning = self.issues.message();
        if let Some(p) = self.session.requested(&self.cfg)
            && p.ids.iter().any(Option::is_some)
        {
            self.deadline = Some(Instant::now() + Duration::from_millis(p.delay as _));
            self.timer(APPLY, p.delay);
        }
    }
    fn focus(&mut self) {
        if self.link.is_panel() {
            return;
        }
        self.observe(monitor::foreground(self.link.child_pid()));
    }
    fn observe(&mut self, foreground: monitor::Foreground) {
        let changed = match foreground {
            monitor::Foreground::Ignore => false,
            monitor::Foreground::Unavailable => self.session.suspend(),
            monitor::Foreground::App(exe) => self.session.focus(exe),
        };
        if changed {
            self.schedule();
            self.update();
        }
    }
    fn update(&self) {
        if !self.link.is_panel() {
            self.tray(NIM_MODIFY);
            self.send_status();
        }
        if !self.win.is_null() {
            unsafe {
                InvalidateRect(self.win, null(), 0);
            }
        }
    }
    fn refresh(&mut self) {
        match Audio::read(&self.cfg.names) {
            Ok(a) => {
                self.audio = a;
                self.issues.read_failed = false;
            }
            Err(_) => {
                self.issues.read_failed = true;
                self.watch = None;
                self.audio = Audio::default();
            }
        }
        self.warning = self.issues.message();
    }
    fn apply(&mut self, retry_only: bool) {
        self.refresh();
        if self.deadline.is_some() {
            return;
        }
        let Some(p) = self.session.requested(&self.cfg) else {
            return;
        };
        if self
            .issues
            .route(&self.audio, p.ids, retry_only, audio::switch)
        {
            self.refresh();
        } else {
            self.warning = self.issues.message();
        }
    }
    fn verify_audio(&mut self, now: Instant) {
        // A registered callback doesn't guarantee a device-ready event after
        // logon. Bound audio retries even when focus is polled every 300 ms.
        if now < self.next_audio_check
            || (self.watch.is_some() && !self.issues.pending.contains(&true))
        {
            return;
        }
        self.next_audio_check = now + Duration::from_secs(5);
        if self.watch.is_none() {
            self.watch = audio::Watch::new(self.host as usize).ok();
        }
        self.apply(true);
        self.update();
    }
    fn tick(&mut self, id: usize) {
        unsafe {
            KillTimer(self.host, id);
        }
        match id {
            APPLY => {
                let Some(due) = self.deadline else { return };
                if let Some(rem) = due.checked_duration_since(Instant::now()) {
                    self.timer(APPLY, rem.as_millis() as u32);
                    return;
                }
                self.focus();
                if self.deadline != Some(due) {
                    return;
                }
                self.deadline = None;
                self.apply(false);
                self.update();
            }
            REFRESH => {
                if std::mem::take(&mut self.hardware) && !self.link.is_panel() {
                    self.focus();
                    self.apply(true);
                } else {
                    self.refresh();
                }
                if self.page == Page::Quick && !self.win.is_null() {
                    self.resize_popup();
                }
                self.update();
            }
            SINGLE => self.open(Page::Quick),
            RETRY => {
                if !self.tray(NIM_MODIFY) && !self.tray(NIM_ADD) {
                    self.timer(RETRY, 3000);
                }
            }
            VERIFY => {
                self.check_panel();
                self.focus();
                self.verify_audio(Instant::now());
                self.timer(VERIFY, self.check_ms);
            }
            _ => {}
        }
    }

    fn act(&mut self, a: Action) {
        use Action::*;
        let old = self.cfg.clone();
        let mut reroute = true;
        match a {
            Close | Minimize => {
                self.close();
                return;
            }
            Exit => {
                if self.link.is_panel() {
                    self.notify_exit();
                }
                self.close();
                unsafe {
                    PostQuitMessage(0);
                }
                return;
            }
            Settings => {
                self.open(Page::Main);
                return;
            }
            Startup => {
                match system::set_startup(!self.startup) {
                    Ok(()) => self.startup = !self.startup,
                    Err(e) => system::error(&e.to_string()),
                }
                self.update();
                return;
            }
            Enable => {
                self.cfg.enabled = !self.cfg.enabled;
                if self.page == Page::Menu {
                    self.close();
                }
            }
            Delay(k, delta) => {
                let v = if k == 0 {
                    &mut self.cfg.enter_ms
                } else {
                    &mut self.cfg.leave_ms
                };
                *v = (*v as i32 + delta * 100).clamp(0, 10000) as _;
                reroute = false;
            }
            Pick(idx, k) => {
                self.open(Page::Pick(idx, k));
                return;
            }
            Select(id) => {
                let Page::Pick(idx, k) = self.page else {
                    return;
                };
                if let Some(dev) = id.as_ref().and_then(|id| self.audio.find(k, id)) {
                    self.cfg.names.insert(dev.id.clone(), dev.name.clone());
                }
                if let Some(i) = idx {
                    if k == 0 {
                        self.cfg.rules[i].device = id;
                    } else {
                        self.cfg.rules[i].mic = id;
                    }
                } else if k == 0 {
                    self.cfg.desktop_device = id;
                } else {
                    self.cfg.desktop_mic = id;
                }
                self.open(Page::Main);
            }
            Scroll(delta) => {
                if self.page == Page::Main {
                    self.rule = self
                        .rule
                        .saturating_add_signed(delta)
                        .min(self.cfg.rules.len().saturating_sub(1));
                } else {
                    let count = match self.page {
                        Page::Apps => self.apps.len(),
                        Page::Pick(_, k) => self.audio.list[k].len() + 1,
                        _ => self.audio.list.iter().map(Vec::len).sum(),
                    };
                    self.scroll = self
                        .scroll
                        .saturating_add_signed(delta)
                        .min(count.saturating_sub(ROWS));
                }
                self.update();
                return;
            }
            QuickScroll(k, delta) => {
                self.quick[k] = self.quick[k]
                    .saturating_add_signed(delta)
                    .min(self.visible(k).len().saturating_sub(PER));
                self.update();
                return;
            }
            Apps => {
                self.apps = system::apps(self.link.parent_pid());
                self.open(Page::Apps);
                return;
            }
            Browse => {
                if let Some(p) = system::browse(self.win) {
                    self.act(Add(p));
                }
                return;
            }
            Add(path) => {
                let Some(name) = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|s| s.to_str())
                else {
                    return;
                };
                if !name.to_ascii_lowercase().ends_with(".exe") {
                    return;
                }
                if let Some(i) = self
                    .cfg
                    .rules
                    .iter()
                    .position(|r| r.process.eq_ignore_ascii_case(name))
                {
                    self.rule = i;
                    self.open(Page::Main);
                    return;
                }
                self.rule = self.cfg.rules.len();
                self.cfg.rules.push(Rule {
                    process: name.into(),
                    ..Default::default()
                });
                self.open(Page::Main);
            }
            Delete => {
                if self.rule >= self.cfg.rules.len() {
                    return;
                }
                let prompt = wide(&format!(
                    "删除 {} 的切换规则？",
                    self.cfg.rules[self.rule].process
                ));
                if unsafe {
                    MessageBoxW(
                        self.win,
                        prompt.as_ptr(),
                        w!("AutoAudioSwitch"),
                        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    )
                } != IDYES
                {
                    return;
                }
                self.cfg.rules.remove(self.rule);
                self.rule = self.rule.saturating_sub(1);
            }
            Hidden => {
                self.open(Page::Hidden);
                return;
            }
            Visibility(id) => {
                reroute = false;
                if self.cfg.hidden.contains(&id) {
                    self.cfg.hidden.retain(|d| *d != id);
                } else {
                    self.cfg.hidden.push(id);
                }
            }
            Manual(k, id) => {
                if self.link.is_panel() {
                    if !self.request_manual(k, &id) {
                        system::error("后台未能完成设备切换，请重试。");
                    }
                    self.close();
                    return;
                }
                self.close();
                self.issues.pending[k] = false;
                match audio::switch(k, &id) {
                    Ok(()) => {
                        self.session.manual[k] = true;
                        self.issues.failed[k] = None;
                    }
                    Err(e) => {
                        self.issues.failed[k] = Some(e.code());
                    }
                }
                self.refresh();
                self.update();
                return;
            }
        }
        if let Err(e) = self.cfg.save() {
            self.cfg = old;
            self.rule = self.rule.min(self.cfg.rules.len().saturating_sub(1));
            system::error(&format!("无法保存配置，已撤销更改。\n{e}"));
        } else if self.link.is_panel() {
            self.notify_config(reroute);
        }
        self.update();
    }
}
pub use runtime::run;
#[cfg(test)]
mod tests;

pub use system::error as report_error;
