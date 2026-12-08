use etymolog::json::{strs, J};
use etymolog::lookup::{ratio, similar, sound_classes, strip};
use etymolog::model::Db;
use etymolog::output::{dictionary, pretty_print};
use etymolog::parser::parse_line;

fn db(lines: &[&str]) -> Db {
    let mut db = Db::new();
    for l in lines {
        assert!(parse_line(&mut db, l).is_ok(), "{l}");
    }
    db
}

fn show(db: &Db, lang: &str, word: &str, incl: bool) -> String {
    let l = db.find_lang(lang).unwrap();
    pretty_print(db, db.get_word(l, word).unwrap(), incl)
}

#[test]
fn comments_are_stacked_one_per_line() {
    let d = db(&["t:a [x] [y]"]);
    assert!(show(&d, "t", "a", true).contains(" => t:a\n    [x]\n    [y]\n"));
    let d = db(&["t:a = [r1] t:b", "t:a = [r2] t:b", "t:b [w]"]);
    assert!(show(&d, "t", "a", true).contains("    = t:b\n        [r1]\n        [r2]\n        [w]\n"));
    let d = db(&["t:a -> [why] t:b"]);
    assert!(show(&d, "t", "a", true).contains("    -> t:b\n        [why]\n"));
    let d = db(&["t:p -> [first] t:a", "t:p -> [second] t:a"]);
    assert!(show(&d, "t", "a", true).contains("      | [first]\n      | [second]\n"));
    let d = db(&["t:p -> [c1] t:a [c2]", "t:a = [c3] t:b [c4]", "t:a ~ [c5] t:c", "t:a -> [c6] t:d", "t:ab {a+b}"]);
    assert!(!show(&d, "t", "a", false).contains('['));
}

#[test]
fn union_derivations_are_shown() {
    let d = db(&["t:ab {a+b}", "t:ab -> t:c"]);
    let out = show(&d, "t", "a", true);
    assert!(out.contains("+ t:ab") && out.contains("-> t:c"));
}

#[test]
fn cycles_terminate() {
    let d = db(&["t:a -> t:b", "t:b -> t:a"]);
    assert!(!show(&d, "t", "a", true).is_empty());
    assert!(dictionary(&d, d.find_lang("t").unwrap(), true).contains("* a"));
}

#[test]
fn dictionary_lists_one_ancestor_chain_per_line() {
    let d = db(&["t:a -> t:w", "t:b -> t:w", "t:c -> t:b"]);
    assert!(dictionary(&d, d.find_lang("t").unwrap(), true).contains("* w\n    -> t:a\n    -> t:b -> t:c\n"));
}

#[test]
fn dictionary_sorting() {
    let d = db(&["en:gold", "en:to go", "en:glow", "en:go"]);
    let out = dictionary(&d, d.find_lang("en").unwrap(), true);
    let entries: Vec<_> = out.lines().filter_map(|l| l.strip_prefix("* ")).collect();
    assert_eq!(entries, ["glow", "to go", "gold"]);
    let d = db(&["t:b", "t:az/zz", "t:c", "t:aa"]);
    let out = dictionary(&d, d.find_lang("t").unwrap(), true);
    assert_eq!(out.lines().filter_map(|l| l.strip_prefix("* ")).collect::<Vec<_>>(), ["aa", "az/zz", "b", "c"]);
}

#[test]
fn normalisation() {
    assert_eq!(strip("phósphóros"), "phosphoros");
    assert_eq!(strip("Čierny"), "cierny");
    assert_eq!(sound_classes("bhas"), "PVS");
    assert_eq!(sound_classes("phos"), "PVS");
    assert_eq!(sound_classes("mm"), "N");
}

#[test]
fn ratio_matches_difflib() {
    assert_eq!(ratio("watr", "water"), 2.0 * 4.0 / 9.0);
    assert_eq!(ratio("", ""), 1.0);
    assert_eq!(ratio("abcd", "bcdxabcd"), 2.0 * 4.0 / 12.0);
    assert_eq!(ratio("ab", "ba"), 0.5);
}

#[test]
fn similar_words() {
    let d = db(&["en:water", "en:war", "en:zebra", "gr:phos", "sa:bhas", "sa:han/hanti", "en:to go"]);
    let (en, gr, sa) = (d.find_lang("en").unwrap(), d.find_lang("gr").unwrap(), d.find_lang("sa").unwrap());
    let vals = |h: Vec<(f64, usize)>| h.iter().map(|&(_, w)| d.words[w].value.clone()).collect::<Vec<_>>();
    assert_eq!(vals(similar(&d, "watr", &[en], false, 0.7, 10, &[])), ["water", "war"]);
    assert!(similar(&d, "bhas", &[gr], false, 0.6, 10, &[]).is_empty());
    assert_eq!(vals(similar(&d, "bhas", &[gr], true, 0.6, 10, &[])), ["phos"]);
    assert_eq!(similar(&d, "hanti", &[sa], false, 0.7, 10, &[])[0].0, 1.0);
    assert_eq!(vals(similar(&d, "go", &[en], false, 0.7, 10, &[])), ["to go"]);
    assert_eq!(similar(&d, "a", &[en], false, 0.1, 2, &[]).len(), 2);
}

#[test]
fn json_matches_python_dumps() {
    let j = J::Obj(vec![("a", strs(["é", "\"q\"", "\u{1F600}", "\u{7f}", "\n"])), ("b", J::Arr(vec![])), ("c", J::Null), ("d", J::Int(3))]);
    assert_eq!(j.dumps(), "{\n  \"a\": [\n    \"\\u00e9\",\n    \"\\\"q\\\"\",\n    \"\\ud83d\\ude00\",\n    \"\\u007f\",\n    \"\\n\"\n  ],\n  \"b\": [],\n  \"c\": null,\n  \"d\": 3\n}");
}
