//! How to begin: the account, then the sound. Spotify wants every person to declare an application of their own, and to fetch
//! its player themselves. The least one can do is to say it in few words, and to open the right pages.

use oedess_core::config::Sound;
use oedess_core::geom::Rect;
use oedess_core::spotify::{RETURN, is_client};
use oedess_core::text::S;

use super::{Account, HEAD, MusicView, Tune, Writing};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::sys::spotify::soloist::Engine;
use crate::ui::{BODY, BODY_MEDIUM, TITLE, Ui, id};

const IN: f32 = 58.0;

/// The head of a step: its number, or that it is done.
fn head(ui: &mut Ui, r: Rect, n: usize, name: S, done: bool) {
    let t = ui.t;
    let dot = Rect::new(r.x + 18.0, r.y + 16.0, 26.0, 26.0);
    ui.d.fill(dot, 13.0, if done { t.accent } else { t.text.alpha(0.14) });
    if done {
        ui.d.glyph(Glyph::Check, dot.inset(6.0), t.on_accent);
    } else {
        ui.d.text(&n.to_string(), BODY_MEDIUM, dot, Align::Center, t.text);
    }
    let name = ui.tr(name);
    ui.label(id(("step", n)), Rect::new(r.x, r.y, r.w, 50.0), name.into());
    ui.d.text(name, HEAD, Rect::new(r.x + IN, r.y + 16.0, r.w - IN - 20.0, 26.0), Align::Left, t.text);
}

fn words(ui: &mut Ui, r: Rect, y: f32, s: S) -> f32 {
    let s = ui.tr(s);
    let ink = ui.t.text_dim;
    ui.label(id(("words", s)), Rect::new(r.x + IN, y, r.w - IN - 24.0, 34.0), s.into());
    y + ui.d.paragraph(s, BODY, r.x + IN, y, r.w - IN - 24.0, ink) + 10.0
}

fn sheet(ui: &mut Ui, r: Rect) {
    ui.d.fill(r, 18.0, ui.t.text.alpha(0.07));
    ui.d.stroke(r, 18.0, 1.0, ui.t.text.alpha(0.09));
}

pub fn draw(v: &MusicView, ui: &mut Ui, page: Rect) -> f32 {
    let w = page.w.min(620.0);
    let page = Rect::new(page.x + (page.w - w) * 0.5, page.y + 10.0, w, page.h);
    let (title, hint) = (ui.tr(S::MusicWelcome), ui.tr(S::MusicWelcomeHint));
    ui.label(id("title"), Rect::new(page.x, page.y, page.w, 56.0), format!("{title}. {hint}"));
    ui.d.text(title, TITLE, Rect::new(page.x, page.y, page.w, 30.0), Align::Center, ui.t.text);
    ui.d.text(hint, BODY, Rect::new(page.x, page.y + 32.0, page.w, 22.0), Align::Center, ui.t.text_dim);
    let mut y = page.y + 74.0;
    let inside = matches!(v.m.account, Account::In(_));
    // The sheet lies under what it holds, and only that knows how high it is.
    let high = [account_height(v, ui, page.w), sound_height(v, ui, page.w, inside)];
    for (n, h) in high.into_iter().enumerate() {
        let r = Rect::new(page.x, y, page.w, h);
        sheet(ui, r);
        if n == 0 {
            account(v, ui, r);
        } else {
            sound(v, ui, r, inside);
        }
        y += h + 14.0;
    }
    if inside {
        let w = 200.0f32.min(page.w);
        v.pill(ui, (page.x + (page.w - w) * 0.5, y + 4.0), Some(Glyph::Music), S::MusicEnter, true, Tune::Go(super::Place::Home));
        y += 50.0;
    }
    y
}

fn tall(ui: &mut Ui, w: f32, s: S) -> f32 {
    let s = ui.tr(s);
    ui.d.height_of(s, BODY, w - IN - 24.0) + 10.0
}

fn account_height(v: &MusicView, ui: &mut Ui, w: f32) -> f32 {
    match v.m.account {
        Account::In(_) => 58.0 + 48.0,
        // The application is known: only the button is left.
        _ if is_client(&v.m.client) => 52.0 + tall(ui, w, S::MusicStepAgain) + 50.0 + v.m.trouble.map_or(0.0, |s| tall(ui, w, s)),
        _ => {
            let trouble = v.m.trouble.map_or(0.0, |s| tall(ui, w, s));
            52.0 + tall(ui, w, S::MusicStepApp) + 44.0 + 44.0 + tall(ui, w, S::MusicStepId) + 46.0 + 48.0 + trouble + 6.0
        }
    }
}

