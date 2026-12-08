//! Text reports for one word (`details`) and one language (`dict`).
//! Everything is sorted by key, so the output does not change between runs.
use crate::lookup;
use crate::model::{Db, Id, Kind};
use std::collections::HashSet;
use std::fmt::Write;

/// one line per comment, in the order of the given comment lists
fn comment_lines(indent: &str, lists: &[Vec<String>]) -> Vec<String> {
    lists.iter().flatten().map(|c| format!("{indent}{c}")).collect()
}

fn sp(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!(" {text}") }
}

/// translations (`=`) or related words (`~`) of a word, one line per language, those with comments on their own
pub fn translations_str(db: &Db, w: Id, kind: Kind, ignore: &HashSet<Id>, indent: &str, oneline: bool, incl: bool) -> String {
    let rels = if kind == Kind::Equals { &db.words[w].equals } else { &db.words[w].related };
    let (mut plain, mut commented) = (vec![], vec![]);
    for &r in rels {
        let rel = &db.rels[r];
        let o = if rel.left == w { rel.right } else { rel.left };
        if ignore.contains(&o) {
            continue;
        }
        if (!oneline && !rel.meta.comments.is_empty()) || !db.words[o].meta.comments.is_empty() {
            commented.push((db.key(o), r, o));
        } else {
            plain.push((db.key(o), r, o));
        }
    }
    plain.sort();
    commented.sort();
    let mut lines: Vec<String> = vec![];
    let mut by_lang: Vec<(Id, Vec<&str>)> = vec![];
    for &(_, _, o) in &plain {
        match by_lang.last_mut() {
            Some((l, vals)) if *l == db.words[o].lang => vals.push(&db.words[o].value),
            _ => by_lang.push((db.words[o].lang, vec![&db.words[o].value])),
        }
    }
    let first: Vec<String> = by_lang.iter()
        .map(|(l, vals)| format!("{indent}{} {}:{}", kind.symbol(), db.langs[*l].name, vals.join(", "))).collect();
    if !first.is_empty() {
        lines.push(first.join("\n"));
    }
    for (_, r, o) in commented {
        lines.push(format!("{indent}{} {}", kind.symbol(), db.word_str(o)));
        if incl {
            let lists = [db.rels[r].meta.comments.strs(), db.words[o].meta.comments.strs()];
            lines.extend(comment_lines(&format!("{indent}    "), &lists));
        }
    }
    lines.join("\n")
}

fn tx(db: &Db, w: Id, incl: bool) -> String {
    translations_str(db, w, Kind::Equals, &HashSet::new(), "", true, incl)
}

fn sorted_by_word(db: &Db, rels: &[Id], side: impl Fn(Id) -> Id) -> Vec<Id> {
    let mut v = rels.to_vec();
    v.sort_by_key(|&r| db.word_str(side(r)));
    v
}

/// ancestors, oldest first
fn parents(db: &Db, out: &mut String, w: Id, incl: bool, path: &mut Vec<Id>) {
    path.push(w);
    let word = &db.words[w];
    for r in sorted_by_word(db, &word.derived_from, |r| db.rels[r].left) {
        let l = db.rels[r].left;
        if path.contains(&l) {      // cycle in data
            continue;
        }
        parents(db, out, l, incl, path);
        if db.words[l].unions.is_empty() {
            writeln!(out, "    {} {}", db.word_str(l), tx(db, l, incl)).unwrap();
        } else {
            print_unions(db, out, l, "   ", true, incl);
        }
        let lines: Vec<String> = if incl {
            db.rels[r].meta.comments.strs().iter().map(|c| format!("      | {c}")).collect()
        } else {
            vec![]
        };
        writeln!(out, "{}", if lines.is_empty() { "      | ".into() } else { lines.join("\n") }).unwrap();
    }
    if word.derived_from.is_empty() {
        out.push_str("      * \n      |\n");
    }
    path.pop();
}

