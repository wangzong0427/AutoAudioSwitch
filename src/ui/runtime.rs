use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, GetKeyState};
thread_local! {
 static STATE:RefCell<Option<App>>=const{RefCell::new(None)};
 static OWNER:Cell<HWND>=const{Cell::new(null_mut())};
}
unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    unsafe {
        PostMessageW(OWNER.get(), FOCUS, 0, 0);
    }
}
fn coords(lp: isize, scale: f32) -> (i32, i32) {
    (
        (lp as i16 as f32 / scale) as i32,
        ((lp >> 16) as i16 as f32 / scale) as i32,
    )
}
impl App {
    pub(super) fn popup(&self) -> bool {
        matches!(self.page, Page::Quick | Page::Menu)
    }
    pub(super) fn close(&mut self) {
        self.destroy_view();
        if self.link.is_panel() {
            unsafe {
                PostQuitMessage(0);
            }
        }
    }
    fn destroy_view(&mut self) {
        if !self.win.is_null() {
            unsafe {
                DestroyWindow(self.win);
            }
            self.win = null_mut();
        }
        self.canvas = None;
        self.apps.clear();
    }
    pub(super) fn size(&self) -> (i32, i32) {
        match self.page {
            Page::Quick => (
                QUICK,
                173 + 33
                    * (0..2)
                        .map(|k| self.visible(k).len().clamp(1, PER) as i32)
                        .sum::<i32>(),
            ),
            Page::Menu => (MENU, 236),
            _ => (WIDTH, HEIGHT),
        }
    }
    fn position(&mut self, center: bool) {
        unsafe {
            let (w, h) = self.size();
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            GetMonitorInfoW(mon, &mut mi);
            let area = mi.rcWork;
            let aw = area.right - area.left;
            let ah = area.bottom - area.top;
            let mut dpi = 96;
            let mut dy = 96;
            GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
            self.scale = (dpi as f32 / 96.)
                .min((aw - 16) as f32 / w as f32)
                .min((ah - 16) as f32 / h as f32)
                .max(0.4);
            let (w, h) = (
                (w as f32 * self.scale).ceil() as i32,
                (h as f32 * self.scale).ceil() as i32,
            );
            let (x, y) = if center {
                (area.left + (aw - w) / 2, area.top + (ah - h) / 2)
            } else {
                (
                    (pt.x - w / 2).min(area.right - w - 8).max(area.left + 8),
                    (pt.y - h - 12).min(area.bottom - h - 8).max(area.top + 8),
                )
            };
            SetWindowPos(
                self.win,
                if center { HWND_NOTOPMOST } else { HWND_TOPMOST },
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
    }
    pub(super) fn resize_popup(&mut self) {
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(self.win, &mut r);
            let (_, h) = self.size();
            let h = (h as f32 * self.scale).ceil() as i32;
            SetWindowPos(
                self.win,
                null_mut(),
                r.left,
                r.bottom - h,
                r.right - r.left,
                h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
    pub(super) fn open(&mut self, page: Page) {
        if !self.link.is_panel() {
            self.show_panel(page);
            return;
        }
        let pop = matches!(page, Page::Quick | Page::Menu);
        if self.popup() || pop {
            self.destroy_view();
        }
        self.page = page;
        self.scroll = 0;
        self.refresh();
        if pop {
            for k in 0..2 {
                self.quick[k] = 0;
            }
        }
        unsafe {
            if self.win.is_null() {
                let canvas = match Canvas::new() {
                    Ok(c) => c,
                    Err(e) => {
                        system::error(&e.to_string());
                        self.close();
                        return;
                    }
                };
                self.win = CreateWindowExW(
                    if pop {
                        WS_EX_TOOLWINDOW | WS_EX_TOPMOST
                    } else {
                        WS_EX_APPWINDOW
                    },
                    PANEL_CLASS,
                    w!("AutoAudioSwitch"),
                    WS_POPUP | if pop { 0 } else { WS_SYSMENU | WS_MINIMIZEBOX },
                    0,
                    0,
                    10,
                    10,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                if self.win.is_null() {
                    system::error("无法创建设置窗口");
                    self.close();
                    return;
                }
                self.canvas = Some(canvas);
                let corner = 2i32;
                DwmSetWindowAttribute(self.win, 33, (&corner as *const i32).cast(), 4);
                let dark = 1i32;
                DwmSetWindowAttribute(self.win, 20, (&dark as *const i32).cast(), 4);
                self.position(!pop);
            } else if let Some(c) = self.canvas.as_mut() {
                c.hits.clear();
                c.focus = None;
            }
            if IsIconic(self.win) != 0 {
                ShowWindow(self.win, SW_RESTORE);
            } else {
                ShowWindow(self.win, SW_SHOW);
            }
            SetForegroundWindow(self.win);
            InvalidateRect(self.win, null(), 0);
        }
    }
    fn paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let mut r = RECT::default();
            GetClientRect(self.win, &mut r);
            let dc = BeginPaint(self.win, &mut ps);
            if r.right > 0
                && r.bottom > 0
                && let Some(mut canvas) = self.canvas.take()
            {
                let result = canvas
                    .begin(dc, r.right, r.bottom, self.scale)
                    .and_then(|_| {
                        self.render(&mut canvas);
                        canvas.end()
                    });
                self.canvas = if result.is_ok() {
                    Some(canvas)
                } else {
                    Canvas::new().ok()
                };
            }
            EndPaint(self.win, &ps);
        }
    }
    fn key(&mut self, key: usize) {
        if key == 27 {
            if self.popup() || self.page == Page::Main {
                self.close();
            } else {
                self.open(Page::Main);
            }
            return;
        }
        let Some(c) = self.canvas.as_mut() else {
            return;
        };
        let len = c.hits.len();
        if len == 0 {
            return;
        }
        match key {
            9 | 38 | 40 => {
                let back = key == 38 || (key == 9 && unsafe { GetKeyState(16) } < 0);
                c.focus = Some(match c.focus {
                    None if back => len - 1,
                    None => 0,
                    Some(i) if back => (i + len - 1) % len,
                    Some(i) => (i + 1) % len,
                });
                unsafe {
                    InvalidateRect(self.win, null(), 0);
                }
            }
            13 | 32 => {
                if let Some((_, act)) = c.focus.and_then(|i| c.hits.get(i)).cloned() {
                    self.act(act);
                }
            }
            _ => {}
        }
    }
    fn dispatch(&mut self, h: HWND, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        unsafe {
            if h == self.host {
                if let Some(result) = self.panel_message(msg, wp, lp) {
                    return Some(result);
                }
                if self.link.is_panel() && !matches!(msg, WM_CLOSE | BLUR | AUDIO | WM_TIMER) {
                    return None;
                }
                if msg == self.taskbar && msg != 0 && !self.link.is_panel() {
                    if !self.tray(NIM_ADD) {
                        self.timer(RETRY, 2000);
                    }
                    return Some(0);
                }
                match msg {
                    TRAY => match lp as u32 {
                        WM_LBUTTONUP => {
                            if self.double {
                                self.double = false;
                            } else {
                                self.timer(SINGLE, GetDoubleClickTime());
                            }
                        }
                        WM_LBUTTONDBLCLK => {
                            KillTimer(self.host, SINGLE);
                            self.double = true;
                            self.open(Page::Main);
                        }
                        WM_RBUTTONUP => {
                            KillTimer(self.host, SINGLE);
                            self.open(Page::Menu);
                        }
                        _ => {}
                    },
                    WM_TIMER if !self.link.is_panel() || wp == REFRESH => self.tick(wp),
                    FOCUS => self.focus(),
                    AUDIO => {
                        self.hardware |= wp != 0;
                        self.timer(REFRESH, 200);
                    }
                    OPEN => self.open(Page::Main),
                    BLUR => {
                        if self.popup()
                            && self.win == wp as HWND
                            && GetForegroundWindow() != self.win
                        {
                            self.close();
                        }
                    }
                    WM_CLOSE if self.link.is_panel() => self.close(),
                    WM_CLOSE => self.act(Action::Exit),
                    _ => return None,
                }
                return Some(0);
            }
            if self.win != h {
                return None;
            }
            let pos = coords(lp, self.scale);
            match msg {
                WM_PAINT => self.paint(),
                WM_ERASEBKGND => return Some(1),
                WM_CLOSE => self.close(),
                WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE => self.close(),
                WM_SIZE if wp as u32 == SIZE_MINIMIZED => self.close(),
                WM_ACTIVATE if wp & 0xffff == 0 && self.popup() => {
                    PostMessageW(self.host, BLUR, h as usize, 0);
                }
                WM_LBUTTONDOWN => {
                    if !self.popup() && pos.1 < 44 && pos.0 < 545 {
                        PostMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    }
                }
                WM_LBUTTONUP => {
                    if let Some((_, a)) = self
                        .canvas
                        .as_ref()
                        .and_then(|c| c.hits.iter().find(|(r, _)| draw::inside(*r, pos)))
                        .cloned()
                    {
                        self.act(a);
                    }
                }
                WM_MOUSEMOVE => {
                    if let Some(c) = self.canvas.as_mut() {
                        let hit = |p| c.hits.iter().position(|(r, _)| draw::inside(*r, p));
                        let old = hit(c.mouse);
                        let new = hit(pos);
                        c.mouse = pos;
                        if old != new {
                            InvalidateRect(h, null(), 0);
                        }
                        SetCursor(LoadCursorW(
                            null_mut(),
                            if new.is_some() { IDC_HAND } else { IDC_ARROW },
                        ));
                    }
                }
                WM_MOUSEWHEEL => {
                    let d = if (wp >> 16) as i16 > 0 { -1 } else { 1 };
                    if self.page == Page::Quick {
                        let mut pt = POINT::default();
                        GetCursorPos(&mut pt);
                        ScreenToClient(h, &mut pt);
                        let k = usize::from(
                            pt.y as f32 / self.scale
                                >= (88 + 33 * self.visible(0).len().clamp(1, PER)) as f32,
                        );
                        self.act(Action::QuickScroll(k, d));
                    } else if !self.popup() {
                        self.act(Action::Scroll(d));
                    }
                }
                WM_KEYDOWN => self.key(wp),
                WM_DPICHANGED => {
                    let r = &*(lp as *const RECT);
                    self.scale = (wp & 0xffff) as f32 / 96.;
                    SetWindowPos(
                        h,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                _ => return None,
            }
            Some(0)
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let result = STATE.with(|s| s.try_borrow_mut().ok()?.as_mut()?.dispatch(h, msg, wp, lp));
    result.unwrap_or_else(|| unsafe { DefWindowProcW(h, msg, wp, lp) })
}
pub fn run() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let link = panel::Link::from_args()?;
        let is_panel = link.is_panel();
        let mutex = if is_panel {
            null_mut()
        } else {
            CreateMutexW(null(), 0, w!("Local\\AutoAudioSwitch.Instance"))
        };
        if !is_panel && mutex.is_null() {
            return Err(Error::from_win32());
        }
        if !is_panel && GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(HOST, null());
            if !h.is_null() {
                PostMessageW(h, OPEN, 0, 0);
            }
            CloseHandle(mutex);
            return Ok(());
        }
        let config = match Config::load() {
            Ok(c) => c,
            Err(e) => {
                system::error(&format!("无法读取 config.json，未启动。\n{e}"));
                return Ok(());
            }
        };
        let first = !crate::config::path().is_ok_and(|p| p.exists());
        let instance = GetModuleHandleW(null());
        let host_class = if is_panel { panel::UI_HOST } else { HOST };
        for name in [host_class, PANEL_CLASS] {
            if name == PANEL_CLASS && !is_panel {
                continue;
            }
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: name,
                lpfnWndProc: Some(proc),
                hIcon: system::icon(1),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_win32());
            }
        }
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            host_class,
            host_class,
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if host.is_null() {
            return Err(Error::from_win32());
        }
        OWNER.set(host);
        let hook = if is_panel {
            null_mut()
        } else {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        let mut app = App::new(host, config);
        app.link = link;
        if is_panel {
            app.start_panel();
        } else {
            if !app.tray(NIM_ADD) {
                app.timer(RETRY, 2000);
            }
            app.check_ms = if hook.is_null() { 300 } else { 5000 };
            app.focus();
            app.timer(VERIFY, app.check_ms);
        }
        STATE.with(|s| *s.borrow_mut() = Some(app));
        if !is_panel && (first || std::env::args_os().any(|s| s == "--settings")) {
            PostMessageW(host, OPEN, 0, 0);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        STATE.with(|s| {
            if let Some(mut app) = s.borrow_mut().take() {
                app.stop_panel();
                if !is_panel {
                    app.tray(NIM_DELETE);
                }
            }
        });
        DestroyWindow(host);
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::*;

    // Real Win32 message routing and timers with a hidden host. Never apply a live endpoint.
    #[test]
    fn focus_replaces_pending_switch_and_pause_cancels_it() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let instance = GetModuleHandleW(null());
            let name = w!("AutoAudioSwitch.TestHost");
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: name,
                lpfnWndProc: Some(proc),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let host = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                name,
                name,
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!host.is_null());
            let mut app = App::new(
                host,
                serde_json::from_str(include_str!("../../config.example.json")).unwrap(),
            );
            app.cfg.enabled = true;
            app.cfg.desktop_device = Some("fake-speakers".into());
            app.cfg.rules[0].device = Some("fake-headphones".into());
            app.session.focus("cs2.exe".into());

            // No AUDIO event: a pending device still gets a periodic check
            // even if registration succeeded. Never retry on each focus poll.
            app.issues.pending[0] = true;
            let now = Instant::now();
            app.verify_audio(now);
            assert_eq!(app.accent(), RED);
            assert_eq!(app.next_audio_check, now + Duration::from_secs(5));
            app.verify_audio(now + Duration::from_millis(300));
            assert_eq!(app.next_audio_check, now + Duration::from_secs(5));
            app.schedule();
            assert_eq!(app.issues.pending, [false; 2]);
            let due = app.deadline.unwrap();
            app.observe(monitor::Foreground::Ignore);
            assert_eq!(app.deadline, Some(due));
            app.session.manual[1] = true;
            app.observe(monitor::Foreground::Unavailable);
            assert!(app.deadline.is_none());
            assert!(app.session.requested(&app.cfg).is_none());
            app.observe(monitor::Foreground::App("cs2.exe".into()));
            assert!(app.deadline.is_some());
            assert!(app.session.manual[1]);
            app.session.focus("explorer.exe".into());
            app.schedule();
            assert!(app.deadline.unwrap() > due);
            app.cfg.enabled = false;
            app.schedule();
            assert!(app.deadline.is_none());
            STATE.with(|s| *s.borrow_mut() = Some(app));
            SendMessageW(host, AUDIO, 1, 0);
            SendMessageW(host, WM_TIMER, APPLY, 0);
            STATE.with(|s| {
                let app = s.borrow_mut().take().unwrap();
                assert!(app.hardware);
                assert!(app.deadline.is_none());
            });
            DestroyWindow(host);
            UnregisterClassW(name, instance);
            CoUninitialize();
        }
    }
}
