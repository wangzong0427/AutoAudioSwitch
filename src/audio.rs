use std::collections::BTreeMap;
use windows::{
    Win32::{
        Foundation::{ERROR_NOT_FOUND, PROPERTYKEY},
        Media::Audio::*,
        System::Com::{StructuredStorage::*, *},
    },
    core::*,
};

#[derive(Clone, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
}
#[derive(Default)]
pub struct Audio {
    pub list: [Vec<Device>; 2],
    pub current: [String; 2],
    replacements: [BTreeMap<String, String>; 2],
}
const FLOWS: [EDataFlow; 2] = [eRender, eCapture];
const FRIENDLY: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
fn owned(s: PWSTR) -> String {
    unsafe {
        let v = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0.cast()));
        v
    }
}
fn name(d: &IMMDevice) -> Result<String> {
    unsafe {
        let store = d.OpenPropertyStore(STGM_READ)?;
        let mut value = store.GetValue(&FRIENDLY)?;
        let s = PropVariantToStringAlloc(&value).map(owned);
        PropVariantClear(&mut value)?;
        s
    }
}
fn default_id(api: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<String> {
    unsafe { Ok(owned(api.GetDefaultAudioEndpoint(flow, role)?.GetId()?)) }
}
fn open() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) }
}

// An unplugged or disabled endpoint still owns its ID. Only a removed endpoint
// can be replaced, and only by a single exact name match in the same flow.
fn replacements(
    devices: &[Device],
    names: &BTreeMap<String, String>,
    removed: impl Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    for (id, name) in names {
        if name.trim().is_empty() || devices.iter().any(|d| d.id == *id) {
            continue;
        }
        let mut candidates = devices.iter().filter(|d| d.name == *name);
        if let Some(device) = candidates.next()
            && candidates.next().is_none()
            && removed(id)
        {
            result.insert(id.clone(), device.id.clone());
        }
    }
    result
}
impl Audio {
    pub fn read(names: &BTreeMap<String, String>) -> Result<Self> {
        let api = open()?;
        let mut a = Self::default();
        unsafe {
            for (k, flow) in FLOWS.iter().copied().enumerate() {
                a.current[k] = default_id(&api, flow, eConsole).unwrap_or_default();
                let devices = api.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
                let count = devices.GetCount()?;
                let mut names_complete = true;
                for i in 0..count {
                    let Ok(d) = devices.Item(i) else { continue };
                    let Ok(id) = d.GetId().map(owned) else {
                        continue;
                    };
                    let name = name(&d).unwrap_or_default();
                    let name = if name.trim().is_empty() {
                        names_complete = false;
                        id.clone()
                    } else {
                        name
                    };
                    a.list[k].push(Device { id, name });
                }
                a.list[k].sort_by(|a, b| a.name.cmp(&b.name));
                if names_complete && a.list[k].len() == count as usize {
                    a.replacements[k] = replacements(&a.list[k], names, |id| {
                        api.GetDevice(&HSTRING::from(id))
                            .is_err_and(|e| e.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0))
                    });
                }
            }
        }
        Ok(a)
    }
    pub fn find(&self, k: usize, id: &str) -> Option<&Device> {
        self.list[k].iter().find(|d| d.id == id)
    }
    pub fn target_id<'a>(&'a self, k: usize, id: &'a str) -> &'a str {
        self.replacements[k].get(id).map_or(id, String::as_str)
    }
    pub fn label(&self, k: usize) -> &str {
        self.find(k, &self.current[k])
            .map_or("无可用设备", |d| d.name.as_str())
    }
}

// Undocumented IPolicyConfig: preserve 10 slots between IUnknown and SetDefaultEndpoint.
// https://github.com/LizardByte/Sunshine/blob/master/src/platform/windows/PolicyConfig.h
windows_core::imp::define_interface!(Policy, PolicyVtbl, 0xf8679f50_850a_41cf_9c72_430f290290c8);
#[repr(C)]
pub struct PolicyVtbl {
    base: IUnknown_Vtbl,
    reserved: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
fn policy() -> Result<Policy> {
    unsafe {
        CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_INPROC_SERVER,
        )
    }
}
pub fn switch(k: usize, id: &str) -> Result<()> {
    let api = open()?;
    let flow = FLOWS[k];
    let h = HSTRING::from(id);
    unsafe {
        let d = api.GetDevice(&h)?;
        let endpoint: IMMEndpoint = d.cast()?;
        if endpoint.GetDataFlow()? != flow || d.GetState()? != DEVICE_STATE_ACTIVE {
            return Err(Error::from_hresult(HRESULT(0x80070490u32 as i32)));
        }
        let p = policy()?;
        set_roles(
            id,
            |role| default_id(&api, flow, role),
            |role| (p.vtable().set)(p.as_raw(), PCWSTR(h.as_ptr()), role).ok(),
        )?;
    }
    Ok(())
}

