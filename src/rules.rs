use crate::config::Config;

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub ids: [Option<String>; 2],
    pub delay: u32,
}
pub fn plan(c: &Config, exe: &str) -> Option<Plan> {
    if !c.enabled || exe.is_empty() {
        return None;
    }
    let idx = c
        .rules
        .iter()
        .position(|r| r.process.eq_ignore_ascii_case(exe));
    let ids = c.targets(idx);
    Some(Plan {
        ids,
        delay: if idx.is_some() {
            c.enter_ms
        } else {
            c.leave_ms
        },
    })
}

#[derive(Default)]
pub struct Session {
    pub exe: String,
    pub manual: [bool; 2],
    unavailable: bool,
}
impl Session {
    pub fn suspend(&mut self) -> bool {
        !std::mem::replace(&mut self.unavailable, true)
    }
    pub fn focus(&mut self, name: String) -> bool {
        if name.is_empty() {
            return self.suspend();
        }
        let resumed = std::mem::take(&mut self.unavailable);
        if name.eq_ignore_ascii_case(&self.exe) {
            return resumed;
        }
        self.exe = name;
        self.manual = [false; 2];
        true
    }
    pub fn requested(&self, c: &Config) -> Option<Plan> {
        if self.unavailable {
            return None;
        }
        let mut p = plan(c, &self.exe)?;
        for (id, manual) in p.ids.iter_mut().zip(self.manual) {
            if manual {
                *id = None;
            }
        }
        Some(p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Config {
        let mut c: Config = serde_json::from_str(include_str!("../config.example.json")).unwrap();
        c.enabled = true;
        c.desktop_device = Some("speaker".into());
        c.desktop_mic = Some("desk".into());
        c.rules[0].device = Some("phones".into());
        c
    }
    #[test]
    fn disabled_and_unknown() {
        let mut c = example();
        assert!(plan(&c, "").is_none());
        c.enabled = false;
        assert!(plan(&c, "cs2.exe").is_none());
    }
    #[test]
    fn game_and_desktop() {
        let c = example();
        assert_eq!(
            plan(&c, "CS2.EXE").unwrap(),
            Plan {
                ids: [Some("phones".into()), None],
                delay: 200
            }
        );
        assert_eq!(
            plan(&c, "explorer.exe").unwrap(),
            Plan {
                ids: [Some("speaker".into()), Some("desk".into())],
                delay: 800
            }
        );
    }
    #[test]
    fn mic_only() {
        let mut c = example();
        c.rules[0].device = None;
        c.rules[0].mic = Some("usb".into());
        assert_eq!(plan(&c, "cs2.exe").unwrap().ids, [None, Some("usb".into())]);
    }
    #[test]
    fn manual_until_next_app() {
        let c = example();
        let mut s = Session::default();
        s.focus("explorer.exe".into());
        s.manual[0] = true;
        assert!(!s.focus("EXPLORER.EXE".into()));
        assert_eq!(s.requested(&c).unwrap().ids, [None, Some("desk".into())]);
        assert!(s.focus("cs2.exe".into()));
        assert!(!s.manual[0]);
    }
}
