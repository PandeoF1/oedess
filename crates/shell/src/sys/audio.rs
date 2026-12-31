//! Volume of the default output, with change notifications instead of polling.

use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, PCWSTR, Result, implement};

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

/// What one program is playing: its own volume, and how loud it is right now.
pub struct Voice {
    volumes: Vec<ISimpleAudioVolume>,
    meters: Vec<IAudioMeterInformation>,
}

impl Voice {
    pub fn volume(&self) -> Option<f32> {
        let v = self.volumes.first()?;
        unsafe { Some(if v.GetMute().ok()?.as_bool() { 0.0 } else { v.GetMasterVolume().ok()? }) }
    }

    pub fn set(&self, level: f32) {
        for v in &self.volumes {
            unsafe {
                let _ = v.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null());
                let _ = v.SetMute(level < 0.005, std::ptr::null());
            }
        }
    }

    pub fn mute(&self, on: bool) {
        for v in &self.volumes {
            let _ = unsafe { v.SetMute(on, std::ptr::null()) };
        }
    }

    pub fn muted(&self) -> bool {
        self.volumes.iter().any(|v| unsafe { v.GetMute() }.is_ok_and(|m| m.as_bool()))
    }

    pub fn peak(&self) -> f32 {
        self.meters.iter().filter_map(|m| unsafe { m.GetPeakValue() }.ok()).fold(0.0, f32::max)
    }
}

/// How high a bar stands for `peak`, against the loudest of late, which it keeps up to date. A player turned down to 15 % peaks at
/// 0.003 of what the output can do: only next to nothing is silence.
pub fn swell(peak: f32, loud: &mut f32) -> f32 {
    *loud = peak.max(*loud * 0.992).max(0.0004);
    (peak / *loud).powf(2.2)
}

/// What plays our own music, `spotify/soloist.rs` or `spotify/hidden.rs`, goes by this name.
const OURS: &str = "soloist";

/// The program a sound comes from. The web player of ours is a component that others use as well: it is known by who started it.
fn heard(pid: u32) -> Option<String> {
    let name = |pid| super::apps::exe_of(pid).and_then(|p| Some(p.file_stem()?.to_string_lossy().into_owned()));
    let own = name(pid)?;
    let ours = own.eq_ignore_ascii_case("msedgewebview2")
        && super::apps::parent_of(pid).and_then(name).is_some_and(|p| p.to_lowercase().starts_with("oedess"));
    Some(if ours { OURS.into() } else { own })
}

/// Whether the sound of `program` is that of `source`, as the shell calls the player.
fn speaks_for(program: &str, source: &str) -> bool {
    let source = source.to_lowercase();
    // Firefox goes by a number.
    let source = if source.starts_with("308046b0af4a39cb") { "firefox".into() } else { source };
    // Our own music comes out of another program. See `heard`.
    let source = if source.contains("oedess") { OURS.into() } else { source };
    !program.is_empty() && source.contains(&program.to_lowercase())
}

pub struct Audio {
    devices: IMMDeviceEnumerator,
    endpoint: Option<IAudioEndpointVolume>,
    volume_events: IAudioEndpointVolumeCallback,
    /// Windows calls it without holding on to it: it has to live for as long as it is registered.
    device_events: IMMNotificationClient,
}

impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            let _ = self.devices.UnregisterEndpointNotificationCallback(&self.device_events);
            if let Some(e) = &self.endpoint {
                let _ = e.UnregisterControlChangeNotify(&self.volume_events);
            }
        }
    }
}

impl Audio {
    pub fn new(hwnd: HWND, message: u32) -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device_events: IMMNotificationClient = Notify { hwnd: hwnd.0 as isize, message }.into();
            devices.RegisterEndpointNotificationCallback(&device_events)?;
            let volume_events = Notify { hwnd: hwnd.0 as isize, message }.into();
            let mut me = Self { devices, endpoint: None, volume_events, device_events };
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

    /// The sound of a player. If nothing says which one it is, that of the only program one can hear.
    pub fn voice(&self, source: &str) -> Option<Voice> {
        let mut all: Vec<(String, bool, IAudioSessionControl2)> = Vec::new();
        unsafe {
            let device = self.devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let list = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok()?.GetSessionEnumerator().ok()?;
            for i in 0..list.GetCount().ok()? {
                let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let pid = s.GetProcessId().unwrap_or(0);
                let Some(name) = (pid != 0).then(|| heard(pid)).flatten() else { continue };
                all.push((name, s.GetState().is_ok_and(|s| s == AudioSessionStateActive), s));
            }
        }
        let mut mine: Vec<&(String, bool, IAudioSessionControl2)> = all.iter().filter(|a| speaks_for(&a.0, source)).collect();
        if mine.is_empty() && source.starts_with("Microsoft.AutoGenerated") {
            // A program that was started from a shortcut goes by a number: ours too.
            mine = all.iter().filter(|a| a.1 && a.0 == OURS).collect();
        }
        if mine.is_empty() {
            mine = all.iter().filter(|a| a.1).collect();
            if mine.iter().any(|a| a.0 != mine[0].0) {
                return None;
            }
        }
        // Those that are silent for now have volumes too, but not one to go by.
        mine.sort_by_key(|a| !a.1);
        let volumes: Vec<_> = mine.iter().filter_map(|a| a.2.cast().ok()).collect();
        let meters = mine.iter().filter_map(|a| a.2.cast().ok()).collect();
        (!volumes.is_empty()).then_some(Voice { volumes, meters })
    }

