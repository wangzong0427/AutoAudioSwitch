use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub enabled: bool,
    pub desktop_device: Option<String>,
    pub desktop_mic: Option<String>,
    pub enter_ms: u32,
    pub leave_ms: u32,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub hidden: Vec<String>,
    #[serde(default)]
    pub names: BTreeMap<String, String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Rule {
    pub process: String,
    pub device: Option<String>,
    pub mic: Option<String>,
}
pub fn path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("config.json"))
}
impl Config {
    pub fn load() -> io::Result<Self> {
        let data = match fs::read_to_string(path()?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                include_str!("../config.example.json").to_string()
            }
            other => other?,
        };
        let mut c: Self = serde_json::from_str(data.trim_start_matches('\u{feff}'))?;
        c.enter_ms = c.enter_ms.min(10000);
        c.leave_ms = c.leave_ms.min(10000);
        Ok(c)
    }
    pub fn save(&self) -> io::Result<()> {
        let file = path()?;
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)
    }
    pub fn targets(&self, idx: Option<usize>) -> [Option<String>; 2] {
        if let Some(r) = idx.and_then(|i| self.rules.get(i)) {
            [r.device.clone(), r.mic.clone()]
        } else {
            [self.desktop_device.clone(), self.desktop_mic.clone()]
        }
    }
}
