//! Files by their name, as the index of Windows knows them: an answer takes a few milliseconds, and nothing on the disk is read.
//!
//! Its thread only exists while the launcher is open.

use std::sync::mpsc::{Receiver, Sender, channel};

use oedess_core::search;
use oedess_core::text::{Lang, bytes};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{BSTR, GUID, PCWSTR, Result, w};

use crate::model::Found;

/// Enough for a page of them.
pub const MOST: usize = 8;
/// Asked for, to choose the best among them.
const ASKED: usize = 60;

pub struct Finder {
    ask: Sender<String>,
    pub answers: Receiver<(String, Vec<Found>)>,
}

impl Finder {
    /// `message` is posted to `window` when an answer is waiting.
    pub fn start(window: HWND, message: u32, lang: Lang) -> Self {
        let (ask, asked) = channel::<String>();
        let (answer, answers) = channel();
        let window = window.0 as isize;
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            {
                let index = Index::open();
                if let Err(e) = &index {
                    crate::log(&format!("the index of Windows does not answer: {e}"));
                }
                while let Ok(mut q) = asked.recv() {
                    // A fast typist is ahead of us: only what is written now counts.
                    q = asked.try_iter().last().unwrap_or(q);
                    let found = index.as_ref().ok().and_then(|i| i.find(&q, lang).ok()).unwrap_or_default();
                    if answer.send((q, found)).is_err() {
                        break;
                    }
                    let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
                }
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self { ask, answers }
    }

    pub fn ask(&self, query: &str) {
        let _ = self.ask.send(query.to_owned());
    }
}

/// The words of `query` that a name can hold. What the index gets is made of letters and digits, and of nothing else.
fn words(query: &str) -> Vec<String> {
    let words = query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).take(6).collect()
}

/// `None`: there is too little to look for.
fn question(query: &str) -> Option<String> {
    let words = words(query);
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < 2 {
        return None;
    }
    let named: Vec<String> = words.iter().map(|w| format!("CONTAINS(System.FileName, '\"{w}*\"')")).collect();
    Some(format!(
        "SELECT TOP {ASKED} System.ItemPathDisplay, System.FileName, System.ItemType FROM SystemIndex \
         WHERE SCOPE='file:' AND {} AND System.ItemType <> '.lnk' ORDER BY System.DateModified DESC",
        named.join(" AND ")
    ))
}

/// The best first; those that do as well stay as they came, the latest first.
fn best(mut all: Vec<Found>, query: &str) -> Vec<Found> {
    let q = search::fold(query);
    all.sort_by_key(|f| {
        let name = search::fold(&f.name);
        // A shorter name is no better a file.
        let begins = name.starts_with(q.trim());
        let hidden = f.path.contains("\\.") || f.path.contains("\\node_modules\\") || f.path.contains("\\AppData\\");
        (hidden, !begins)
    });
    all.truncate(MOST);
    all
}

/// The folder it is in, and how large it is.
fn about(path: &str, size: Option<u64>, l: Lang) -> String {
    let folder = path.rsplit_once('\\').map_or("", |p| p.0);
    let folder = folder.rsplit('\\').next().unwrap_or(folder);
    match size {
        Some(s) => format!("{folder} · {}", bytes(s, l)),
        None => folder.to_owned(),
    }
}

/// The database that Windows keeps of the files, through the objects made for scripts: the shortest way there is.
struct Index(IDispatch);

/// Calls what goes by `name`. `args`: the last one first.
unsafe fn call(o: &IDispatch, name: PCWSTR, how: DISPATCH_FLAGS, args: &mut [VARIANT]) -> Result<VARIANT> {
    unsafe {
        let mut id = 0;
        o.GetIDsOfNames(&GUID::zeroed(), &name, 1, 0, &mut id)?;
        let p = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        let mut out = VARIANT::default();
        o.Invoke(id, &GUID::zeroed(), 0, how, &p, Some(&mut out), None, None)?;
        Ok(out)
    }
}

impl Index {
    fn open() -> Result<Self> {
        unsafe {
            let kind = CLSIDFromProgID(w!("ADODB.Connection"))?;
            let c: IDispatch = CoCreateInstance(&kind, None, CLSCTX_INPROC_SERVER)?;
            let to = "Provider=Search.CollatorDSO;Extended Properties='Application=Windows';";
            call(&c, w!("Open"), DISPATCH_METHOD, &mut [VARIANT::from(to)])?;
            Ok(Self(c))
        }
    }

