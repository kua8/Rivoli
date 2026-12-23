use crate::things::{Act, Thing};
use crate::win::*;
use crate::{Control, Kind, Spot};
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const LINK: &str = "ms-settings:sound";
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn r0(&self) -> HRESULT;
    unsafe fn r1(&self) -> HRESULT;
    unsafe fn r2(&self) -> HRESULT;
    unsafe fn r3(&self) -> HRESULT;
    unsafe fn r4(&self) -> HRESULT;
    unsafe fn r5(&self) -> HRESULT;
    unsafe fn r6(&self) -> HRESULT;
    unsafe fn r7(&self) -> HRESULT;
    unsafe fn r8(&self) -> HRESULT;
    unsafe fn r9(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
    unsafe fn set_visible(&self, id: PCWSTR, on: i32) -> HRESULT;
}

// The same thing with every call in it. The one above stops after set_visible.
#[interface("e8478600-a74b-4b3a-a96b-1fc3e796fc46")]
unsafe trait IPolicyConfigAll: IUnknown {
    unsafe fn r0(&self) -> HRESULT;
    unsafe fn r1(&self) -> HRESULT;
    unsafe fn r2(&self) -> HRESULT;
    unsafe fn r3(&self) -> HRESULT;
    unsafe fn r4(&self) -> HRESULT;
    unsafe fn r5(&self) -> HRESULT;
    unsafe fn r6(&self) -> HRESULT;
    unsafe fn r7(&self) -> HRESULT;
    unsafe fn r8(&self) -> HRESULT;
    unsafe fn r9(&self) -> HRESULT;
    unsafe fn r10(&self) -> HRESULT;
    unsafe fn r11(&self) -> HRESULT;
    unsafe fn r12(&self) -> HRESULT;
    unsafe fn r13(&self) -> HRESULT;
    unsafe fn r14(&self) -> HRESULT;
    unsafe fn r15(&self) -> HRESULT;
    unsafe fn r16(&self) -> HRESULT;
    unsafe fn r17(&self) -> HRESULT;
    unsafe fn set_mono(&self, on: i32) -> HRESULT;
    unsafe fn get_mono(&self, on: *mut i32) -> HRESULT;
}

pub fn enumerator() -> R<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(wes("MMDeviceEnumerator"))
}

fn id_of(d: &IMMDevice) -> R<String> {
    unsafe {
        let p = d.GetId().map_err(wes("GetId"))?;
        let s = p.to_string().map_err(|e| odd("device", e));
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

pub fn default_id(flow: EDataFlow, role: ERole) -> R<Option<String>> {
    match unsafe { enumerator()?.GetDefaultAudioEndpoint(flow, role) } {
        Ok(d) => id_of(&d).map(Some),
        Err(_) => Ok(None),
    }
}

pub fn volume_of(id: &str) -> R<IAudioEndpointVolume> {
    unsafe {
        let d = enumerator()?.GetDevice(&HSTRING::from(id)).map_err(|_| "That device isn't connected.")?;
        d.Activate(CLSCTX_ALL, None).map_err(wes("IAudioEndpointVolume"))
    }
}

fn name_of(id: &str) -> String {
    let read = || -> windows::core::Result<String> {
        unsafe {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = e.GetDevice(&HSTRING::from(id))?;
            Ok(d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string())
        }
    };
    read().ok().filter(|n| !n.is_empty()).unwrap_or_else(|| "Unknown device".into())
}

fn active(flow: EDataFlow) -> R<Vec<String>> {
    unsafe {
        let c = enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).map_err(wes("EnumAudioEndpoints"))?;
        let n = c.GetCount().map_err(wes("GetCount"))?;
        (0..n).map(|i| id_of(&c.Item(i).map_err(wes("Item"))?)).collect()
    }
}

fn policy() -> R<IPolicyConfig> {
    unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL) }.map_err(wes("IPolicyConfig"))
}

fn policy_all() -> R<IPolicyConfigAll> {
    unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL) }.map_err(wes("mono sound"))
}

// The mono switch has no public name. Its place is only known for this Windows and newer.
pub fn mono_works() -> bool {
    let build = reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuild").and_then(|b| b.parse::<u32>().ok());
    build.is_some_and(|b| b >= 26300) && policy_all().is_ok()
}

pub fn set_mono(on: bool) -> R<()> {
    if !mono_works() {
        return Err("This Windows version keeps the mono switch to itself.".into());
    }
    let p = policy_all()?;
    let mut now = -1;
    unsafe { p.set_mono(on as i32).ok().and_then(|_| p.get_mono(&mut now).ok()) }.map_err(wes("mono sound"))?;
    if (now == 1) != on {
        return Err("Windows didn't switch it.".into());
    }
    reg_set_dword(crate::last::AUDIO, "AccessibilityMonoMixState", on as u32)
}

