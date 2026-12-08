use etymolog::json::{strs, J};
use etymolog::model::{Db, Kind};
use etymolog::parser;
use std::process::{exit, Command};

/// number of commits of the checkout, `null` if git is unavailable
fn rev_no() -> J {
    let out = Command::new("git").args(["rev-list", "--count", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR")).output().ok().filter(|o| o.status.success());
    out.and_then(|o| String::from_utf8(o.stdout).ok()?.trim().parse().ok()).map_or(J::Null, J::Int)
}

fn stats(db: &Db, verbose: bool) {
    let mut langs: Vec<_> = db.langs.iter().collect();
    langs.sort_by_key(|l| std::cmp::Reverse(l.words.len()));
    for l in langs {
        println!("Language: {} {}", l.name, l.words.len());
    }
    println!("Union ({})", db.unions.len());
    if verbose {
        for (i, u) in db.unions.iter().enumerate() {
            println!("\t{} {{{}}}", db.word_str(u.word), db.union_str(i));
        }
    }
    for kind in [Kind::Derived, Kind::Equals, Kind::Related] {
        let rels = db.all_rels(kind);
        println!("Relationship {} ({})", kind.name(), rels.len());
        if verbose {
            rels.iter().for_each(|&r| println!("\t{}", db.rel_str(r)));
        }
    }
    println!("Tags ({}): {}", db.tags.len(), db.tags.join(", "));
}

fn export_json(db: &Db) {
    let sources_and_comments = |m: &etymolog::model::Meta| (strs(m.comments.sorted()), strs(m.sources.iter().map(|s| s.as_str())));
    let words = db.langs.iter().flat_map(|l| &l.words).map(|&w| {
        let word = &db.words[w];
        let (comments, sources) = sources_and_comments(&word.meta);
        J::Obj(vec![("lang", J::Str(db.langs[word.lang].name.clone())), ("value", J::Str(word.value.clone())),
                    ("comments", comments), ("sources", sources), ("tags", strs(word.tags.iter().map(|t| t.as_str())))])
    }).collect();
    let rels = |kind| J::Arr(db.all_rels(kind).into_iter().map(|r| {
        let rel = &db.rels[r];
        let (comments, sources) = sources_and_comments(&rel.meta);
        J::Obj(vec![("left", J::Str(db.key(rel.left))), ("right", J::Str(db.key(rel.right))),
                    ("comments", comments), ("sources", sources)])
    }).collect());
    let unions = db.unions.iter().map(|u| J::Obj(vec![
        ("word", J::Str(db.key(u.word))),
        ("components", J::Arr(u.comps.iter().map(|&c| J::Str(db.key(c))).collect())),
    ])).collect();
    let result = J::Obj(vec![
        ("words", J::Arr(words)),
        ("relationships", J::Obj(vec![("derived", rels(Kind::Derived)), ("related", rels(Kind::Related)), ("equals", rels(Kind::Equals))])),
        ("unions", J::Arr(unions)),
        ("version", rev_no()),
    ]);
    println!("{}", result.dumps());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |short: &str, long: &str| args.iter().any(|a| a == short || a == long);
    if flag("-h", "--help") || args.iter().any(|a| !["-v", "--verbose", "-j", "--json"].contains(&a.as_str())) {
        let usage = "usage: dump [-h] [-v] [-j]";
        if flag("-h", "--help") {
            println!("{usage}");
            return;
        }
        eprintln!("{usage}");
        exit(2);
    }
    let db = parser::load_db().unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1)
    });
    if flag("-j", "--json") {
        export_json(&db);
    } else {
        stats(&db, flag("-v", "--verbose"));
    }
}
