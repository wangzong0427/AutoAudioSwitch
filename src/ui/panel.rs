//! The resident process owns the tray, routing and timers. Only the transient
//! instance creates a renderer. No socket, shared file for IPC, or polling thread.
use super::*;
use std::process::{Child, Command};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;

pub(super) const UI_HOST: *const u16 = w!("AutoAudioSwitch.PanelHost");
const READY: u32 = WM_APP + 10;
const SHOW: u32 = WM_APP + 11;
const SHOWN: u32 = WM_APP + 12;
const RELOAD: u32 = WM_APP + 13;
const STATE: u32 = WM_APP + 14;
const FAILED: u32 = WM_APP + 15;
const EXIT: u32 = WM_APP + 16;
const GONE: u32 = WM_APP + 17;
const CHECK_OWNER: usize = 10;

#[derive(Default)]
pub(super) struct Link {
    parent: Option<(HWND, u32)>,
    child: Option<Child>,
    receiver: HWND,
    pending: Option<Page>,
}

fn pid(hwnd: HWND) -> u32 {
    let mut id = 0;
    if !hwnd.is_null() {
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut id);
        }
    }
    id
}
fn post(hwnd: HWND, msg: u32, wp: usize, lp: isize) {
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, msg, wp, lp);
        }
    }
}
fn page_id(page: Page) -> isize {
    match page {
        Page::Quick => 1,
        Page::Menu => 2,
        _ => 0,
    }
}
impl Link {
    pub fn is_panel(&self) -> bool {
        self.parent.is_some()
    }
    pub fn child_pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }
    pub fn parent_pid(&self) -> Option<u32> {
        self.parent.map(|(_, id)| id)
    }
    pub fn from_args() -> Result<Self> {
        let mut args = std::env::args_os().skip(1);
        if args.next().as_deref() != Some(std::ffi::OsStr::new("--panel")) {
            return Ok(Self::default());
        }
        let h = args
            .next()
            .and_then(|a| a.to_str()?.parse::<usize>().ok())
            .unwrap_or(0) as HWND;
        let owner = pid(h);
        if owner == 0 || h != unsafe { FindWindowW(HOST, null()) } {
            return Err(Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        Ok(Self {
            parent: Some((h, owner)),
            ..Default::default()
        })
    }
    fn owner(&self) -> Option<HWND> {
        self.parent.filter(|(h, id)| pid(*h) == *id).map(|x| x.0)
    }
    fn valid_receiver(&self) -> bool {
        !self.receiver.is_null() && Some(pid(self.receiver)) == self.child_pid()
    }
    fn reap(&mut self) -> bool {
        if self
            .child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        {
            self.child = None;
            self.receiver = null_mut();
            return true;
        }
        false
    }
}
impl App {
    pub(super) fn start_panel(&self) {
        if let Some(owner) = self.link.owner() {
            self.timer(CHECK_OWNER, 1500);
            post(owner, READY, self.host as usize, 0);
        } else {
            unsafe {
                PostQuitMessage(0);
            }
        }
    }
    pub(super) fn stop_panel(&mut self) {
        if let Some(owner) = self.link.owner() {
            post(owner, GONE, self.host as usize, 0);
        }
        if self.link.valid_receiver() {
            post(self.link.receiver, WM_CLOSE, 0, 0);
        }
    }
    pub(super) fn show_panel(&mut self, page: Page) {
        self.link.reap();
        if self.link.child.is_none() {
            match std::env::current_exe().and_then(|exe| {
                Command::new(exe)
                    .arg("--panel")
                    .arg((self.host as usize).to_string())
                    .spawn()
            }) {
                Ok(child) => self.link.child = Some(child),
                Err(e) => {
                    system::error(&format!("无法打开界面：{e}"));
                    return;
                }
            }
        }
        self.link.pending = Some(page);
        if let Some(id) = self.link.child_pid() {
            unsafe {
                AllowSetForegroundWindow(id);
            }
        }
        if self.link.valid_receiver() {
            self.present();
        }
    }
    fn present(&self) {
        if let Some(page) = self.link.pending {
            self.send_status();
            post(self.link.receiver, SHOW, self.host as usize, page_id(page));
        }
    }
    pub(super) fn check_panel(&mut self) {
        if self.link.reap() && self.link.pending.take().is_some() {
            system::error("界面进程未能打开，请重试。");
        }
    }
    pub(super) fn send_status(&self) {
        if !self.link.valid_receiver() {
            return;
        }
        let flags = (self.session.manual[0] as isize)
            | ((self.session.manual[1] as isize) << 1)
            | ((self.issues.pending[0] as isize) << 2)
            | ((self.issues.pending[1] as isize) << 3)
            | ((self.issues.read_failed as isize) << 4);
        let codes = self
            .issues
            .failed
            .map(|e| e.map_or(0, |x| x.0 as u32 as u64));
        post(
            self.link.receiver,
            FAILED,
            self.host as usize,
            (codes[0] | (codes[1] << 32)) as isize,
        );
        post(self.link.receiver, STATE, self.host as usize, flags);
    }
    pub(super) fn notify_config(&self, reroute: bool) {
        if let Some(owner) = self.link.owner() {
            post(owner, RELOAD, self.host as usize, reroute as isize);
        }
    }
    pub(super) fn notify_exit(&self) {
        if let Some(owner) = self.link.owner() {
            post(owner, EXIT, self.host as usize, 0);
        }
    }
    pub(super) fn request_manual(&self, k: usize, id: &str) -> bool {
        let Some(owner) = self.link.owner() else {
            return false;
        };
        let data = COPYDATASTRUCT {
            dwData: k,
            cbData: id.len() as u32,
            lpData: id.as_ptr().cast_mut().cast(),
        };
        let mut ok = 0;
        // WM_COPYDATA copies the device ID while the sender's slice is alive.
        unsafe {
            SendMessageTimeoutW(
                owner,
                WM_COPYDATA,
                self.host as usize,
                &data as *const _ as isize,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                4000,
                &mut ok,
            ) != 0
                && ok == 1
        }
    }
    pub(super) fn panel_message(&mut self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        let sender = wp as HWND;
        if self.link.is_panel() {
            if msg == WM_TIMER && wp == CHECK_OWNER {
                // Also reclaim an unclaimed helper or a popup which never
                // received activation (there will be no WM_ACTIVATE on blur).
                if self.link.owner().is_none()
                    || self.win.is_null()
                    || (self.popup() && unsafe { GetForegroundWindow() } != self.win)
                {
                    self.close();
                }
                return Some(0);
            }
            if !matches!(msg, SHOW | STATE | FAILED) {
                return None;
            }
            if self.link.owner() != Some(sender) {
                return Some(0);
            }
            match msg {
                SHOW => {
                    post(sender, SHOWN, self.host as usize, lp);
                    self.open(match lp {
                        1 => Page::Quick,
                        2 => Page::Menu,
                        _ => Page::Main,
                    });
                }
                FAILED => {
                    self.issues.failed = [lp as u32, ((lp as u64) >> 32) as u32]
                        .map(|v| (v != 0).then_some(windows::core::HRESULT(v as i32)));
                }
                _ => {
                    self.session.manual = [lp & 1 != 0, lp & 2 != 0];
                    self.issues.pending = [lp & 4 != 0, lp & 8 != 0];
                    self.issues.read_failed = lp & 16 != 0;
                    self.warning = self.issues.message();
                    self.update();
                }
            }
            return Some(0);
        }
        if msg == READY {
            if Some(pid(sender)) == self.link.child_pid() {
                self.link.receiver = sender;
                self.present();
            }
            return Some(0);
        }
        if !matches!(msg, SHOWN | RELOAD | EXIT | GONE | WM_COPYDATA) {
            return None;
        }
        if sender.is_null() || sender != self.link.receiver {
            return Some(0);
        }
        match msg {
            SHOWN => {
                if self.link.pending.map(page_id) == Some(lp) {
                    self.link.pending = None;
                }
            }
            RELOAD => match Config::load() {
                Ok(config) => {
                    self.cfg = config;
                    if lp != 0 {
                        self.session.manual = [false; 2];
                        self.schedule();
                    }
                    self.update();
                }
                Err(e) => system::error(&format!("无法更新后台配置：{e}")),
            },
            EXIT => self.act(Action::Exit),
            GONE => {
                self.link.receiver = null_mut();
                self.link.child = None;
                if let Some(page) = self.link.pending.take() {
                    self.show_panel(page);
                }
            }
            WM_COPYDATA => {
                if lp == 0 || !self.link.valid_receiver() {
                    return Some(0);
                }
                // User32 marshals the structure for the lifetime of this synchronous call.
                let data = unsafe { &*(lp as *const COPYDATASTRUCT) };
                let k = data.dwData;
                if k > 1 || data.lpData.is_null() || !(1..=65536).contains(&data.cbData) {
                    return Some(0);
                }
                let bytes = unsafe {
                    std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
                };
                let Ok(id) = std::str::from_utf8(bytes) else {
                    return Some(0);
                };
                if id.contains('\0')
                    || self.audio.find(k, id).is_none()
                        && !Audio::read(&self.cfg.names).is_ok_and(|a| a.find(k, id).is_some())
                {
                    return Some(0);
                }
                self.act(Action::Manual(k, id.to_owned()));
                return Some(self.issues.failed[k].is_none() as isize);
            }
            _ => unreachable!(),
        }
        Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_status_updates_do_not_arm_audio_timers() {
        let owner = unsafe { GetDesktopWindow() };
        let config = serde_json::from_str(include_str!("../../config.example.json")).unwrap();
        let mut app = App::new(null_mut(), config);
        app.link.parent = Some((owner, pid(owner)));
        let error = 0x80070490u32;
        let code = (error as u64) << 32;
        app.panel_message(FAILED, owner as usize, code as isize);
        app.panel_message(STATE, owner as usize, 0b0101);
        assert_eq!(app.session.manual, [true, false]);
        assert_eq!(app.issues.pending, [true, false]);
        assert_eq!(app.issues.failed[1].unwrap().0, error as i32);
        assert!(app.warning.contains("麦克风切换失败"));
        assert!(app.deadline.is_none());
        app.panel_message(STATE, 0, 0);
        assert!(app.session.manual[0]);
        app.panel_message(FAILED, owner as usize, 0);
        app.panel_message(STATE, owner as usize, 0);
        assert!(app.warning.is_empty());
    }
    #[test]
    fn unconnected_window_cannot_control_the_background() {
        let config = serde_json::from_str(include_str!("../../config.example.json")).unwrap();
        let mut app = App::new(null_mut(), config);
        assert_eq!(app.panel_message(WM_COPYDATA, 0, 0), Some(0));
        assert_eq!(app.panel_message(RELOAD, 1, 1), Some(0));
        assert!(app.deadline.is_none());
        assert!(!app.link.is_panel());
        assert!(app.canvas.is_none());
    }
}
