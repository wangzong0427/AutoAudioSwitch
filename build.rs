use std::{env, fs, path::PathBuf, process::Command};
// Generate several resolutions from the same five rounded waveform bars.
fn icon(color: u32) -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 48, 64];
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = vec![];
    for n in sizes {
        let mask = n.div_ceil(32) * 4 * n;
        let len = 40 + n * n * 4 + mask;
        out.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((len as u32).to_le_bytes());
        out.extend(((6 + sizes.len() * 16 + data.len()) as u32).to_le_bytes());
        for v in [40, n as u32, 2 * n as u32, 0x200001, 0, 0, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        for y in 0..n {
            for x in 0..n {
                let mut inside = 0;
                for a in 0..4 {
                    for b in 0..4 {
                        let xx = (x as f32 + (a as f32 + 0.5) / 4.) * 16. / n as f32;
                        let yy = ((y as f32 + (b as f32 + 0.5) / 4.) * 16. / n as f32 - 8.).abs();
                        if [1., 3.5, 6., 3.5, 1.].iter().enumerate().any(|(i, h)| {
                            (xx - 2. - 3. * i as f32).powi(2) + (yy - h).max(0.).powi(2) <= 1.1
                        }) {
                            inside += 1;
                        }
                    }
                }
                data.extend((color | ((inside * 255u32 / 16) << 24)).to_le_bytes());
            }
        }
        data.resize(data.len() + mask, 0);
    }
    out.extend(data);
    out
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut rc = String::new();
    for (i, color) in [0x40e6c1, 0xffb624, 0xff6868].into_iter().enumerate() {
        fs::write(dir.join(format!("{i}.ico")), icon(color)).unwrap();
        rc.push_str(&format!("{} ICON \"{i}.ico\"\r\n", i + 1));
    }
    fs::write(dir.join("icon.rc"), rc).unwrap();
    let bins = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let tool = fs::read_dir(bins)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    assert!(
        Command::new(tool)
            .current_dir(&dir)
            .args(["/nologo", "icon.rc"])
            .status()
            .expect("Windows SDK rc.exe")
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bin=auto-audio-switch={}",
        dir.join("icon.res").display()
    );
}