    /// The programs that hear or speak right now, through any device, and their sound there.
    pub fn users(&self, listening: bool) -> Vec<(std::path::PathBuf, Voice)> {
        let mut all: Vec<(std::path::PathBuf, Voice)> = Vec::new();
        let mut each = || -> Result<()> {
            unsafe {
                let ends = self.devices.EnumAudioEndpoints(if listening { eCapture } else { eRender }, DEVICE_STATE_ACTIVE)?;
                for i in 0..ends.GetCount()? {
                    let list = ends.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None));
                    let Ok(list) = list.and_then(|m| m.GetSessionEnumerator()) else { continue };
                    for n in 0..list.GetCount()? {
                        let Ok(s) = list.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                        if s.GetState().is_ok_and(|s| s != AudioSessionStateActive) {
                            continue;
                        }
                        let pid = s.GetProcessId().unwrap_or(0);
                        let Some(exe) = (pid != 0).then(|| super::apps::exe_of(pid)).flatten() else { continue };
                        let Ok(volume) = s.cast::<ISimpleAudioVolume>() else { continue };
                        match all.iter_mut().find(|a| a.0 == exe) {
                            Some(a) => a.1.volumes.push(volume),
                            None => all.push((exe, Voice { volumes: vec![volume], meters: Vec::new() })),
                        }
                    }
                }
            }
            Ok(())
        };
        let _ = each();
        all
    }

    pub fn toggle_mute(&self) {
        if let (Some(e), Some(s)) = (&self.endpoint, self.state()) {
            let _ = unsafe { e.SetMute(!s.muted, std::ptr::null()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::speaks_for;

    #[test]
    fn players_are_recognised_by_their_sound() {
        assert!(speaks_for("Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(speaks_for("Spotify", "Spotify.exe"));
        assert!(speaks_for("firefox", "308046B0AF4A39CB"));
        assert!(speaks_for("soloist", "oedess.exe"));
        assert!(!speaks_for("discord", "Spotify.exe") && !speaks_for("", "Spotify.exe"));
        // The web player of somebody else is not ours.
        assert!(!speaks_for("msedgewebview2", "oedess.exe"));
    }

    #[test]
    fn the_bars_move_however_low_the_volume() {
        // Heard from a player at 15 %.
        let low = [0.00300, 0.00284, 0.00327, 0.00245, 0.00209, 0.00233, 0.00274, 0.00345, 0.00361, 0.00341];
        let heights = |k: f32| {
            let mut loud = 0.0;
            low.map(|p| super::swell(p * k, &mut loud))
        };
        let (quiet, full) = (heights(1.0), heights(200.0));
        assert!(quiet.iter().zip(full).all(|(a, b)| (a - b).abs() < 0.01), "{quiet:?} {full:?}");
        assert!(quiet.iter().any(|h| *h > 0.95) && quiet.iter().any(|h| *h < 0.5));
        assert_eq!(super::swell(0.0, &mut 0.0), 0.0);
        assert!(super::swell(0.00001, &mut 0.0) < 0.01);
    }

    #[test]
    fn a_process_knows_its_parent() {
        let mut child =
            std::process::Command::new("ping").args(["-n", "3", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert_eq!(crate::sys::apps::parent_of(child.id()), Some(std::process::id()));
        assert_eq!(super::heard(child.id()).map(|n| n.to_lowercase()), Some("ping".into()));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    #[ignore = "needs our music to be playing"]
    fn our_music_is_heard_among_others() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let a = super::Audio::new(Default::default(), 0).unwrap();
        for source in ["oedess.exe", "Microsoft.AutoGenerated.{0}"] {
            let v = a.voice(source).expect("no voice");
            let peaks: Vec<f32> = (0..30)
                .map(|_| {
                    std::thread::sleep(std::time::Duration::from_millis(66));
                    v.peak()
                })
                .collect();
            println!("{source}: {} meters, {peaks:.5?}, volume {:?}", v.meters.len(), v.volume());
            assert!(peaks.iter().any(|p| *p > 0.0));
        }
    }
}