fn derived_details(db: &Db, out: &mut String, w: Id, indent: &str, seen: &mut HashSet<Id>, incl: bool, path: &mut Vec<Id>) {
    path.push(w);
    for d in sorted_by_word(db, &db.words[w].derives_to, |r| db.rels[r].right) {
        let rel = &db.rels[d];
        let r = rel.right;
        if path.contains(&r) {      // cycle in data
            continue;
        }
        let pad = " ".repeat(indent.len() + 4 + db.word_str(r).chars().count());
        let trans = translations_str(db, r, Kind::Equals, seen, &pad, false, incl);
        seen.insert(rel.left);
        writeln!(out, "{indent}-> {}{}", db.word_str(r), sp(trans.trim_start())).unwrap();
        if incl {
            for line in comment_lines(&format!("{indent}    "), &[rel.meta.comments.strs()]) {
                writeln!(out, "{line}").unwrap();
            }
        }
        if !db.words[r].derives_to.is_empty() {
            derived_details(db, out, r, &format!("{indent}  "), seen, incl, path);
        }
    }
    path.pop();
}

fn details(db: &Db, out: &mut String, w: Id, incl: bool) {
    let indent = "    ";
    for &u in &db.words[w].in_unions {
        let uw = db.unions[u].word;
        writeln!(out, "{indent}+ {} {}", db.word_str(uw), tx(db, uw, incl)).unwrap();
        derived_details(db, out, uw, &format!("{indent}  "), &mut HashSet::new(), incl, &mut vec![]);
    }
    derived_details(db, out, w, indent, &mut HashSet::new(), incl, &mut vec![]);
    writeln!(out, "{}", translations_str(db, w, Kind::Related, &HashSet::new(), indent, false, incl)).unwrap();
}

fn print_unions(db: &Db, out: &mut String, w: Id, indent: &str, in_header: bool, incl: bool) {
    for (i, &u) in db.words[w].unions.iter().enumerate() {
        if in_header {
            writeln!(out, "    {} {}", db.word_str(w), tx(db, w, incl)).unwrap();
        } else {
            writeln!(out, "{indent}{}. union: {}", i + 1, db.union_str(u)).unwrap();
        }
        for &c in &db.unions[u].comps {
            writeln!(out, "{indent}   . {} {}", db.word_str(c), tx(db, c, incl)).unwrap();
        }
    }
}

pub fn pretty_print(db: &Db, w: Id, incl: bool) -> String {
    let (indent, mut out) = ("    ", String::new());
    parents(db, &mut out, w, incl, &mut vec![]);
    writeln!(out, " => {}", db.as_str(w, false, false, true)).unwrap();
    if incl {
        for line in comment_lines(indent, &[db.words[w].meta.comments.strs()]) {
            writeln!(out, "{line}").unwrap();
        }
    }
    let t = translations_str(db, w, Kind::Equals, &HashSet::new(), indent, false, incl);
    if !t.is_empty() {
        writeln!(out, "{t}").unwrap();
    }
    print_unions(db, &mut out, w, indent, false, incl);
    details(db, &mut out, w, incl);
    out
}

/// first translation, English preferred: ` = lang:word`
fn hint(db: &Db, w: Id) -> String {
    let others = db.words[w].equals.iter().map(|&r| if db.rels[r].left == w { db.rels[r].right } else { db.rels[r].left });
    let order = |&o: &Id| (db.langs[db.words[o].lang].name != "en", db.langs[db.words[o].lang].name.clone(), db.words[o].value.clone());
    others.min_by_key(order).map_or(String::new(), |o| format!(" = {}", db.key(o)))
}

