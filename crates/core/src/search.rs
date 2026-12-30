//! Ranking of applications while the user types in the launcher.

/// Lower case, without accents: `Éditeur` and `editeur` are the same thing to somebody in a hurry.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ÿ' | 'ý' => 'y',
            'œ' => 'o',
            '\u{a0}' | '-' | '_' | '.' => ' ',
            c => c,
        })
        .collect()
}

/// What a slip of the finger is worth, before the length of the name.
pub const NEAR: i32 = 300;

/// Whether `query` is the beginning of `word`, but for a letter too many, missing, wrong or in the place of the next one. Two of them
/// in a long word. The first letter is right.
pub fn near(word: &str, query: &str) -> bool {
    let (w, q): (Vec<char>, Vec<char>) = (word.chars().collect(), query.chars().collect());
    let most = match q.len() {
        0..5 => return false,
        5..8 => 1,
        _ => 2,
    };
    if w.first() != q.first() || w.len() + most < q.len() {
        return false;
    }
    let mut rows = [vec![0; w.len() + 1], (0..=w.len()).collect::<Vec<usize>>(), vec![0; w.len() + 1]];
    for i in 1..=q.len() {
        rows[2][0] = i;
        for j in 1..=w.len() {
            let wrong = (q[i - 1] != w[j - 1]) as usize;
            let mut n = (rows[1][j - 1] + wrong).min(rows[1][j] + 1).min(rows[2][j - 1] + 1);
            if i > 1 && j > 1 && q[i - 1] == w[j - 2] && q[i - 2] == w[j - 1] {
                n = n.min(rows[0][j - 2] + 1);
            }
            rows[2][j] = n;
        }
        rows.rotate_left(1);
    }
    rows[1].iter().any(|n| *n <= most)
}

/// How well `name` answers `query`, both already folded. `None`: not at all. Higher is better.
pub fn score(name: &str, query: &str) -> Option<i32> {
    let q = query.trim();
    if q.is_empty() {
        return Some(0);
    }
    let shorter = -(name.chars().count().min(60) as i32);
    if name.starts_with(q) {
        return Some(1000 + shorter);
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.iter().any(|w| w.starts_with(q)) {
        return Some(800 + shorter);
    }
    // "vsc" finds Visual Studio Code.
    let initials: String = words.iter().filter_map(|w| w.chars().next()).collect();
    if initials.starts_with(q) {
        return Some(700 + shorter);
    }
    // Every word typed starts some word of the name, in any order.
    if q.contains(' ') && q.split_whitespace().all(|p| words.iter().any(|w| w.starts_with(p))) {
        return Some(600 + shorter);
    }
    if q.chars().count() > 1 && name.contains(q) {
        return Some(400 + shorter);
    }
    if words.iter().any(|w| near(w, q)) {
        return Some(NEAR + shorter);
    }
    // Letters in order, but close together: a slip of the finger, not a different word.
    let (mut at, mut gaps, mut started) = (q.chars().peekable(), 0, false);
    for c in name.chars() {
        match at.peek() {
            Some(n) if *n == c => {
                at.next();
                started = true;
            }
            Some(_) if started => gaps += 1,
            _ => {}
        }
    }
    (at.peek().is_none() && q.chars().count() > 2 && gaps <= q.chars().count()).then_some(200 - gaps as i32 * 10 + shorter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best<'a>(names: &[&'a str], q: &str) -> Option<&'a str> {
        let q = fold(q);
        let mut v: Vec<_> = names.iter().filter_map(|n| Some((score(&fold(n), &q)?, *n))).collect();
        v.sort_by_key(|(s, _)| -s);
        v.first().map(|x| x.1)
    }

    const APPS: [&str; 7] =
        ["Visual Studio Code", "Visual Studio Installer", "Éditeur de texte", "Paramètres", "Microsoft Edge", "Terminal", "Paint"];

    #[test]
    fn people_find_what_they_mean() {
        for (q, app) in [
            ("vsc", "Visual Studio Code"),
            ("code", "Visual Studio Code"),
            ("editeur", "Éditeur de texte"),
            ("PARAM", "Paramètres"),
            ("edge", "Microsoft Edge"),
            ("p", "Paint"),
            ("edge micro", "Microsoft Edge"),
            ("termnal", "Terminal"),
            ("paramtere", "Paramètres"),
            ("instalelr", "Visual Studio Installer"),
        ] {
            assert_eq!(best(&APPS, q), Some(app), "{q}");
        }
        assert_eq!(best(&APPS, "zzz"), None);
    }

    #[test]
    fn a_slip_of_the_finger_is_forgiven() {
        for (word, q) in [("reglages", "regalgers"), ("reglages", "reglgae"), ("settings", "setings"), ("parametres", "parmaetre")] {
            assert!(near(word, q), "{q}");
        }
        for (word, q) in [("terminal", "trem"), ("paint", "faint"), ("dock", "duck"), ("settings", "setups"), ("reglages", "recherche")] {
            assert!(!near(word, q), "{q}");
        }
    }

    #[test]
    fn an_empty_query_keeps_everything() {
        assert!(APPS.iter().all(|a| score(&fold(a), " ") == Some(0)));
    }
}
