use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Diagnostics::ToolHelp::*, Registry::*},
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|x| *x == 0).unwrap_or(buf.len())])
}
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const KEY: *const u16 = w!("AutoAudioSwitch");
pub fn startup() -> bool {
    unsafe {
        let mut size = 0;
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            KEY,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        ) == 0
    }
}
pub fn set_startup(on: bool) -> io::Result<()> {
    let value = wide(&format!("\"{}\"", std::env::current_exe()?.display()));
    unsafe {
        let status = if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                KEY,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, KEY)
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as _));
        }
    }
    Ok(())
}
pub fn browse(owner: HWND) -> Option<String> {
    let mut file = vec![0; 32768];
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: owner,
        lpstrFilter: w!("应用程序 (*.exe)\0*.exe\0"),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as _,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    unsafe { (GetOpenFileNameW(&mut dlg) != 0).then(|| text(&file)) }
}
pub fn apps(parent: Option<u32>) -> Vec<String> {
    let mut names = vec![];
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot != INVALID_HANDLE_VALUE {
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as _,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snapshot, &mut entry);
            while ok != 0 {
                let name = text(&entry.szExeFile);
                if entry.th32ProcessID != std::process::id()
                    && Some(entry.th32ProcessID) != parent
                    && name.to_lowercase().ends_with(".exe")
                {
                    names.push(name);
                }
                ok = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
    }
    names.sort_by_cached_key(|x| x.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}
pub fn error(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            w!("AutoAudioSwitch"),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub fn icon(n: usize) -> HICON {
    unsafe {
        LoadIconW(
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
            n as _,
        )
    }
}