pub fn sound_devices() -> R<Vec<Thing>> {
    let mut out = vec![];
    for (flow, what) in [(eRender, "Plays sound"), (eCapture, "Records")] {
        unsafe {
            let c = enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0)).map_err(wes("EnumAudioEndpoints"))?;
            for i in 0..c.GetCount().map_err(wes("GetCount"))? {
                let d = c.Item(i).map_err(wes("Item"))?;
                let off = d.GetState().map_err(wes("GetState"))? == DEVICE_STATE_DISABLED;
                let id = id_of(&d)?;
                out.push(Thing {
                    name: name_of(&id),
                    id,
                    note: format!("{what} · {}", if off { "Off" } else { "On" }),
                    act: if off { Act::SoundOn } else { Act::SoundOff },
                    also: Act::None,
                    signal: None,
                });
            }
        }
    }
    Ok(out)
}

pub fn set_sound_device(id: &str, on: bool) -> R<()> {
    unsafe { policy()?.set_visible(PCWSTR(HSTRING::from(id).as_ptr()), on as i32) }.ok().map_err(wes("sound device"))
}

fn of_default(flow: EDataFlow, f: impl Fn(&IAudioEndpointVolume) -> windows::core::Result<String>) -> R<Vec<Spot>> {
    let Some(id) = default_id(flow, eConsole)? else { return Ok(vec![]) };
    let value = f(&volume_of(&id)?).map_err(wes("volume"))?;
    Ok(vec![Spot { place: name_of(&id), part: id, value }])
}

fn device_read(flow: EDataFlow) -> R<Vec<Spot>> {
    let mut ids = vec![];
    for role in [eConsole, eMultimedia, eCommunications] {
        match default_id(flow, role)? {
            Some(id) => ids.push(id),
            None => return Ok(vec![]),
        }
    }
    Ok(vec![Spot { part: String::new(), place: String::new(), value: ids.join("|") }])
}

fn speaker_write(_: &str, v: &str) -> R<()> {
    let p = policy()?;
    for (role, id) in v.split('|').enumerate() {
        let h = HSTRING::from(id);
        unsafe { p.set_default_endpoint(PCWSTR(h.as_ptr()), role as i32) }.ok().map_err(|_| "That device isn't connected.")?;
    }
    Ok(())
}

fn device_control(flow: EDataFlow, v: &str) -> Control {
    let calls = v.rsplit('|').next().unwrap_or_default();
    let now = v.split('|').next().unwrap_or_default();
    let all = active(flow).unwrap_or_default();
    Control::Pick(all.iter().map(|id| (if id == now { v.to_string() } else { format!("{id}|{id}|{calls}") }, name_of(id))).collect())
}

pub const KINDS: [Kind; 6] = [
    Kind {
        id: "volume",
        name: "Volume",
        words: "sound audio loud quiet speaker headphones",
        link: LINK,
        ask: false,
        level: true,
        slow: false,
        admin: false,
        read: || of_default(eRender, |v| Ok(format!("{:.0}", unsafe { v.GetMasterVolumeLevelScalar() }? * 100.0))),
        write: |id, v| {
            let to = num(v)?.min(100) as f32 / 100.0;
            unsafe { volume_of(id)?.SetMasterVolumeLevelScalar(to, std::ptr::null()) }.map_err(wes("volume"))
        },
        show: crate::percent,
        control: crate::slide::<0, 100>,
    },
    Kind {
        id: "mute",
        name: "Mute",
        words: "sound audio silent off volume",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || of_default(eRender, |v| Ok(on_off(unsafe { v.GetMute() }?.as_bool()))),
        write: |id, v| unsafe { volume_of(id)?.SetMute(v == "on", std::ptr::null()) }.map_err(wes("mute")),
        show: crate::on_off_text,
        control: crate::switch,
    },
    Kind {
        id: "speaker",
        name: "Default speaker",
        words: "sound audio output device headphones headset",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || device_read(eRender),
        write: speaker_write,
        show: |v| name_of(v.split('|').next().unwrap_or_default()),
        control: |_, v| device_control(eRender, v),
    },
    Kind {
        id: "mic_volume",
        name: "Microphone volume",
        words: "mic input recording voice loud quiet",
        link: LINK,
        ask: false,
        level: true,
        slow: false,
        admin: false,
        read: || of_default(eCapture, |v| Ok(format!("{:.0}", unsafe { v.GetMasterVolumeLevelScalar() }? * 100.0))),
        write: |id, v| {
            let to = num(v)?.min(100) as f32 / 100.0;
            unsafe { volume_of(id)?.SetMasterVolumeLevelScalar(to, std::ptr::null()) }.map_err(wes("volume"))
        },
        show: crate::percent,
        control: crate::slide::<0, 100>,
    },
    Kind {
        id: "mic_mute",
        name: "Mute the microphone",
        words: "mic input silent",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || of_default(eCapture, |v| Ok(on_off(unsafe { v.GetMute() }?.as_bool()))),
        write: |id, v| unsafe { volume_of(id)?.SetMute(v == "on", std::ptr::null()) }.map_err(wes("mute")),
        show: crate::on_off_text,
        control: crate::switch,
    },
    Kind {
        id: "microphone",
        name: "Default microphone",
        words: "mic input recording voice device headset",
        link: LINK,
        ask: false,
        level: false,
        slow: false,
        admin: false,
        read: || device_read(eCapture),
        write: speaker_write,
        show: |v| name_of(v.split('|').next().unwrap_or_default()),
        control: |_, v| device_control(eCapture, v),
    },
];
