use crate::audio;
use crate::look::{ADVANCED, PERSONALIZE};
use crate::power::{SLEEP_IDLE, VIDEO_IDLE};
use crate::radio::radios;
use crate::win::*;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows::core::{implement, w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateEventW, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::*;

const KEYS: [&str; 5] = [r"Control Panel\Mouse", r"Control Panel\Desktop", r"Control Panel\Keyboard", PERSONALIZE, ADVANCED];
const NEW_SPEAKER: u32 = WM_APP + 1;

static TELL: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

fn tell() {
    if let Some(f) = TELL.get() {
        f();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(m, WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED | WM_POWERBROADCAST) {
        tell();
    }
    DefWindowProcW(h, m, wp, lp)
}

#[implement(IAudioEndpointVolumeCallback)]
struct Volume;
impl IAudioEndpointVolumeCallback_Impl for Volume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        tell();
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct Speakers(isize);
impl IMMNotificationClient_Impl for Speakers_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        tell();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        let _ = unsafe { PostMessageW(Some(HWND(self.0 as _)), NEW_SPEAKER, WPARAM(0), LPARAM(0)) };
        tell();
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

unsafe extern "system" fn power_mode(_: EFFECTIVE_POWER_MODE, _: *const c_void) {
    tell();
}

fn listen_to_volume() -> Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
    let v = audio::volume_of(&audio::default_id(eRender, eConsole).ok()??).ok()?;
    let cb: IAudioEndpointVolumeCallback = Volume.into();
    unsafe { v.RegisterControlChangeNotify(&cb) }.ok()?;
    Some((v, cb))
}

fn arm(k: &Key, e: HANDLE) {
    let _ = unsafe { RegNotifyChangeKeyValue(k.0, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true) };
}

fn run() -> R<()> {
    unsafe {
        let hi = GetModuleHandleW(None).map_err(wes("GetModuleHandle"))?;
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("RivoliWatch"), ..Default::default() };
        RegisterClassW(&c);
        // Windows only sends setting changes to top-level windows, so this can't be a message-only one.
        let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, c.lpszClassName, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)
            .map_err(wes("CreateWindowEx"))?;
        let _idle = RegisterPowerSettingNotification(HANDLE(h.0), &VIDEO_IDLE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _sleep = RegisterPowerSettingNotification(HANDLE(h.0), &SLEEP_IDLE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let mut mode = std::ptr::null_mut();
        let _ = PowerRegisterForEffectivePowerModeNotifications(EFFECTIVE_POWER_MODE_V2, Some(power_mode), None, &mut mode);

        let devices = audio::enumerator()?;
        let speakers: IMMNotificationClient = Speakers(h.0 as isize).into();
        let _ = devices.RegisterEndpointNotificationCallback(&speakers);
        let mut volume = listen_to_volume();

        let mut heard = vec![];
        for r in radios().unwrap_or_default() {
            let f = windows::Foundation::TypedEventHandler::new(|_, _| {
                tell();
                Ok(())
            });
            let _ = r.StateChanged(&f);
            heard.push((r, f));
        }

        let mut keys = vec![];
        let mut events = vec![];
        for path in KEYS
            .into_iter()
            .chain(crate::simple::KEYS)
            .chain(crate::apps::KEYS)
            .chain(crate::more::KEYS)
            .chain(crate::rest::KEYS)
            .chain(crate::gear::KEYS)
            .chain(crate::last::KEYS)
            .chain(crate::night::KEYS)
        {
            if let (Ok(k), Ok(e)) = (open(path, KEY_NOTIFY), CreateEventW(None, false, false, None)) {
                arm(&k, e);
                keys.push(k);
                events.push(e);
            }
        }
        // Anything that changed while this was being set up.
        tell();
        loop {
            let woke = MsgWaitForMultipleObjects(Some(&events), false, INFINITE, QS_ALLINPUT).0 as usize;
            if let (Some(k), Some(e)) = (keys.get(woke), events.get(woke)) {
                arm(k, *e);
                tell();
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == NEW_SPEAKER {
                    if let Some((v, cb)) = volume.take() {
                        let _ = v.UnregisterControlChangeNotify(&cb);
                    }
                    volume = listen_to_volume();
                }
                DispatchMessageW(&m);
            }
        }
    }
}

pub fn watch(on_change: impl Fn() + Send + Sync + 'static) {
    if TELL.set(Box::new(on_change)).is_err() {
        return;
    }
    std::thread::spawn(|| {
        crate::start_thread();
        run()
    });
}