fn account(v: &MusicView, ui: &mut Ui, r: Rect) {
    let t = ui.t;
    let x = r.x + IN;
    if let Account::In(name) = &v.m.account {
        head(ui, r, 1, S::MusicStepAccount, true);
        ui.d.text(name, BODY, Rect::new(x, r.y + 54.0, r.w - IN - 180.0, 34.0), Align::Left, t.text_dim);
        let out = ui.tr(S::SignOut);
        let w = ui.d.measure(out, BODY_MEDIUM, 200.0) + 32.0;
        v.pill(ui, (r.right() - w - 20.0, r.y + 54.0), None, S::SignOut, false, Tune::SignOut);
        return;
    }
    head(ui, r, 1, S::MusicStepAccount, false);
    let leaving = v.m.account == Account::Leaving;
    let connect = if leaving { S::MusicWaiting } else { S::MusicConnect };
    if is_client(&v.m.client) {
        let mut y = r.y + 52.0;
        if let Some(s) = v.m.trouble {
            y = words(ui, r, y, s);
        }
        y = words(ui, r, y, S::MusicStepAgain);
        let w = v.pill(ui, (x, y), None, connect, true, Tune::SignIn);
        v.pill(ui, (x + w + 8.0, y), None, S::MusicOtherApp, false, Tune::OtherApp);
        return;
    }
    let mut y = words(ui, r, r.y + 52.0, S::MusicStepApp);
    // The address to paste over there, ready to be taken.
    let at = Rect::new(x, y, r.w - IN - 24.0 - 96.0, 34.0);
    ui.d.fill(at, 10.0, t.text.alpha(0.08));
    ui.label(id("return"), at, RETURN.into());
    ui.d.text(RETURN, BODY_MEDIUM, at.inset_xy(12.0, 0.0), Align::Left, t.text);
    v.pill(ui, (at.right() + 8.0, y), None, S::MusicCopy, false, Tune::CopyReturn);
    y += 44.0;
    v.pill(ui, (x, y), Some(Glyph::Out), S::MusicOpenDashboard, false, Tune::Dashboard);
    y = words(ui, r, y + 44.0, S::MusicStepId);
    v.field(ui, Rect::new(x, y, r.w - IN - 24.0, 36.0), Writing::Client, &v.m.client, S::MusicClient, None);
    y += 46.0;
    v.pill(ui, (x, y), None, connect, true, Tune::SignIn);
    if let Some(s) = v.m.trouble {
        words(ui, r, y + 44.0, s);
    }
}

/// A button: its glyph, its words, whether it is the one that matters, and what it does.
type Offer = (Option<Glyph>, S, bool, Tune);

/// What to say about the player, and what can be done.
fn sound_parts(v: &MusicView, inside: bool) -> (S, &'static [Offer]) {
    const LIGHT: Offer = (None, S::MusicUseSoloist, false, Tune::Sound(Sound::Soloist));
    const EASY: Offer = (None, S::MusicUseWeb, false, Tune::Sound(Sound::Web));
    if v.c.sound == Sound::Web {
        return match v.m.engine {
            Engine::Broken => (S::MusicNoSound, &[(Some(Glyph::Restart), S::MusicRetry, true, Tune::Restart), LIGHT]),
            _ if inside => (S::MusicWebReady, &[LIGHT]),
            _ => (S::MusicWebHint, &[LIGHT]),
        };
    }
    const GET: Offer = (Some(Glyph::Download), S::MusicGetPlayer, true, Tune::Install);
    const PAGE: Offer = (Some(Glyph::Out), S::MusicPlayerPage, false, Tune::GetPlayer);
    const AGAIN: Offer = (Some(Glyph::Restart), S::MusicRetry, true, Tune::Restart);
    match v.m.engine {
        Engine::Missing => (S::MusicSoundHint, &[GET, EASY]),
        Engine::NoKey => {
            const KEY: Offer = (Some(Glyph::Out), S::MusicGetKey, false, Tune::GetKey);
            (S::MusicKeyHint, &[KEY, (None, S::MusicSaveKey, true, Tune::SaveKey), EASY])
        }
        Engine::Fetching => (S::MusicFetching, &[]),
        Engine::Starting => (S::MusicStarting, &[]),
        Engine::Pairing => (S::MusicPairing, &[(Some(Glyph::Out), S::MusicOpenApp, true, Tune::OpenSpotify), EASY]),
        Engine::Ready => (S::MusicReady, &[EASY]),
        Engine::TooOld => (S::MusicTooOld, &[GET, PAGE]),
        Engine::Broken => (S::MusicBroken, &[AGAIN, (Some(Glyph::Download), S::MusicGetPlayer, false, Tune::Install), EASY]),
    }
}

/// Trouble with the account is told in its own step.
fn own_trouble(v: &MusicView) -> Option<S> {
    v.m.trouble.filter(|_| matches!(v.m.account, Account::In(_)))
}

fn sound_height(v: &MusicView, ui: &mut Ui, w: f32, inside: bool) -> f32 {
    let (s, buttons) = sound_parts(v, inside);
    let field = if v.m.engine == Engine::NoKey { 46.0 } else { 0.0 };
    let trouble = own_trouble(v).map_or(0.0, |s| tall(ui, w, s));
    52.0 + tall(ui, w, s) + field + trouble + if buttons.is_empty() { 6.0 } else { 50.0 }
}

fn sound(v: &MusicView, ui: &mut Ui, r: Rect, inside: bool) {
    head(ui, r, 2, S::MusicStepSound, v.m.engine == Engine::Ready);
    let (s, buttons) = sound_parts(v, inside);
    let mut y = words(ui, r, r.y + 52.0, s);
    let x = r.x + IN;
    if v.m.engine == Engine::NoKey {
        v.field(ui, Rect::new(x, y, r.w - IN - 24.0, 36.0), Writing::Key, &v.m.key, S::MusicKey, Some(Glyph::Padlock));
        y += 46.0;
    }
    let mut at = x;
    for (g, s, strong, tune) in buttons {
        // One thing at a time: the account comes first.
        at += v.pill(ui, (at, y), *g, *s, *strong && inside, tune.clone()) + 8.0;
    }
    if let Some(s) = own_trouble(v) {
        words(ui, r, y + if buttons.is_empty() { 0.0 } else { 44.0 }, s);
    }
}