    fn find(&self, query: &str, l: Lang) -> Result<Vec<Found>> {
        let Some(sql) = question(query) else { return Ok(Vec::new()) };
        let mut all = Vec::new();
        unsafe {
            let rows = IDispatch::try_from(&call(&self.0, w!("Execute"), DISPATCH_METHOD, &mut [VARIANT::from(&*sql)])?)?;
            let fields = IDispatch::try_from(&call(&rows, w!("Fields"), DISPATCH_PROPERTYGET, &mut [])?)?;
            while !bool::try_from(&call(&rows, w!("EOF"), DISPATCH_PROPERTYGET, &mut [])?)? {
                let field = |i: i32| -> Result<VARIANT> {
                    let one = call(&fields, w!("Item"), DISPATCH_PROPERTYGET, &mut [VARIANT::from(i)])?;
                    call(&IDispatch::try_from(&one)?, w!("Value"), DISPATCH_PROPERTYGET, &mut [])
                };
                let text = |i| field(i).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string()).unwrap_or_default();
                let (path, name, kind) = (text(0), text(1), text(2));
                let folder = kind.eq_ignore_ascii_case("directory");
                if !path.is_empty() && !name.is_empty() {
                    all.push(Found { path, name, folder, about: String::new() });
                }
                call(&rows, w!("MoveNext"), DISPATCH_METHOD, &mut [])?;
            }
            let _ = call(&rows, w!("Close"), DISPATCH_METHOD, &mut []);
        }
        // The index often does not know how large they are.
        let mut all = best(all, query);
        for f in &mut all {
            let size = std::fs::metadata(&f.path).ok().filter(|m| m.is_file()).map(|m| m.len());
            f.about = about(&f.path, size, l);
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_is_typed_the_question_stays_a_question() {
        for bad in ["", " ", "a", "'", "\"*", "a'"] {
            assert_eq!(question(bad), None, "{bad}");
        }
        let q = question("Bob's \"cv\"; DROP x--").unwrap();
        for w in ["bob", "s", "cv", "drop", "x"] {
            assert!(q.contains(&format!("'\"{w}*\"'")), "{q}");
        }
        // Nothing but our own quotes.
        assert_eq!((q.matches('\'').count(), q.matches('"').count(), q.matches(';').count()), (2 + 5 * 2 + 2, 10, 0));
        assert!(question("été 2026").unwrap().contains("\"été*\""));
    }

    #[test]
    fn the_name_that_begins_so_comes_first() {
        let f = |path: &str| Found { path: path.into(), name: path.rsplit('\\').next().unwrap().into(), ..Default::default() };
        let all = vec![f("C:\\a\\my notes.txt"), f("C:\\x\\node_modules\\notes.js"), f("C:\\a\\Notes.docx"), f("C:\\b\\notes.md")];
        let names: Vec<String> = best(all, "notes").into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Notes.docx", "notes.md", "my notes.txt", "notes.js"]);
        assert_eq!(about("C:\\Users\\x\\Documents\\a.txt", Some(2048), Lang::En), format!("Documents · {}", bytes(2048, Lang::En)));
        assert_eq!(about("C:\\a", None, Lang::En), "C:");
    }

    /// `cargo test what_a_search_leaves_behind -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_a_search_leaves_behind() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let say = |what: &str| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let c = crate::sys::own::cost();
            println!("{what}: {:.1} MB, {:.1} MB reserved, {} handles", c.memory as f64 / 1e6, c.reserved as f64 / 1e6, c.handles);
        };
        say("before");
        for _ in 0..3 {
            let f = Finder::start(HWND::default(), 0, Lang::En);
            for q in ["re", "rea", "read"] {
                f.ask(q);
                let _ = f.answers.recv_timeout(std::time::Duration::from_secs(5));
            }
            say("open");
            drop(f);
            say("closed");
        }
    }

    /// `cargo test the_index_answers -- --ignored --nocapture`. Counts, and shows no name.
    #[test]
    #[ignore]
    fn the_index_answers() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let from = std::time::Instant::now();
        let i = Index::open().unwrap();
        println!("open in {:?}", from.elapsed());
        for q in ["re", "rea", "read", "cargo toml", "main"] {
            let from = std::time::Instant::now();
            let all = i.find(q, Lang::En).unwrap();
            println!("{q}: {} in {:?}, sizes known: {}", all.len(), from.elapsed(), all.iter().filter(|f| f.about.contains('·')).count());
        }
    }
}
