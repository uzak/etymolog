use etymolog::{output, parser};
use std::process::exit;

const USAGE: &str = "usage: details [-h] [--sc] [-s] [-S] word";

fn usage_error(msg: &str) -> ! {
    eprintln!("{USAGE}\ndetails: error: {msg}");
    exit(2)
}

fn main() {
    let (mut sc, mut similar, mut suggest, mut word) = (false, false, false, None);
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}\n\n  word  word prefixed by language, e.g.: en:waters\n  --sc  no comments\n  -s    also list similar-looking words\n  -S    like -s, but compare sound across other languages");
                return;
            }
            "--sc" => sc = true,
            "-s" | "--similar" => similar = true,
            "-S" | "--suggest" => suggest = true,
            _ if word.is_none() => word = Some(a),
            _ => usage_error(&format!("unrecognized arguments: {a}")),
        }
    }
    let Some(arg) = word else { usage_error("the following arguments are required: word") };
    let db = parser::load_db().unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1)
    });
    let (lang, word) = match arg.split_once(':') {
        Some((l, w)) if !l.is_empty() && !w.is_empty() && !w.contains(':') => (l, w),
        Some(_) => usage_error("expected [lang:]word, e.g. en:waters"),
        None => ("en", arg.as_str()),
    };
    let Some(lang) = db.find_lang(lang) else { usage_error(&format!("unknown language: {lang}")) };
    let word = etymolog::model::translate(&db.langs[lang].name, word);
    let words = db.get_words(lang, &word);
    if words.is_empty() {
        println!("`{}:{word}` not found", db.langs[lang].name);
    }
    for &w in &words {
        print!("{}", output::pretty_print(&db, w, !sc));
    }
    if similar || suggest {
        print!("{}", output::similar_str(&db, &word, lang, &words, suggest));
    }
}
