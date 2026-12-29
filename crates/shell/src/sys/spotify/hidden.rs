//! The player that Spotify makes for web pages, in a page that nobody sees. All it wants is the account: no download, no key, and
//! no device to choose. It weighs what a browser weighs, so it is only there while there is something to play.
//!
//! It lives on the thread of the window, whose messages it needs.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use oedess_core::json::Json;
use oedess_core::spotify as says;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE;
use windows::core::{Error, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

use super::soloist::{DEVICE, Engine};
use super::{Tell, Told, now};
use crate::sys::local_dir;

/// Protected music only plays on a page that has an address. This one leads to a folder of ours, and to nowhere else.
const PAGE: PCWSTR = w!("https://player.oedess.example/player.html");
const HOST: PCWSTR = w!("player.oedess.example");
/// We tell Windows what plays ourselves, and nobody will ever click on this page.
///
/// A browser keeps sites apart in processes of their own. There is only one here, Spotify's: together they weigh less. What unlocks
/// protected music stays apart whatever one asks, and weighs as much as the rest; `--disable-component-update` would do away with it,
/// and with the music.
const HOW: &str = "--autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding \
                   --in-process-gpu --disable-gpu --renderer-process-limit=1 --disable-site-isolation-trials \
                   --js-flags=--optimize-for-size --enable-features=NetworkServiceInProcess2 \
                   --disable-features=HardwareMediaKeyHandling,MediaSessionService,AudioServiceOutOfProcess,IsolateOrigins,site-per-process";

fn dir() -> PathBuf {
    local_dir().join("player")
}

/// What the browser has kept.
pub fn forget() {
    std::thread::spawn(|| {
        // One that has just been closed may still hold it for a moment.
        for _ in 0..20 {
            if std::fs::remove_dir_all(dir()).is_ok() || !dir().exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    });
}

#[derive(Default)]
struct Inside {
    control: Option<ICoreWebView2Controller>,
    /// Nobody wants it any more: it may still have been on its way.
    gone: bool,
}

pub struct Hidden(Rc<RefCell<Inside>>);

impl Hidden {
    pub fn start(volume: u32, tell: Tell) -> Self {
        Self::open(include_str!("player.html"), HOW, volume, tell)
    }

    fn open(page: &str, how: &str, volume: u32, tell: Tell) -> Self {
        let me = Self(Rc::default());
        if let Err(e) = begin(&me.0, page, how, volume, &tell) {
            broken(&tell, &e);
        }
        me
    }

    /// One that never says anything, for tests that must not go any further than this computer.
    #[cfg(test)]
    pub fn mute() -> Self {
        Self(Rc::default())
    }

    fn post(&self, what: &str) -> bool {
        let view = self.0.borrow().control.as_ref().and_then(|c| unsafe { c.CoreWebView2() }.ok());
        view.is_some_and(|v| unsafe { v.PostWebMessageAsJson(&HSTRING::from(what)) }.is_ok())
    }

    /// An order, as Soloist would take it. Returns whether it was there to hear it.
    pub fn say(&self, what: &str) -> bool {
        self.post(what)
    }

    pub fn key(&self, key: &str) {
        self.post(&letter("key", vec![("key", Json::Text(key.into()))]));
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        let mut i = self.0.borrow_mut();
        i.gone = true;
        let c = i.control.take();
        drop(i);
        if let Some(c) = c {
            let _ = unsafe { c.Close() };
        }
    }
}

fn letter(kind: &str, more: Vec<(&str, Json)>) -> String {
    let mut all = vec![("type".to_owned(), Json::Text(kind.into()))];
    all.extend(more.into_iter().map(|(k, v)| (k.to_owned(), v)));
    Json::Object(all).to_string()
}

fn broken(tell: &Tell, e: &Error) {
    crate::log(&format!("the web player: {e}"));
    tell.say(Told::Engine(Engine::Broken));
}

fn begin(inside: &Rc<RefCell<Inside>>, html: &str, how: &str, volume: u32, tell: &Tell) -> Result<()> {
    let page = dir().join("page");
    std::fs::create_dir_all(&page)?;
    std::fs::write(page.join("player.html"), html)?;
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe { options.set_additional_browser_arguments(how.into()) };
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let (inside, tell) = (inside.clone(), tell.clone());
    let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |done, env| {
        let next = || -> Result<()> {
            done?;
            let env = env.ok_or(E_POINTER)?;
            let (inside, tell) = (inside.clone(), tell.clone());
            let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |done, control| {
                let r = done.and_then(|()| open(&inside, control.ok_or(E_POINTER)?, volume, &tell));
                if let Err(e) = r {
                    broken(&tell, &e);
                }
                Ok(())
            }));
            // A window of messages: there is nothing to show, ever.
            unsafe { env.CreateCoreWebView2Controller(HWND_MESSAGE, &ready) }
        };
        if let Err(e) = next() {
            broken(&tell, &e);
        }
        Ok(())
    }));
    let data = HSTRING::from(dir().join("data").as_path());
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, &options, &made) }
}

