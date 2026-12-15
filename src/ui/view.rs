use super::{draw::*, *};
use Action::*;
pub const WIDTH: i32 = 640;
pub const HEIGHT: i32 = 614;
pub const QUICK: i32 = 362;
pub const MENU: i32 = 250;
pub const ROWS: usize = 10;
pub const PER: usize = 5;
const SPEAKER: &str = "\u{e767}";
const MIC: &str = "\u{e720}";
const PHONE: &str = "\u{e7f6}";
const CHECK: &str = "\u{e73e}";
const UP: &str = "\u{e70e}";
const DOWN: &str = "\u{e70d}";
const BACK: &str = "\u{e72b}";
const GEAR: &str = "\u{e713}";
const DEL: &str = "\u{e74d}";
const SOUND: [&str; 2] = [SPEAKER, MIC];
fn arrow(c: &mut Canvas, x: i32, y: i32, first: usize, total: usize, n: usize) {
    if first > 0 {
        c.glyph([x, y, 30, 28], UP, Scroll(-1), DIM);
    }
    if first + n < total {
        c.glyph([x + 31, y, 30, 28], DOWN, Scroll(1), DIM);
    }
}
fn control(c: &mut Canvas, r: Rect, a: Action, s: &str, missing: bool) {
    let [x, y, w, h] = r;
    let hot = c.hit(r, a);
    c.fill(r, 5, if hot { HOVER } else { 0x252931 });
    c.outline(r, 5, if hot { MINT } else { 0x515862 });
    c.text(
        [x + 10, y, w - 39, h],
        s,
        0,
        if missing { RED } else { INK },
    );
    c.text([x + w - 23, y, 20, h], DOWN, 4, DIM);
}
impl App {
    pub(super) fn visible(&self, k: usize) -> Vec<&crate::audio::Device> {
        let mut items: Vec<_> = self.audio.list[k]
            .iter()
            .filter(|d| !self.cfg.hidden.contains(&d.id))
            .collect();
        items.sort_by_key(|d| d.id != self.audio.current[k]);
        items
    }
    fn selector(&self, c: &mut Canvas, r: Rect, idx: Option<usize>, k: usize) {
        let ids = self.cfg.targets(idx);
        let mut label = "不切换".to_string();
        let mut missing = false;
        if let Some(id) = &ids[k] {
            if let Some(d) = self.audio.find(k, self.audio.target_id(k, id)) {
                label = d.name.clone();
            } else {
                missing = true;
                label = format!("离线 · {}", self.cfg.names.get(id).unwrap_or(id));
            }
        }
        control(c, r, Pick(idx, k), &label, missing);
    }
    pub(super) fn render(&self, c: &mut Canvas) {
        let accent = self.accent();
        if matches!(self.page, Page::Quick | Page::Menu) {
            let menu = self.page == Page::Menu;
            let w = if menu { MENU } else { QUICK };
            c.wave(18, 26, accent);
            c.text([52, 4, w - 60, 44], "AutoAudioSwitch", 1, INK);
            if menu {
                c.fill([27, 55, 8, 8], 4, accent);
                c.text([51, 45, 190, 28], self.status(), 0, accent);
                c.fill([12, 83, w - 24, 1], 0, EDGE);
                for (i, (symbol, s, a)) in [
                    (
                        if self.cfg.enabled {
                            "\u{e769}"
                        } else {
                            "\u{e768}"
                        },
                        if self.cfg.enabled {
                            "暂停自动切换"
                        } else {
                            "恢复自动切换"
                        },
                        Enable,
                    ),
                    (GEAR, "打开设置", Settings),
                    ("\u{e7e8}", "退出", Exit),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 90 + i as i32 * 43 + if i == 2 { 11 } else { 0 };
                    if i == 2 {
                        c.fill([12, y - 6, w - 24, 1], 0, EDGE);
                    }
                    let r = [8, y, w - 16, 42];
                    if c.hit(r, a) {
                        c.fill(r, 5, HOVER);
                    }
                    c.text([22, y, 23, 42], symbol, 3, INK);
                    c.text([57, y, w - 70, 42], s, 0, INK);
                }
                return;
            }
            let mut y = 51;
            for (k, title) in ["播放设备", "麦克风"].iter().enumerate() {
                let list = self.visible(k);
                let start = self.quick[k].min(list.len().saturating_sub(PER));
                c.fill([14, y, w - 28, 1], 0, EDGE);
                c.text([19, y, 200, 32], title, 2, DIM);
                if start > 0 {
                    c.glyph([w - 78, y + 2, 30, 27], UP, QuickScroll(k, -1), DIM);
                }
                if start + PER < list.len() {
                    c.glyph([w - 46, y + 2, 30, 27], DOWN, QuickScroll(k, 1), DIM);
                }
                y += 32;
                if list.is_empty() {
                    c.text([22, y, 290, 33], "没有可显示的设备", 0, DIM);
                    y += 33;
                }
                for d in list.iter().skip(start).take(PER) {
                    let active = d.id == self.audio.current[k];
                    let r = [10, y, w - 20, 32];
                    let hot = c.hit(r, Manual(k, d.id.clone()));
                    if active || hot {
                        c.fill(r, 5, if hot { HOVER } else { TEAL });
                    }
                    c.text(
                        [20, y, 23, 32],
                        if k == 0
                            && (d.name.contains("耳机")
                                || d.name.to_ascii_lowercase().contains("headphone"))
                        {
                            PHONE
                        } else {
                            SOUND[k]
                        },
                        3,
                        INK,
                    );
                    c.text([50, y, w - 95, 32], &d.name, 0, INK);
                    if active {
                        c.text([w - 39, y, 24, 32], CHECK, 3, MINT);
                    }
                    y += 33;
                }
                y += 5;
            }
            c.fill([14, y, w - 28, 1], 0, EDGE);
            let r = [10, y + 5, w - 20, 37];
            if c.hit(r, Settings) {
                c.fill(r, 6, HOVER);
            }
            c.text([20, y + 5, 22, 37], GEAR, 3, INK);
            c.text([50, y + 5, 220, 37], "打开设置", 0, INK);
            return;
        }
        c.fill([0, 0, WIDTH, 44], 0, 0x1e232a);
        c.wave(21, 22, MINT);
        c.text([56, 0, 250, 44], "AutoAudioSwitch", 1, INK);
        c.glyph([548, 2, 44, 40], "\u{e921}", Minimize, INK);
        c.glyph([594, 2, 44, 40], "\u{e8bb}", Close, INK);
        if self.page != Page::Main {
            c.glyph([17, 56, 36, 34], BACK, Settings, MINT);
            let mut list = vec![];
            let title = match self.page {
                Page::Pick(_, k) => {
                    list.push(("不切换".to_string(), Select(None)));
                    for d in &self.audio.list[k] {
                        list.push((d.name.clone(), Select(Some(d.id.clone()))));
                    }
                    if k == 0 {
                        "选择播放设备"
                    } else {
                        "选择麦克风"
                    }
                }
                Page::Apps => {
                    c.button([469, 56, 148, 34], "浏览 EXE 文件…", Browse, MINT);
                    for app in &self.apps {
                        list.push((app.clone(), Add(app.clone())));
                    }
                    "添加规则 · 运行中的程序"
                }
                Page::Hidden => {
                    for (k, devices) in self.audio.list.iter().enumerate() {
                        for d in devices {
                            list.push((
                                format!("{}   {}", if k == 0 { "输出" } else { "输入" }, d.name),
                                Visibility(d.id.clone()),
                            ));
                        }
                    }
                    "在托盘快捷面板显示的设备"
                }
                _ => return,
            };
            c.text([61, 55, 402, 36], title, 1, INK);
            let start = self.scroll.min(list.len().saturating_sub(ROWS));
            for (i, (label, action)) in list.iter().skip(start).take(ROWS).enumerate() {
                let checked = match (&self.page, action) {
                    (Page::Pick(idx, k), Select(id)) => {
                        self.cfg.targets(*idx)[*k]
                            .as_deref()
                            .map(|saved| self.audio.target_id(*k, saved))
                            == id.as_deref()
                    }
                    (_, Visibility(id)) => !self.cfg.hidden.contains(id),
                    _ => false,
                };
                let y = 103 + i as i32 * 45;
                let r = [22, y, 596, 41];
                let hot = c.hit(r, action.clone());
                c.fill(
                    r,
                    6,
                    if hot {
                        HOVER
                    } else if checked {
                        TEAL
                    } else {
                        PANEL
                    },
                );
                c.text([35, y, 540, 41], label, 0, INK);
                if checked {
                    c.text([582, y, 25, 41], CHECK, 3, MINT);
                }
            }
            arrow(c, 555, 566, start, list.len(), ROWS);
            c.text(
                [24, 561, 520, 36],
                &format!(
                    "{} – {}  /  {}     ·     滚轮翻阅，Esc 返回",
                    (start + 1).min(list.len()),
                    (start + ROWS).min(list.len()),
                    list.len()
                ),
                2,
                DIM,
            );
            return;
        }
        c.fill([22, 58, 596, 74], 9, TEAL);
        c.outline([22, 58, 596, 74], 9, 0x245852);
        c.fill([320, 72, 1, 46], 0, 0x37605d);
        for k in 0..2 {
            let x = 40 + k as i32 * 298;
            c.text([x, 64, 26, 61], SOUND[k], 3, MINT);
            c.text([x + 32, 67, 225, 23], ["当前输出", "当前麦克风"][k], 2, DIM);
            c.text(
                [x + 32, 89, 234, 31],
                self.audio
                    .label(k)
                    .strip_prefix("麦克风 (")
                    .and_then(|n| n.strip_suffix(')'))
                    .map(|s| s.strip_suffix(" Podcast Microphone").unwrap_or(s))
                    .unwrap_or(self.audio.label(k)),
                1,
                INK,
            );
        }
        c.text([26, 142, 102, 40], "自动切换", 1, INK);
        c.text(
            [130, 142, 420, 40],
            if self.warning.is_empty() {
                self.status()
            } else {
                &self.warning
            },
            2,
            accent,
        );
        c.toggle(570, 151, self.cfg.enabled, Enable);
        for k in 0..2 {
            let y = 191 + k as i32 * 44;
            c.text([26, y, 150, 34], ["默认输出", "默认麦克风"][k], 0, INK);
            self.selector(c, [216, y, 399, 34], None, k);
        }
        c.fill([24, 281, 592, 1], 0, EDGE);
        c.text([25, 288, 200, 42], "应用规则", 1, INK);
        let len = self.cfg.rules.len();
        if len > 1 {
            c.text(
                [128, 288, 84, 42],
                &format!("{} / {}", self.rule + 1, len),
                2,
                DIM,
            );
            arrow(c, 207, 295, self.rule, len, 1);
        }
        c.button([506, 293, 109, 32], "＋ 添加规则", Apps, MINT);
        c.fill([23, 334, 594, 92], 8, PANEL);
        c.outline([23, 334, 594, 92], 8, EDGE);
        if let Some(rule) = self.cfg.rules.get(self.rule) {
            let cs = rule.process.eq_ignore_ascii_case("cs2.exe");
            c.fill([36, 360, 41, 41], 8, if cs { 0xf9b341 } else { TEAL });
            if cs {
                c.text([42, 360, 36, 41], "CS2", 0, BG);
            } else {
                c.text([47, 360, 23, 41], "\u{e71d}", 3, MINT);
            }
            let name = if cs {
                "Counter-Strike 2"
            } else {
                rule.process
                    .get(..rule.process.len().saturating_sub(4))
                    .unwrap_or(&rule.process)
            };
            c.text([88, 350, 151, 31], name, 1, INK);
            c.text([88, 381, 151, 23], &rule.process, 2, DIM);
            c.text([239, 350, 23, 60], "\u{e72a}", 3, DIM);
            for k in 0..2 {
                let y = 344 + k as i32 * 39;
                c.text([273, y, 23, 33], [PHONE, MIC][k], 3, INK);
                self.selector(c, [301, y, 268, 33], Some(self.rule), k);
            }
            c.glyph([577, 361, 32, 38], DEL, Delete, RED);
        } else {
            c.text(
                [48, 348, 530, 60],
                "暂无规则，点击“添加规则”选择应用",
                0,
                DIM,
            );
        }
        c.text([26, 437, 160, 32], "切换延迟", 1, INK);
        for k in 0..2 {
            let x = 26 + k as i32 * 309;
            c.text([x, 473, 93, 34], ["进入应用", "离开应用"][k], 0, INK);
            c.fill([x + 97, 473, 180, 34], 5, PANEL);
            c.outline([x + 97, 473, 180, 34], 5, EDGE);
            c.glyph([x + 98, 474, 34, 32], "\u{e738}", Delay(k, -1), INK);
            c.text(
                [x + 145, 473, 97, 34],
                &format!("{} ms", [self.cfg.enter_ms, self.cfg.leave_ms][k]),
                0,
                INK,
            );
            c.glyph([x + 242, 474, 34, 32], "\u{e710}", Delay(k, 1), INK);
        }
        c.fill([24, 524, 592, 1], 0, EDGE);
        c.text([26, 535, 248, 37], "开机自启", 0, INK);
        c.toggle(570, 543, self.startup, Startup);
        c.text(
            [26, 574, 395, 28],
            "更改自动保存  ·  关闭窗口后在托盘运行",
            2,
            DIM,
        );
        if c.hit([463, 572, 152, 31], Hidden) {
            c.fill([463, 572, 152, 31], 5, HOVER);
        }
        c.text([485, 572, 130, 31], "管理托盘设备  ›", 0, MINT);
    }
}
