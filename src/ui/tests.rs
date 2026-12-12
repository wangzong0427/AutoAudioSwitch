use super::*;
use windows::Win32::System::Com::*;
#[test]
fn reconnect_does_not_clear_other_endpoint_failure() {
    let mut issues = AudioIssues {
        failed: [Some(windows::core::HRESULT(-1)), None],
        missing: [false, true],
        ..Default::default()
    };
    assert!(issues.message().contains("输出切换失败"));
    assert!(issues.message().contains("麦克风已离线"));
    issues.missing[1] = false;
    assert!(issues.message().contains("输出切换失败"));
    assert!(!issues.message().contains("离线"));
    issues.failed[0] = None;
    assert!(issues.message().is_empty());
}
#[test]
fn render_views() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let mut app = App::new(
            null_mut(),
            serde_json::from_str(include_str!("../../config.example.json")).unwrap(),
        );
        app.cfg.desktop_device = Some(app.audio.current[0].clone());
        app.cfg.desktop_mic = Some(app.audio.current[1].clone());
        app.cfg.rules[0].device = app.audio.list[0]
            .iter()
            .find(|d| d.name.contains("Razer"))
            .map(|d| d.id.clone());
        app.cfg.enabled = true;
        let mut c = Canvas::new().unwrap();
        for (page, name) in [
            (Page::Main, "settings"),
            (Page::Quick, "quick"),
            (Page::Menu, "menu"),
            (Page::Pick(None, 1), "mic"),
            (Page::Hidden, "visibility"),
            (Page::Apps, "apps"),
        ] {
            app.page = page;
            if page == Page::Menu {
                app.cfg.enabled = false;
            }
            for scale in [1., 1.5] {
                let (w, h) = app.size();
                let (w, h) = (
                    (w as f32 * scale).ceil() as i32,
                    (h as f32 * scale).ceil() as i32,
                );
                let dc = CreateCompatibleDC(null_mut());
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: 40,
                        biWidth: w,
                        biHeight: h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits = null_mut();
                let bm = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                assert!(!bits.is_null());
                let orig = SelectObject(dc, bm);
                c.begin(dc, w, h, scale).unwrap();
                app.render(&mut c);
                c.end().unwrap();
                GdiFlush();
                assert!(!c.hits.is_empty());
                for ([x, y, rw, rh], _) in &c.hits {
                    assert!(
                        *x >= 0 && *y >= 0 && x + rw <= app.size().0 && y + rh <= app.size().1,
                        "control outside {name}"
                    );
                }
                let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                assert!(pixels.chunks_exact(4).any(|v| v[1] > 200));
                if std::env::var_os("AAS_PREVIEW").is_some() {
                    let mut image = b"BM".to_vec();
                    for n in [
                        54 + w * h * 4,
                        0,
                        54,
                        40,
                        w,
                        h,
                        0x200001,
                        0,
                        w * h * 4,
                        0,
                        0,
                        0,
                        0,
                    ] {
                        image.extend(n.to_le_bytes());
                    }
                    image.extend(pixels);
                    std::fs::write(format!("target/{name}-{scale}.bmp"), image).unwrap();
                }
                SelectObject(dc, orig);
                DeleteObject(bm);
                DeleteDC(dc);
            }
        }
        drop(c);
        drop(app);
        CoUninitialize();
    }
}