fn open(inside: &Rc<RefCell<Inside>>, control: ICoreWebView2Controller, volume: u32, tell: &Tell) -> Result<()> {
    unsafe {
        if inside.borrow().gone {
            return control.Close();
        }
        // A page that has never been in sight loads no music: it waits to be looked at. This one is, as far as it knows, in a window
        // that has no place on any screen.
        control.SetIsVisible(true)?;
        let view = control.CoreWebView2()?;
        let s = view.Settings()?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetAreHostObjectsAllowed(false)?;
        s.SetIsStatusBarEnabled(false)?;
        if let Ok(v) = view.cast::<ICoreWebView2_19>() {
            v.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
        }
        let folder = HSTRING::from(dir().join("page").as_path());
        let map = COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS;
        view.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(HOST, &folder, map)?;
        let tell = tell.clone();
        let heard = WebMessageReceivedEventHandler::create(Box::new(move |view, a| {
            let (Some(view), Some(a)) = (view, a) else { return Ok(()) };
            let (mut from, mut text) = (PWSTR::null(), PWSTR::null());
            a.Source(&mut from)?;
            if !take_pwstr(from).starts_with("https://player.oedess.example/") {
                return Ok(());
            }
            a.TryGetWebMessageAsString(&mut text)?;
            if hear(&take_pwstr(text), &tell) {
                let more = vec![("volume", Json::Number(volume as f64)), ("name", Json::Text(DEVICE.into()))];
                view.PostWebMessageAsJson(&HSTRING::from(letter("start", more)))?;
            }
            Ok(())
        }));
        let mut token = 0;
        view.add_WebMessageReceived(&heard, &mut token)?;
        view.Navigate(PAGE)?;
        inside.borrow_mut().control = Some(control);
    }
    Ok(())
}

/// Passes on what the page says. Returns whether it has only just opened, and waits to be told to start.
fn hear(text: &str, tell: &Tell) -> bool {
    let Some(j) = Json::parse(text) else { return false };
    let word = |k: &str| j.get(k).and_then(Json::text).unwrap_or_default().to_owned();
    match word("type").as_str() {
        "page" => return true,
        "key_wanted" => {
            tell.say(Told::KeyWanted);
        }
        "ready" => {
            tell.say(Told::Device(word("device")));
            tell.say(Told::Engine(Engine::Ready));
        }
        "failed" => {
            crate::log(&format!("the web player: {} ({})", word("message"), word("why")));
            tell.say(match word("why").as_str() {
                "scope" | "sign" => Told::SignAgain,
                "account" => Told::NoPremium,
                _ => Told::Engine(Engine::Broken),
            });
        }
        _ => {
            if let Some(s) = says::heard(text, now()) {
                tell.say(Told::Said(s));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn what_the_page_says_reaches_the_window() {
        let (tell, rx) = Tell::new(HWND::default(), 0);
        assert!(hear(r#"{"type":"page"}"#, &tell));
        for t in [
            r#"{"type":"key_wanted"}"#,
            r#"{"type":"ready","device":"d1"}"#,
            r#"{"type":"failed","why":"scope","message":"Invalid token scopes."}"#,
            r#"{"type":"device_changed","is_active":false}"#,
            "nonsense",
        ] {
            assert!(!hear(t, &tell));
        }
        let all: Vec<Told> = rx.try_iter().collect();
        assert!(matches!(
            &all[..],
            [Told::KeyWanted, Told::Device(d), Told::Engine(Engine::Ready), Told::SignAgain, Told::Said(says::Said::Active(false))] if d == "d1"
        ));
    }

    /// Nearly silent, and without Spotify: whether a page that nobody sees may play at all.
    #[test]
    #[ignore]
    fn sound_runs_where_nobody_looks() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let _me = Hidden::open(include_str!("tone.html"), HOW, 30, tell);
        let end = Instant::now() + Duration::from_secs(10);
        let mut last = std::collections::BTreeMap::new();
        while Instant::now() < end {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            match rx.try_recv() {
                Ok(Told::Said(says::Said::Refused(t))) => drop(last.insert(t.split(' ').next().unwrap_or_default().to_owned(), t)),
                Ok(Told::Engine(e)) => panic!("{e:?}"),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        println!("{last:?}");
        let at = |k: &str| last.get(k).and_then(|t| t.rsplit(' ').next()?.parse::<f32>().ok()).unwrap_or(0.0);
        assert!(at("context") > 2.0 && at("audio") > 2.0);
    }

    /// Needs the network and the browser of Windows, but no account: Spotify is shown a key that opens nothing.
    #[test]
    #[ignore]
    fn it_gets_as_far_as_the_account() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let me = Hidden::start(30, tell);
        let end = Instant::now() + Duration::from_secs(50);
        let mut asked = 0;
        loop {
            assert!(Instant::now() < end, "nothing came, asked {asked} times");
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            match rx.try_recv() {
                Ok(Told::KeyWanted) => {
                    asked += 1;
                    me.key("not-a-key");
                }
                Ok(Told::SignAgain) => break,
                Ok(Told::Engine(e)) => panic!("{e:?}"),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        assert!(asked > 0);
    }

    /// Holds it still for a moment, for whoever wants to weigh it. `OEDESS_HOW`: other ways to start it. `OEDESS_TONE`: with
    /// something to play, all but silent, and what it takes to play what is protected.
    #[test]
    #[ignore]
    fn it_can_be_weighed() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let how = std::env::var("OEDESS_HOW").unwrap_or(HOW.into());
        let tone = std::env::var_os("OEDESS_TONE").is_some();
        let _me = Hidden::open(if tone { include_str!("tone.html") } else { include_str!("player.html") }, &how, 30, tell);
        let (end, mut wanted) = (Instant::now() + Duration::from_secs(22), false);
        let mut last = std::collections::BTreeMap::new();
        while Instant::now() < end {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            match rx.try_recv() {
                Ok(Told::KeyWanted) => wanted = true,
                Ok(Told::Said(says::Said::Refused(t))) => drop(last.insert(t.split(' ').next().unwrap_or_default().to_owned(), t)),
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        println!("{last:?}");
        assert!(wanted || tone, "the player of Spotify never came");
    }
}