/// words that look (or, with `suggest`, sound) like `query`; exact matches are skipped
pub fn similar_str(db: &Db, query: &str, lang: Id, exact: &[Id], suggest: bool) -> String {
    let hits = if suggest {     // other languages too, but not English glosses
        let langs: Vec<Id> = (0..db.langs.len()).filter(|&l| l == lang || db.langs[l].name != "en").collect();
        lookup::similar(db, query, &langs, true, 0.6, 10, exact)
    } else {
        lookup::similar(db, query, &[lang], false, 0.7, 10, exact)
    };
    let mut out = if hits.is_empty() { String::new() } else { "similar:\n".to_string() };
    for (score, w) in hits {
        writeln!(out, "  {score:.2} {}{}", db.key(w), hint(db, w)).unwrap();
    }
    out
}

extern "C" {
    fn setlocale(category: i32, locale: *const std::ffi::c_char) -> *mut std::ffi::c_char;
    fn wcsxfrm(dest: *mut i32, src: *const i32, n: usize) -> usize;
}

/// use the process locale for sorting (like Python's `locale.setlocale(LC_ALL, '')`)
pub fn init_locale() {
    let lc_all = if cfg!(target_os = "macos") { 0 } else { 6 };
    unsafe { setlocale(lc_all, c"".as_ptr()) };
}

/// `locale.strxfrm`: a key whose plain comparison gives the locale's collation order
fn strxfrm(s: &str) -> Vec<u32> {
    let src: Vec<i32> = s.chars().map(|c| c as i32).chain([0]).collect();
    unsafe {
        let n = wcsxfrm(std::ptr::null_mut(), src.as_ptr(), 0);
        let mut dest = vec![0i32; n + 1];
        wcsxfrm(dest.as_mut_ptr(), src.as_ptr(), n + 1);
        dest[..n].iter().map(|&c| c as u32).collect()
    }
}

/// every chain of ancestors, one per derivation path
fn derived_paths(db: &Db, w: Id, path: &mut Vec<Id>) -> Vec<Vec<Id>> {
    path.push(w);
    let mut rels: Vec<Id> = db.words[w].derived_from.iter().copied().filter(|&r| !path.contains(&db.rels[r].left)).collect();
    rels.sort_by_key(|&r| db.word_str(db.rels[r].left));
    let mut result = vec![];
    for r in rels {
        let subs = derived_paths(db, db.rels[r].left, path);
        if subs.is_empty() {
            result.push(vec![r]);
        }
        result.extend(subs.into_iter().map(|s| [vec![r], s].concat()));
    }
    path.pop();
    result
}

pub fn dictionary(db: &Db, lang: Id, incl: bool) -> String {
    let (indent, l) = ("    ", &db.langs[lang]);
    let mut out = format!("Dictionary for ``{}`` ({} items):\n", l.name, l.words.len());
    let sort_key = |w: Id| {
        let word = &db.words[w];
        let first = word.forms().first().copied().unwrap_or(&word.value).to_string();
        (strxfrm(&db.fold(lang, &first).to_lowercase()), word.value.clone())
    };
    let mut words: Vec<_> = l.words.iter().map(|&w| (sort_key(w), w)).collect();
    words.sort();
    for (_, w) in words {
        let word = &db.words[w];
        writeln!(out, "* {}", word.value).unwrap();
        for (kind, rels) in [(Kind::Equals, &word.equals), (Kind::Related, &word.related)] {
            if !rels.is_empty() {
                writeln!(out, "{}", translations_str(db, w, kind, &HashSet::new(), indent, false, incl)).unwrap();
            }
        }
        if incl {
            for c in word.meta.comments.strs() {
                writeln!(out, "{indent}{c}").unwrap();
            }
        }
        for chain in derived_paths(db, w, &mut vec![]) {
            let parts: Vec<String> = chain.iter().map(|&r| {
                let rel = &db.rels[r];
                if incl && !rel.meta.comments.is_empty() {
                    format!("-> {} {}", rel.meta.comments.strs().join(" "), db.word_str(rel.left))
                } else {
                    format!("-> {}", db.word_str(rel.left))
                }
            }).collect();
            writeln!(out, "{indent}{}", parts.join(" ")).unwrap();
        }
    }
    out
}
