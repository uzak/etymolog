use etymolog::model::{Db, Kind};
use etymolog::parser::{parse_file, parse_line, Stop};

fn db(lines: &[&str]) -> Db {
    let mut db = Db::new();
    for l in lines {
        parse_line(&mut db, l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
    }
    db
}

fn fails(lines: &[&str]) -> bool {
    let mut d = Db::new();
    lines.iter().any(|l| matches!(parse_line(&mut d, l), Err(Stop::Err(_))))
}

/// is there a relationship `left kind right` (`lang:value` keys)?
fn has(db: &Db, kind: Kind, left: &str, right: &str) -> bool {
    let word = |k: &str| {
        let (l, v) = k.split_once(':').unwrap();
        db.find_lang(l).and_then(|l| db.get_word(l, v))
    };
    let (l, r) = (word(left).unwrap(), word(right).unwrap());
    db.rels.iter().any(|x| x.kind == kind && ((x.left == l && x.right == r) || (kind != Kind::Derived && x.left == r && x.right == l)))
}

fn count(db: &Db) -> usize {
    db.rels.len()
}

fn words(db: &Db, lang: &str) -> usize {
    db.langs[db.find_lang(lang).unwrap()].words.len()
}

#[test]
fn words_and_languages() {
    let d = db(&["w", "test:w", "w z", "test:w z"]);
    assert_eq!(words(&d, "en"), 2);
    assert_eq!(words(&d, "test"), 2);
    assert!(d.find_lang("TEST").is_some());
    assert!(fails(&["en:big de:Schiff"]));
    assert!(fails(&["en:big en:ship"]));
    assert!(fails(&[".lang:word"]));
}

#[test]
fn groups() {
    let d = db(&["w1, w2, w3"]);
    assert_eq!(words(&d, "en"), 3);
    assert!(fails(&["a, "]));
}

#[test]
fn chains_and_groups() {
    let d = db(&["w1 -> w2 -> w3"]);
    assert!(has(&d, Kind::Derived, "en:w1", "en:w2") && has(&d, Kind::Derived, "en:w2", "en:w3"));
    assert_eq!(count(&d), 2);
    let d = db(&["w1 ~ w2, w3"]);
    assert!(has(&d, Kind::Related, "en:w1", "en:w2") && has(&d, Kind::Related, "en:w1", "en:w3"));
    let d = db(&["w1,w2 -> w3"]);     // only the last member of a left group
    assert!(has(&d, Kind::Derived, "en:w2", "en:w3") && !has(&d, Kind::Derived, "en:w1", "en:w3"));
    let d = db(&["w1 -> w2,w3 = w5 -> w6"]);
    assert!(has(&d, Kind::Derived, "en:w1", "en:w2") && has(&d, Kind::Derived, "en:w1", "en:w3"));
    assert!(has(&d, Kind::Equals, "en:w3", "en:w5") && has(&d, Kind::Derived, "en:w5", "en:w6"));
    assert_eq!(count(&d), 4);
    let d = db(&["w0, w1 = w2 -> w3 ~ w4, w5"]);
    assert!(has(&d, Kind::Equals, "en:w1", "en:w2") && has(&d, Kind::Derived, "en:w2", "en:w3"));
    assert!(has(&d, Kind::Related, "en:w3", "en:w4") && has(&d, Kind::Related, "en:w3", "en:w5"));
    assert_eq!(count(&d), 4);
    let d = db(&["w1 = w2 w3, w4"]);
    assert!(has(&d, Kind::Equals, "en:w1", "en:w2 w3") && has(&d, Kind::Equals, "en:w1", "en:w4"));
}

#[test]
fn symmetric_relationships_are_stored_once() {
    assert_eq!(count(&db(&["w1 = w2", "w2 = w1", "w1 = w2"])), 1);
    assert_eq!(count(&db(&["w1 -> w2", "w2 -> w1"])), 2);
}

#[test]
fn bad_relationships() {
    for l in ["a = a", "a -> a", "a ~ a", "a =[c1] a", "a -> [c]", "a = -> b", "a ->", "a ->[c1][c2] b", "[c1][c2]"] {
        assert!(fails(&[l]), "{l}");
    }
}

#[test]
fn comments() {
    let d = db(&["a [@de Etwas] [plain]", "b = [@sk bohyna] c", "x [@de] [x@y z]", "a -> b [c1][c2]"]);
    assert_eq!(d.words[0].meta.comments.strs(), ["[@de Etwas]", "[plain]"]);
    assert_eq!(d.rels[0].meta.comments.strs(), ["[@sk bohyna]"]);
    assert_eq!(d.words[3].meta.comments.strs(), ["[@de]", "[x@y z]"]);
    assert_eq!(d.words[1].meta.comments.strs(), ["[c1]", "[c2]"]);
    let d = db(&["a ->[b] c, d, e "]);
    assert!(d.rels.iter().all(|r| r.meta.comments.strs() == ["[b]"]) && count(&d) == 3);
}

#[test]
fn unions() {
    let d = db(&["value {a + b+c+d}", "a {de:b + sk:c}", "sa:x {y + z}", "ab {a + b}", "ab {a + b}"]);
    assert_eq!(d.union_str(0), "a+b+c+d");
    assert_eq!(d.union_str(1), "de:b+sk:c");
    assert_eq!(d.unions.len(), 4);        // the second `ab {a+b}` is the same union
    assert!(d.find_lang("sa").and_then(|l| d.get_word(l, "z")).is_some());
    assert!(fails(&["a {}"]) && fails(&["a {b}"]));
    let d = db(&["_:Dniester {sa:Danu+Ister}"]);
    assert_eq!(d.union_str(0), "sa:Danu+Ister");
}

#[test]
fn inline_comments_and_tags() {
    let d = db(&["a = b (comment) c d", "(ic) word", "word [comment] (ic)", "x #b # c", "a ->b # c", "p,q # t"]);
    assert!(d.find_lang("en").and_then(|l| d.get_word(l, "b c d")).is_some());
    assert!(d.find_lang("en").and_then(|l| d.get_word(l, "word")).is_some());
    assert_eq!(d.tags, ["b", "c", "t"]);
    assert_eq!(d.words[d.find_lang("en").and_then(|l| d.get_word(l, "q")).unwrap()].tags.len(), 1);
}

#[test]
fn directives() {
    let mut d = db(&["w1", "// SRC http://x", "w2", "// LANG sk", "fire ~ sa:agni -> oheň", "// NOSRC", "w3"]);
    assert!(d.words[0].meta.sources.is_empty() && d.words[1].meta.sources.contains("http://x"));
    assert!(d.find_lang("sk").is_some() && d.find_lang("sa").is_some());
    assert!(d.words.last().unwrap().meta.sources.is_empty());
    parse_line(&mut d, "// SRC s1").ok();
    parse_line(&mut d, "a -> b").ok();
    parse_line(&mut d, "// SRC s2").ok();
    parse_line(&mut d, "a -> b").ok();
    assert_eq!(d.rels.last().unwrap().meta.sources.len(), 2);
    assert!(fails(&["// LANG"]));
    assert!(!fails(&["// SRCfoo", "// LANGUAGES to check"]));
    assert!(matches!(parse_line(&mut d, "// IGNORE"), Err(Stop::Ignore)));
}

#[test]
fn trailing_directive_applies_to_the_relationship() {
    let d = db(&["a -> b // SRC x"]);
    assert!(d.words[0].meta.sources.is_empty() && d.rels[0].meta.sources.contains("x"));
}

#[test]
fn case_rules() {
    let d = db(&["_:usa", "_:Usa", "en:Go", "to go", "go", "sa:han/hanti", "sk:Cierny"]);
    assert_eq!(words(&d, "_"), 2);
    assert_eq!(words(&d, "en"), 1);
    let en = d.find_lang("en").unwrap();
    assert_eq!(d.words[d.get_word(en, "go").unwrap()].value, "to go");
    let sa = d.find_lang("sa").unwrap();
    assert_eq!(d.get_words(sa, "hanti").len(), 1);
    assert_eq!(d.get_words(sa, "han").len(), 1);
    assert_eq!(d.words[d.get_words(d.find_lang("sk").unwrap(), "čierny")[0]].value, "čierny");
}

#[test]
fn homonyms() {
    let d = db(&["bear", "bear1", "bear2", "bearing"]);
    assert_eq!(d.get_words(d.find_lang("en").unwrap(), "bear").len(), 3);
}

fn parse_text(text: &str) -> Result<Db, String> {
    let path = std::env::temp_dir().join(format!("etymolog-test-{}-{}.pill", std::process::id(), text.len()));
    std::fs::write(&path, text).unwrap();
    let mut d = Db::new();
    let r = parse_file(&mut d, &path).map(|_| d);
    std::fs::remove_file(&path).ok();
    r
}

#[test]
fn continued_lines() {
    let one = parse_text("sa:a -> sa:b = lat:c\n").unwrap();
    for text in ["sa:a ->\n  sa:b =\n  lat:c\n", "sa:a -> // why\n\n// note\n  sa:b =\n lat:c\n"] {
        assert_eq!(parse_text(text).unwrap().rels.len(), one.rels.len());
    }
    assert_eq!(parse_text("sa:a -> sa:b\n    sa:b -> sa:c\n").unwrap().rels.len(), 2);
    let d = parse_text("sa:a = [see // here] sa:b -> // x\n sa:c\n").unwrap();
    assert_eq!(d.rels.len(), 2);
}

#[test]
fn errors_report_file_and_first_line() {
    let e = parse_text("sa:a -> sa:b\nsa:c ->\n  sa:c\n").err().unwrap();
    assert!(e.contains(".pill:2:"), "{e}");
    assert!(parse_text("sa:a ->\n").err().unwrap().contains(".pill:1:"));
    assert!(parse_text("a\n// IGNORE\nb ->\n").is_ok());
}

#[test]
fn pill_files_come_in_sorted_order() {
    let dir = std::env::temp_dir().join(format!("etymolog-pills-{}", std::process::id()));
    for f in ["b/z.pill", "b/a.pill", "a/m.pill", "c.pill", "x.txt"] {
        let p = dir.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }
    let got: Vec<_> = etymolog::parser::get_pills(&dir).iter().map(|p| p.strip_prefix(&dir).unwrap().to_str().unwrap().to_string()).collect();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(got, ["c.pill", "a/m.pill", "b/a.pill", "b/z.pill"]);
}
