//! The calendar of a Microsoft account: what to ask, and what the answers mean. Nothing here talks to anybody.
//!
//! The sign-in is the one Microsoft wants for a program without a server: the browser of the user, a proof that whoever comes
//! back is whoever left (PKCE), and no secret in the program.

use crate::calendar::Date;
use crate::ics::{Event, Moment};
use crate::json::Json;

/// Of the application declared at Microsoft, on entra.microsoft.com. Public by nature. While it is empty, the settings do not
/// offer to sign in.
pub const CLIENT_ID: &str = "8193715e-211d-4966-bce2-b88a724d8b94";

/// To read the calendar, and to go on without asking again.
const SCOPE: &str = "offline_access https://graph.microsoft.com/Calendars.Read";
const SIGN_IN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
pub const TOKEN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const GRAPH: &str = "https://graph.microsoft.com/v1.0/";

/// Why there is nothing to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The company wants its administrator to allow it first.
    Approval,
    /// The user has to sign in again.
    Again,
    /// The sign-in was given up.
    Refused,
    /// Nobody answered, or not now.
    Offline,
    Failed,
}

/// Bytes as they go into an address, in base 64.
pub fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        out.extend((0..=c.len()).map(|i| SET[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}

pub(crate) fn form(fields: &[(&str, &str)]) -> String {
    let escape = |v: &str| -> String {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
        v.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    };
    fields.iter().map(|(k, v)| format!("{k}={}", escape(v))).collect::<Vec<_>>().join("&")
}

/// Microsoft takes any port of this computer for the address that was declared.
fn back(port: u16) -> String {
    format!("http://localhost:{port}")
}

/// The page where the user signs in. `challenge`: the SHA-256 of what `first` will show.
pub fn sign_in(port: u16, state: &str, challenge: &str) -> String {
    let fields = [
        ("client_id", CLIENT_ID),
        ("response_type", "code"),
        ("redirect_uri", &back(port)),
        ("response_mode", "query"),
        ("scope", SCOPE),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("prompt", "select_account"),
    ];
    format!("{SIGN_IN}?{}", form(&fields))
}

/// What to send for the first tokens.
pub fn first(port: u16, code: &str, verifier: &str) -> String {
    form(&[
        ("client_id", CLIENT_ID),
        ("scope", SCOPE),
        ("code", code),
        ("redirect_uri", &back(port)),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ])
}

/// What to send for the next ones.
pub fn renew(refresh: &str) -> String {
    form(&[("client_id", CLIENT_ID), ("scope", SCOPE), ("refresh_token", refresh), ("grant_type", "refresh_token")])
}

/// What the browser brings back, from the first line of its request. `None`: this is not the answer to our question.
pub fn returned(line: &str, state: &str) -> Option<Result<String, (Trouble, Option<u32>)>> {
    let (_, query) = line.strip_prefix("GET ")?.split(' ').next()?.split_once('?')?;
    let get = |key: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == key).map(|p| unescape(p.1));
    if get("state")? != state {
        return None;
    }
    if let Some(e) = get("error") {
        let why = get("error_description").unwrap_or_default();
        return Some(Err((trouble(&e, &why), number(&why))));
    }
    get("code").map(Ok)
}

fn unescape(v: &str) -> String {
    let b = v.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = || u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok();
        match (b[i], hex()) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The number Microsoft gives to what went wrong: `AADSTS65001: ...`.
fn number(why: &str) -> Option<u32> {
    let n = why.split_once("AADSTS")?.1;
    n[..n.find(|c: char| !c.is_ascii_digit()).unwrap_or(n.len())].parse().ok()
}

fn trouble(error: &str, why: &str) -> Trouble {
    match (number(why), error) {
        // An administrator has to agree, to let this user in, or to accept this computer.
        (Some(90094 | 90095 | 900941 | 50105 | 53000..=53011 | 530001..=530099), _) => Trouble::Approval,
        (Some(65004), _) | (_, "access_denied") => Trouble::Refused,
        // While signing in, the browser asks for the consent itself. Later, it is that somebody took it back.
        (Some(65001), _) => Trouble::Again,
        (_, "consent_required") => Trouble::Approval,
        (_, "invalid_grant" | "interaction_required" | "login_required") => Trouble::Again,
        (_, "temporarily_unavailable" | "server_error") => Trouble::Offline,
        _ => Trouble::Failed,
    }
}

pub struct Tokens {
    /// Opens the calendar, for an hour.
    pub access: String,
    /// Gets the next ones. It may stay the same.
    pub refresh: Option<String>,
}

pub fn tokens(answer: &str) -> Result<Tokens, (Trouble, Option<u32>)> {
    // A page of the hotel, or of a server in pain.
    let j = Json::parse(answer).ok_or((Trouble::Offline, None))?;
    let text = |k: &str| j.get(k).and_then(Json::text);
    if let Some(e) = text("error") {
        let why = text("error_description").unwrap_or_default();
        return Err((trouble(e, why), number(why)));
    }
    let access = text("access_token").ok_or((Trouble::Failed, None))?.to_owned();
    Ok(Tokens { access, refresh: text("refresh_token").map(str::to_owned) })
}

/// Where to read what happens between two days, series already spread out.
pub fn view(from: Date, to: Date) -> String {
    let d = |d: Date| format!("{:04}-{:02}-{:02}T00:00:00Z", d.year, d.month, d.day);
    format!(
        "{GRAPH}me/calendarView?startDateTime={}&endDateTime={}&$top=250\
         &$select=subject,start,end,isAllDay,isCancelled,location,onlineMeeting,webLink,responseStatus",
        d(from),
        d(to)
    )
}

/// The meetings of an answer, and where the others are. `local` turns universal time into the time here.
pub fn meetings(answer: &str, local: impl Fn(Moment) -> Moment) -> Option<(Vec<Event>, Option<String>)> {
    let j = Json::parse(answer)?;
    let Json::List(all) = j.get("value")? else { return None };
    // The token goes with the question: to Microsoft, and to nobody else.
    let next = j.get("@odata.nextLink").and_then(Json::text).filter(|n| n.starts_with(GRAPH));
    Some((all.iter().filter_map(|e| meeting(e, &local)).collect(), next.map(str::to_owned)))
}

fn meeting(j: &Json, local: &impl Fn(Moment) -> Moment) -> Option<Event> {
    let yes = |k: &str| j.get(k) == Some(&Json::Bool(true));
    let text = |a: &str, b: &str| j.get(a).and_then(|x| x.get(b)).and_then(Json::text);
    if yes("isCancelled") || text("responseStatus", "response") == Some("declined") {
        return None;
    }
    let (from, to) = (moment(text("start", "dateTime")?)?, moment(text("end", "dateTime")?)?);
    let minutes = |(d, m): Moment| d.number() * 1440 + m as i64;
    // Whole days are the same everywhere.
    let (start, at) = if yes("isAllDay") {
        (from.0, None)
    } else {
        let (d, m) = local(from);
        (d, Some(m))
    };
    // This will be handed over to Windows, and whoever sends an invitation has a say in it: a page, never a program.
    let page = |l: &&str| l.starts_with("https://") && !l.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
    let link = text("onlineMeeting", "joinUrl").filter(page).or_else(|| j.get("webLink")?.text().filter(page));
    Some(Event::once(
        j.get("subject").and_then(Json::text).unwrap_or_default().trim(),
        text("location", "displayName").unwrap_or_default().trim(),
        (start, at),
        (minutes(to) - minutes(from)).clamp(0, 1440 * 400) as u32,
        link.unwrap_or_default(),
    ))
}

/// `2026-12-27T08:30:00.0000000`
fn moment(v: &str) -> Option<Moment> {
    let n = |r: std::ops::Range<usize>| v.get(r)?.parse::<u32>().ok();
    let (year, month, day, hour, minute) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    let fine = (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60;
    fine.then_some((Date::new(year as i32, month, day), hour * 60 + minute))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ics;

    /// One hour ahead of universal time.
    fn local((d, m): Moment) -> Moment {
        if m + 60 >= 1440 { (Date::from_number(d.number() + 1), m + 60 - 1440) } else { (d, m + 60) }
    }

    fn read(events: &str) -> Vec<Event> {
        meetings(&format!(r#"{{"value":[{events}]}}"#), local).unwrap().0
    }

    fn one(more: &str) -> String {
        format!(
            r#"{{"@odata.etag":"W/\"a\"","id":"x","subject":"Point d\u2019\u00e9quipe","isAllDay":false,"isCancelled":false,
            "webLink":"https://outlook.office365.com/owa/?itemid=x","responseStatus":{{"response":"accepted","time":"0001-01-01T00:00:00Z"}},
            "start":{{"dateTime":"2026-12-28T08:30:00.0000000","timeZone":"UTC"}},
            "end":{{"dateTime":"2026-12-28T09:15:00.0000000","timeZone":"UTC"}},
            "location":{{"displayName":"R\u00e9union Microsoft Teams","locationType":"default"}},"onlineMeeting":null{more}}}"#
        )
    }

    #[test]
    fn a_teams_meeting_opens_its_link() {
        let join = "https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=%7b%7d";
        let e = read(&one("").replace(r#""onlineMeeting":null"#, &format!(r#""onlineMeeting":{{"joinUrl":"{join}"}}"#)));
        assert_eq!((e[0].title.as_str(), e[0].place.as_str()), ("Point d’équipe", "Réunion Microsoft Teams"));
        assert_eq!((e[0].start, e[0].at, e[0].length), (Date::new(2026, 12, 28), Some(9 * 60 + 30), 45));
        assert_eq!(e[0].link, join);
    }

    #[test]
    fn the_others_open_in_outlook() {
        assert_eq!(read(&one(""))[0].link, "https://outlook.office365.com/owa/?itemid=x");
    }

    #[test]
    fn a_link_is_a_page_or_nothing() {
        for bad in ["file://server/share/x.exe", "calc.exe", "ms-settings:", "http://a.example", "https://a.example/\\\" --x"] {
            let e = read(
                &one("")
                    .replace(r#""onlineMeeting":null"#, &format!(r#""onlineMeeting":{{"joinUrl":"{bad}"}}"#))
                    .replace("https://outlook.office365.com/owa/?itemid=x", bad),
            );
            assert_eq!(e[0].link, "", "{bad}");
        }
    }

    #[test]
    fn whole_days_stay_on_their_day() {
        let e = read(
            r#"{"subject":"Congés","isAllDay":true,"start":{"dateTime":"2026-12-30T00:00:00.0000000","timeZone":"UTC"},
            "end":{"dateTime":"2027-01-01T00:00:00.0000000","timeZone":"UTC"}}"#,
        );
        assert_eq!((e[0].at, e[0].link.as_str()), (None, ""));
        let on = |y, m, d| ics::on(&e, Date::new(y, m, d)).len();
        assert_eq!([on(2026, 12, 29), on(2026, 12, 30), on(2026, 12, 31), on(2027, 1, 1)], [0, 1, 1, 0]);
    }

    #[test]
    fn late_ones_move_to_the_next_day_here() {
        let e = read(&one("").replace("28T08:30", "28T23:15").replace("28T09:15", "29T00:15"));
        assert_eq!((e[0].start, e[0].at, e[0].length), (Date::new(2026, 12, 29), Some(15), 60));
    }

    #[test]
    fn cancelled_declined_and_broken_ones_are_left_out() {
        let cancelled = one("").replace(r#""isCancelled":false"#, r#""isCancelled":true"#);
        let declined = one("").replace("accepted", "declined");
        let broken = one("").replace("2026-12-28T08:30", "2026-19-99T");
        assert_eq!(read(&[cancelled, declined, broken, one(""), "{}".into(), "3".into()].join(",")).len(), 1);
    }

    #[test]
    fn the_token_only_follows_microsoft() {
        let next = |url: &str| meetings(&format!(r#"{{"value":[],"@odata.nextLink":"{url}"}}"#), local).unwrap().1;
        assert!(next("https://graph.microsoft.com/v1.0/me/calendarView?$skip=250").is_some());
        assert!(next("https://graph.microsoft.com.example.org/v1.0/me").is_none());
        assert!(meetings(r#"{"value":[]}"#, local).unwrap().1.is_none());
    }

    #[test]
    fn nonsense_is_refused() {
        for s in ["", "<html>", "{}", r#"{"value":3}"#, r#"{"error":{"code":"x"}}"#] {
            assert!(meetings(s, local).is_none(), "{s}");
        }
    }

    #[test]
    fn the_browser_brings_a_code_back() {
        assert_eq!(returned("GET /?code=0.AX%2Fb-c&state=me&session_state=z HTTP/1.1", "me"), Some(Ok("0.AX/b-c".into())));
        for other in
            ["GET /favicon.ico HTTP/1.1", "GET /?code=a&state=you HTTP/1.1", "GET /?code=a HTTP/1.1", "POST /?state=me HTTP/1.1", ""]
        {
            assert_eq!(returned(other, "me"), None, "{other}");
        }
    }

    #[test]
    fn a_company_that_wants_its_administrator_is_told_apart() {
        let back = |e: &str, why: &str| returned(&format!("GET /?error={e}&error_description={why}&state=me HTTP/1.1"), "me").unwrap();
        assert_eq!(back("access_denied", "AADSTS90094%3a+Admin+consent"), Err((Trouble::Approval, Some(90094))));
        assert_eq!(back("access_denied", "the+user+canceled"), Err((Trouble::Refused, None)));
        assert_eq!(back("consent_required", ""), Err((Trouble::Approval, None)));
        assert_eq!(back("interaction_required", "AADSTS53003%3a+x").unwrap_err().0, Trouble::Approval);
    }

    #[test]
    fn tokens_are_read_or_the_reason_why_not() {
        let t = tokens(r#"{"token_type":"Bearer","expires_in":3599,"access_token":"a","refresh_token":"b"}"#).ok().unwrap();
        assert_eq!((t.access.as_str(), t.refresh.as_deref()), ("a", Some("b")));
        let why = |s: &str| tokens(s).err().unwrap();
        let expired = r#"{"error":"invalid_grant","error_description":"AADSTS700082: The refresh token has expired.\r\nTrace ID: 0"}"#;
        assert_eq!(why(expired), (Trouble::Again, Some(700082)));
        assert_eq!(why(r#"{"error":"invalid_client","error_description":"AADSTS7000218: x"}"#), (Trouble::Failed, Some(7000218)));
        assert_eq!(why("<html>").0, Trouble::Offline);
        assert_eq!(why("{}").0, Trouble::Failed);
    }

    #[test]
    fn addresses_are_written_as_they_should() {
        // The example of RFC 7636, appendix B.
        let sum = [
            19, 211, 30, 150, 26, 26, 216, 236, 47, 22, 177, 12, 76, 152, 46, 8, 118, 168, 120, 173, 109, 241, 68, 86, 110, 225, 137, 74,
            203, 112, 249, 195,
        ];
        assert_eq!(base64(&sum), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!([base64(b"a"), base64(b"ab"), base64(b"")], ["YQ", "YWI", ""]);
        let url = sign_in(5123, "s", "c");
        assert!(url.contains("&redirect_uri=http%3A%2F%2Flocalhost%3A5123&") && url.contains("&code_challenge_method=S256&"));
        assert!(renew("a+/b").contains("refresh_token=a%2B%2Fb&"));
    }
}
