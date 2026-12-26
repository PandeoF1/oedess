//! Volume of the default output, with change notifications instead of polling.

use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{PCWSTR, Result, implement};

use crate::model::Sound;

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Notify {
    hwnd: isize,
    message: u32,
}

impl Notify {
    /// `device`: the default output itself changed, not just its level.
    fn post(&self, device: bool) {
        let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as _)), self.message, WPARAM(device as usize), LPARAM(0)) };
    }
}

impl IAudioEndpointVolumeCallback_Impl for Notify_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.post(false);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Notify_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            self.post(true);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct Audio {
    devices: IMMDeviceEnumerator,
    endpoint: Option<IAudioEndpointVolume>,
    volume_events: IAudioEndpointVolumeCallback,
}

impl Audio {
    pub fn new(hwnd: HWND, message: u32) -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device_events: IMMNotificationClient = Notify { hwnd: hwnd.0 as isize, message }.into();
            devices.RegisterEndpointNotificationCallback(&device_events)?;
            let volume_events = Notify { hwnd: hwnd.0 as isize, message }.into();
            let mut me = Self { devices, endpoint: None, volume_events };
            me.reconnect();
            Ok(me)
        }
    }

    pub fn reconnect(&mut self) {
        unsafe {
            if let Some(e) = self.endpoint.take() {
                let _ = e.UnregisterControlChangeNotify(&self.volume_events);
            }
            let device = self.devices.GetDefaultAudioEndpoint(eRender, eConsole);
            self.endpoint = device.and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)).ok();
            if let Some(e) = &self.endpoint {
                let _ = e.RegisterControlChangeNotify(&self.volume_events);
            }
        }
    }

    pub fn state(&self) -> Option<Sound> {
        let e = self.endpoint.as_ref()?;
        unsafe { Some(Sound { level: e.GetMasterVolumeLevelScalar().ok()?, muted: e.GetMute().ok()?.as_bool() }) }
    }

    pub fn set(&self, level: f32) {
        if let Some(e) = &self.endpoint {
            unsafe {
                let _ = e.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
                let _ = e.SetMute(level < 0.005, std::ptr::null());
            }
        }
    }

    pub fn toggle_mute(&self) {
        if let (Some(e), Some(s)) = (&self.endpoint, self.state()) {
            let _ = unsafe { e.SetMute(!s.muted, std::ptr::null()) };
        }
    }
}
