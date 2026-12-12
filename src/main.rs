#![windows_subsystem = "windows"]
mod audio;
mod config;
mod monitor;
mod rules;
mod ui;

use windows::Win32::System::Com::*;

fn main() -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = ui::run();
        if let Err(e) = &result {
            ui::report_error(&format!("启动失败：{e}"));
        }
        CoUninitialize();
        result
    }
}
