use oedess_core::calendar::{Date, WEEKS};
use oedess_core::geom::Rect;
use oedess_core::outlook::Trouble;
use oedess_core::text::S;

use super::panel::PAD;
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, STRONG, Ui, id};

const CELL: f32 = 38.0;
const ROW: f32 = 32.0;
const TOP: f32 = 32.0;
const DAYS: f32 = 24.0;

/// Width and height of a month page.
pub const PAGE: (f32, f32) = (7.0 * CELL, TOP + DAYS + WEEKS as f32 * ROW);

const EVENT: f32 = 36.0;
/// Of one day, before "and so on".
const MOST: usize = 5;

/// The events of the day that was picked, below the month.
fn list_height(m: &Model) -> f32 {
    if !m.has_agenda() {
        return 0.0;
    }
    38.0 + if m.calendar.list.is_empty() { 26.0 } else { m.calendar.list.len().min(MOST) as f32 * EVENT }
}

pub fn size(m: &Model) -> (f32, f32) {
    (PAGE.0 + 2.0 * PAD, 26.0 + PAGE.1 + list_height(m))
}

fn only_outlook(m: &Model) -> bool {
    m.outlook.on && !m.agenda.linked
}

/// The page of a day in the calendar of the user, on the web.
fn web(m: &Model, day: Date) -> Action {
    if only_outlook(m) {
        return Action::Open(format!("https://outlook.office.com/calendar/view/day/{}/{}/{}", day.year, day.month, day.day));
    }
    Action::Open(format!("https://calendar.google.com/calendar/r/day/{}/{}/{}", day.year, day.month, day.day))
}

fn new_event(m: &Model, day: Date) -> Action {
    let next = Date::from_number(day.number() + 1);
    if only_outlook(m) {
        let d = |d: Date| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
        let page = "https://outlook.office.com/calendar/deeplink/compose";
        return Action::Open(format!("{page}?allday=true&startdt={}&enddt={}", d(day), d(next)));
    }
    let d = |d: Date| format!("{:04}{:02}{:02}", d.year, d.month, d.day);
    Action::Open(format!("https://calendar.google.com/calendar/r/eventedit?dates={}/{}", d(day), d(next)))
}

fn events(ui: &mut Ui, a: Rect, m: &Model) {
    let (c, t) = (&m.calendar, ui.t);
    ui.d.hairline(Rect::new(a.x, a.y + 2.0, a.w, 0.0), t.hairline);
    let title = capital(&c.picked_long);
    ui.d.text(&title, BODY_MEDIUM, Rect::new(a.x + 6.0, a.y + 9.0, a.w - 44.0, 24.0), Align::Left, t.text);
    ui.label(id("picked-day"), Rect::new(a.x, a.y + 9.0, a.w - 44.0, 24.0), title);
    let label = ui.tr(S::NewEvent);
    ui.icon_button(id("new-event"), Rect::new(a.right() - 30.0, a.y + 7.0, 28.0, 28.0), Glyph::Plus, 15.0, label, new_event(m, c.picked));
    let top = a.y + 38.0;
    if c.list.is_empty() {
        let s = ui.tr(match m.outlook.trouble {
            Some(Trouble::Again) => S::OutlookAgain,
            Some(_) if m.outlook.on => S::AgendaFailed,
            _ if m.agenda.failed => S::AgendaFailed,
            _ => S::NoEvent,
        });
        let r = Rect::new(a.x + 6.0, top, a.w - 12.0, 20.0);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        return ui.label(id("no-event"), r, s.into());
    }
    for (i, e) in c.list.iter().take(MOST).enumerate() {
        let r = Rect::new(a.x, top + i as f32 * EVENT, a.w, EVENT - 4.0);
        let clock = |m: u32| format!("{}:{:02}", m / 60 % 24, m % 60);
        let mut when = match e.at {
            Some(at) if e.length > 0 => format!("{} – {}", clock(at), clock(at + e.length)),
            Some(at) => clock(at),
            None => ui.tr(S::AllDay).to_owned(),
        };
        if i + 1 == MOST && c.list.len() > MOST {
            when.push_str(&format!("   +{}", c.list.len() - MOST));
        } else if !e.place.is_empty() {
            when.push_str(&format!(" · {}", e.place));
        }
        let nid = id(("event", i));
        let page = if e.link.is_empty() { web(m, c.picked) } else { Action::Open(e.link.clone()) };
        let touch = ui.button(nid, r, &format!("{}, {when}", e.title), page);
        ui.wash(r, 9.0, touch, t.text);
        ui.d.fill(Rect::new(r.x + 6.0, r.y + 4.0, 3.0, r.h - 8.0), 1.5, t.accent);
        ui.d.text(&e.title, BODY, Rect::new(r.x + 17.0, r.y, r.w - 22.0, 18.0), Align::Left, t.text);
        ui.d.text(&when, CAPTION, Rect::new(r.x + 17.0, r.y + 16.0, r.w - 22.0, 15.0), Align::Left, t.text_dim);
        ui.focus_ring(nid, r, 9.0);
    }
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let c = &m.calendar;
    // Back to today is one click on today's date away.
    let r = Rect::new(a.x - 2.0, a.y - 4.0, a.w + 4.0, 26.0);
    let nid = id("today");
    let touch = ui.button(nid, r, &c.long, Action::Month(0));
    ui.wash(r, 9.0, touch, ui.t.text);
    ui.d.text(&capital(&c.long), STRONG, r.inset_xy(8.0, 0.0), Align::Left, ui.t.text);
    ui.focus_ring(nid, r, 9.0);
    page(ui, Rect::new(a.x, a.y + 26.0, PAGE.0, PAGE.1), m, true);
    if m.has_agenda() {
        events(ui, Rect::new(a.x, a.y + 26.0 + PAGE.1 + 4.0, a.w, list_height(m)), m);
    }
}

