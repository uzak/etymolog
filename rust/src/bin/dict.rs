use etymolog::{output, parser};
use std::process::exit;

const USAGE: &str = "usage: dict [-h] [--sc] lang";

fn usage_error(msg: &str) -> ! {
    eprintln!("{USAGE}\ndict: error: {msg}");
    exit(2)
}

fn main() {
    let (mut sc, mut lang) = (false, None);
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}\n\n  lang  language, e.g.: sk\n  --sc  suppress comments");
                return;
            }
            "--sc" => sc = true,
            _ if lang.is_none() => lang = Some(a),
            _ => usage_error(&format!("unrecognized arguments: {a}")),
        }
    }
    let Some(name) = lang else { usage_error("the following arguments are required: lang") };
    let db = parser::load_db().unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1)
    });
    let Some(lang) = db.find_lang(&name) else { usage_error(&format!("unknown language: {name}")) };
    output::init_locale();
    print!("{}", output::dictionary(&db, lang, !sc));
}
