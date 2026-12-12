use windows::{
    Win32::{Foundation::CloseHandle, System::Threading::*, UI::WindowsAndMessaging::*},
    core::PWSTR,
};

pub enum Foreground {
    App(String),
    // A tray interaction is deliberately transparent to routing.
    Ignore,
    Unavailable,
}

pub fn foreground(panel_pid: Option<u32>) -> Foreground {
    unsafe {
        let mut pid = 0;
        let hwnd = GetForegroundWindow();
        let mut class = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut class);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        if matches!(
            class.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "MultitaskingViewFrame"
                | "XamlExplorerHostIslandWindow"
                | "TaskSwitcherWnd"
        ) {
            return Foreground::Ignore;
        }
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if Some(pid) == panel_pid {
            // Quick menus preserve the previous app. Settings behave like the desktop.
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            return if ex & WS_EX_TOOLWINDOW.0 != 0 {
                Foreground::Ignore
            } else {
                Foreground::App("AutoAudioSwitch.settings".into())
            };
        }
        if pid == std::process::id() {
            return Foreground::Ignore;
        }
        if pid == 0 {
            return Foreground::Unavailable;
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return Foreground::Unavailable;
        };
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if result.is_err() {
            return Foreground::Unavailable;
        }
        let name = String::from_utf16_lossy(&path[..len as usize]);
        match name.rsplit('\\').next() {
            Some(exe) if !exe.is_empty() => Foreground::App(exe.to_owned()),
            _ => Foreground::Unavailable,
        }
    }
}