/// One month. `turn`: with arrows to leaf through the others.
pub fn page(ui: &mut Ui, a: Rect, m: &Model, turn: bool) {
    let (c, t) = (&m.calendar, ui.t);
    ui.d.text(&capital(&c.title), BODY_MEDIUM, Rect::new(a.x + 6.0, a.y, a.w - 70.0, TOP), Align::Left, t.text);
    ui.label(id("month"), Rect::new(a.x, a.y, a.w - 70.0, TOP), c.title.clone());
    if turn {
        for (i, (glyph, by, s)) in [(Glyph::Left, -1, S::PreviousMonth), (Glyph::Right, 1, S::NextMonth)].into_iter().enumerate() {
            let r = Rect::new(a.right() - 60.0 + i as f32 * 30.0, a.y + 2.0, 28.0, 28.0);
            let label = ui.tr(s);
            ui.icon_button(id(("turn", by)), r, glyph, 15.0, label, Action::Month(by));
        }
    }
    for (i, d) in c.days.iter().enumerate() {
        let r = Rect::new(a.x + i as f32 * CELL, a.y + TOP, CELL, DAYS);
        ui.d.text(d, CAPTION_BOLD, r, Align::Center, t.text_dim);
    }
    for (i, d) in c.shown.page(c.first).enumerate() {
        let r = Rect::new(a.x + (i % 7) as f32 * CELL, a.y + TOP + DAYS + (i / 7) as f32 * ROW, CELL, ROW);
        let today = d == c.today;
        let (cx, cy) = r.center();
        let disc = Rect::new(cx - 13.5, cy - 13.5, 27.0, 27.0);
        let nid = id(("day", d));
        let label = format!("{} {}", d.day, c.title);
        let touch = turn.then(|| ui.button(nid, r, &label, Action::Day(d)));
        if today {
            ui.d.fill(disc, 13.5, t.accent);
        } else if let Some(touch) = touch {
            ui.wash(disc, 13.5, touch, t.text);
        }
        if turn && d == c.picked && !today {
            ui.d.stroke(disc, 13.5, 1.5, t.accent);
        }
        if c.busy.contains(&d) {
            ui.d.fill(Rect::new(cx - 1.75, cy + 8.0, 3.5, 3.5), 1.75, if today { t.on_accent } else { t.accent });
        }
        ui.focus_ring(nid, disc, 13.5);
        let here = d.month == c.shown.month;
        let ink = match (today, here) {
            (true, _) => t.on_accent,
            (_, true) => t.text,
            _ => t.text.alpha(t.text_dim.a * 0.55),
        };
        ui.d.text(&d.day.to_string(), if today { BODY_MEDIUM } else { BODY }, r, Align::Center, ink);
    }
}

/// French writes its days and months in lower case, except at the start of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
