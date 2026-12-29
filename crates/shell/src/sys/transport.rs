//! What this program plays, as Windows wants to know it: then the keys of the keyboard, the lock screen and our own bar all have it.

use oedess_core::spotify::{Now, Status};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls as Controls, SystemMediaTransportControlsButton as Key,
    SystemMediaTransportControlsTimelineProperties as Timeline,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop as Interop;
use windows::core::{HSTRING, Result, factory};

use super::spotify::{Tell, Told, now};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Play,
    Pause,
    Next,
    Previous,
    /// Milliseconds.
    Seek(f64),
}

pub struct Transport {
    controls: Controls,
    /// What was said last. The covers, the names and the rest are not worth repeating each time.
    song: String,
    status: Status,
    at: (f64, f64),
}

impl Transport {
    pub fn new(window: HWND, tell: &Tell) -> Result<Self> {
        let controls: Controls = unsafe { factory::<Controls, Interop>()?.GetForWindow(window)? };
        let t = tell.clone();
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
                let b = match e.ok()?.Button()? {
                    Key::Play => Button::Play,
                    Key::Pause | Key::Stop => Button::Pause,
                    Key::Next => Button::Next,
                    Key::Previous => Button::Previous,
                    _ => return Ok(()),
                };
                t.say(Told::Button(b));
                Ok(())
            },
        ))?;
        let t = tell.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_, e: windows::core::Ref<windows::Media::PlaybackPositionChangeRequestedEventArgs>| {
                t.say(Told::Button(Button::Seek(e.ok()?.RequestedPlaybackPosition()?.Duration as f64 / 1e4)));
                Ok(())
            },
        ))?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsEnabled(false)?;
        Ok(Self { controls, song: String::new(), status: Status::Idle, at: (0.0, 0.0) })
    }

    /// Says what plays. What plays on a phone is not ours to announce.
    pub fn tell(&mut self, n: &Now) -> Result<()> {
        let song = n.song.as_ref().filter(|_| n.here);
        let uri = song.map_or("", |s| s.uri.as_str());
        if uri != self.song {
            self.song = uri.into();
            self.status = Status::Idle;
            self.controls.SetIsEnabled(song.is_some())?;
            let d = self.controls.DisplayUpdater()?;
            d.ClearAll()?;
            if let Some(s) = song {
                d.SetType(MediaPlaybackType::Music)?;
                let m = d.MusicProperties()?;
                m.SetTitle(&HSTRING::from(&s.name))?;
                m.SetArtist(&HSTRING::from(s.by()))?;
                m.SetAlbumTitle(&HSTRING::from(&s.album.name))?;
                if let Ok(u) = Uri::CreateUri(&HSTRING::from(&s.cover.medium)) {
                    d.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&u)?)?;
                }
            }
            d.Update()?;
        }
        let Some(s) = song else { return Ok(()) };
        if n.status != self.status {
            self.status = n.status;
            self.controls.SetPlaybackStatus(match n.status {
                Status::Playing | Status::Buffering => MediaPlaybackStatus::Playing,
                Status::Paused => MediaPlaybackStatus::Paused,
                Status::Idle => MediaPlaybackStatus::Stopped,
            })?;
        }
        // It counts by itself between two of these.
        let at = (n.position.ms, n.position.at);
        if at != self.at {
            self.at = at;
            let span = |ms: f64| TimeSpan { Duration: (ms * 1e4) as i64 };
            let t = Timeline::new()?;
            t.SetStartTime(span(0.0))?;
            t.SetMinSeekTime(span(0.0))?;
            t.SetEndTime(span(s.ms as f64))?;
            t.SetMaxSeekTime(span(s.ms as f64))?;
            t.SetPosition(span(n.ms(now())))?;
            self.controls.UpdateTimelineProperties(&t)?;
        }
        Ok(())
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.controls.SetIsEnabled(false);
    }
}
