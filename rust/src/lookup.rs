//! Words that are spelled or sound like a query (`details -s/-S`).
use crate::model::{Db, Id};
use unicode_normalization::UnicodeNormalization;

/// lowercase ascii letters only: `phósphóros` -> `phosphoros`
pub fn strip(value: &str) -> String {
    value.to_lowercase().nfkd().filter(char::is_ascii_lowercase).collect()
}

/// coarse sound skeleton: `bhas` and `phos` both give `PVS`
pub fn sound_classes(value: &str) -> String {
    let mut s = strip(value);
    for (old, new) in [("sch", "s"), ("sh", "s"), ("ch", "k"), ("kh", "k"), ("ph", "f"),
                       ("bh", "b"), ("dh", "d"), ("gh", "g"), ("th", "t"), ("x", "ks")] {
        s = s.replace(old, new);
    }
    let mut out = String::new();
    for c in s.chars() {
        let k = ["Ppbf", "Ttd", "Kkgcq", "Ssz", "Nmn", "Rlr", "Wvw", "Jjy", "Vaeiou"]
            .iter().find(|g| g[1..].contains(c)).map(|g| g.chars().next().unwrap());
        if let Some(k) = k.filter(|&k| !out.ends_with(k)) {
            out.push(k);
        }
    }
    out
}

/// Python's `difflib.SequenceMatcher(None, a, b).ratio()` (no junk)
pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut b2j = vec![vec![]; 256];
    for (j, &c) in b.iter().enumerate() {
        b2j[c as usize].push(j);
    }
    let (mut matches, mut queue) = (0, vec![(0, a.len(), 0, b.len())]);
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (mut best, mut prev) = ((alo, blo, 0), vec![0; b.len() + 1]);
        for i in alo..ahi {
            let mut cur = vec![0; b.len() + 1];
            for &j in b2j[a[i] as usize].iter().filter(|&&j| j >= blo).take_while(|&&j| j < bhi) {
                let k = prev[j] + 1;
                cur[j + 1] = k;
                if k > best.2 {
                    best = (i + 1 - k, j + 1 - k, k);
                }
            }
            prev = cur;
        }
        let (i, j, k) = best;
        if k > 0 {
            matches += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    let len = a.len() + b.len();
    if len == 0 { 1.0 } else { 2.0 * matches as f64 / len as f64 }
}

/// [(score, word)], best first; `phonetic` also compares sound skeletons
pub fn similar(db: &Db, query: &str, langs: &[Id], phonetic: bool, cutoff: f64, limit: usize, exclude: &[Id]) -> Vec<(f64, Id)> {
    let mut hits = vec![];
    for &lang in langs {
        let q_text = db.fold(lang, query);
        let (q, q_classes) = (strip(&q_text), sound_classes(&q_text));
        for &w in db.langs[lang].words.iter().filter(|w| !exclude.contains(w)) {
            let word = &db.words[w];
            let forms = word.forms();
            let mut best: f64 = 0.0;
            for form in if forms.is_empty() { vec![word.value.as_str()] } else { forms } {
                let text = db.fold(lang, form);
                let mut score = ratio(&q, &strip(&text));
                if phonetic {
                    score = (score + ratio(&q_classes, &sound_classes(&text))) / 2.0;
                }
                best = best.max(score);
            }
            if best >= cutoff {
                hits.push((best, w));
            }
        }
    }
    let name = |w: Id| (db.langs[db.words[w].lang].name.as_str(), db.words[w].value.as_str());
    hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then_with(|| name(a.1).cmp(&name(b.1))));
    hits.truncate(limit);
    hits
}