fn set_roles(
    id: &str,
    read: impl Fn(ERole) -> Result<String>,
    mut set: impl FnMut(ERole) -> Result<()>,
) -> Result<()> {
    for role in [eConsole, eMultimedia] {
        if read(role).as_deref() != Ok(id) {
            set(role)?;
        }
    }
    for role in [eConsole, eMultimedia] {
        if read(role)? != id {
            return Err(Error::new(
                HRESULT(0x80004005u32 as i32),
                "系统未采用所选设备",
            ));
        }
    }
    Ok(())
}
#[implement(IMMNotificationClient)]
struct Callback(usize);
impl Callback_Impl {
    fn notify(&self, hardware: bool) -> Result<()> {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                self.0 as _,
                crate::ui::AUDIO,
                hardware as usize,
                0,
            );
        }
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Callback_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.notify(true)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.notify(true)
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.notify(true)
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.notify(false)
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if key == &FRIENDLY {
            self.notify(false)
        } else {
            Ok(())
        }
    }
}
pub struct Watch(IMMDeviceEnumerator, IMMNotificationClient);
impl Watch {
    pub fn new(hwnd: usize) -> Result<Self> {
        let api = open()?;
        let cb: IMMNotificationClient = Callback(hwnd).into();
        unsafe {
            api.RegisterEndpointNotificationCallback(&cb)?;
        }
        Ok(Self(api, cb))
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.UnregisterEndpointNotificationCallback(&self.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removed_device_requires_a_unique_exact_match_in_its_flow() {
        let names = BTreeMap::from([("old".into(), "USB Mic".into())]);
        let mut audio = Audio::default();
        let devices = &mut audio.list[1];
        devices.push(Device {
            id: "new".into(),
            name: "USB Mic".into(),
        });
        devices.push(Device {
            id: "other".into(),
            name: "USB Mic 2".into(),
        });
        assert!(replacements(devices, &names, |_| false).is_empty());
        audio.replacements[1] = replacements(devices, &names, |_| true);
        assert_eq!(audio.target_id(1, "old"), "new");
        assert_eq!(audio.target_id(0, "old"), "old");
        assert!(audio.find(1, "old").is_none());
        audio.list[1][1].name = "USB Mic".into();
        assert!(replacements(&audio.list[1], &names, |_| true).is_empty());
    }
    #[test]
    fn saved_id_wins_even_if_device_was_renamed() {
        let names = BTreeMap::from([("saved".into(), "Speakers".into())]);
        let devices = [
            Device {
                id: "saved".into(),
                name: "Renamed".into(),
            },
            Device {
                id: "other".into(),
                name: "Speakers".into(),
            },
        ];
        assert!(replacements(&devices, &names, |_| panic!("ID is active")).is_empty());
    }
    #[test]
    fn skip_current_and_leave_communications_untouched() {
        use std::cell::RefCell;
        let endpoints = RefCell::new(["new".to_string(), "old".to_string(), "call".to_string()]);
        let mut changes = vec![];
        set_roles(
            "new",
            |r| Ok(endpoints.borrow()[r.0 as usize].clone()),
            |r| {
                changes.push(r.0);
                endpoints.borrow_mut()[r.0 as usize] = "new".into();
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(changes, [1]);
        assert_eq!(endpoints.borrow()[2], "call");
    }
    #[test]
    fn detect_ignored_switch() {
        assert!(set_roles("new", |_| Ok("old".into()), |_| Ok(())).is_err());
    }
    #[test]
    fn read_only_endpoints() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let a = Audio::read(&BTreeMap::new()).unwrap();
        for k in 0..2 {
            println!("{} devices: {}", a.list[k].len(), a.label(k));
            for d in &a.list[k] {
                assert!(!d.name.is_empty() && !d.id.is_empty());
            }
        }
        drop(policy().unwrap());
        drop(Watch::new(0).unwrap());
        unsafe {
            CoUninitialize();
        }
    }
}
