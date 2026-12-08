//! Lexer and parser for `.pill` files; builds the model while parsing.
use crate::model::{is_word_char, Db, Id, Kind, Val};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Eq,
    Derive,
    Related,
    Plus,
    Sep,
    LUnion,
    RUnion,
    Token(String),
    Lang(String),
    Comment(String),
    Meta(String),
    Tag(String),
    Paren,
}

/// Why parsing stopped: `// IGNORE` or an error
#[derive(Debug)]
pub enum Stop {
    Ignore,
    Err(String),
}

type R<T> = Result<T, Stop>;

fn err<T>(msg: impl Into<String>) -> R<T> {
    Err(Stop::Err(msg.into()))
}

/// text up to (excluding) the first `close`, if it comes before a newline
fn until(cs: &[char], from: usize, close: char) -> Option<usize> {
    cs[from..].iter().take_while(|&&c| c != '\n').position(|&c| c == close).map(|p| from + p)
}

fn run(cs: &[char], from: usize, f: impl Fn(char) -> bool) -> usize {
    from + cs[from..].iter().take_while(|&&c| f(c)).count()
}

/// end of `\w+\s*` when a `:` follows: the language prefix `sa:`
fn lang_end(cs: &[char], i: usize) -> Option<usize> {
    let j = run(cs, i, is_word_char);
    let k = run(cs, j, char::is_whitespace);
    (j > i && cs.get(k) == Some(&':')).then_some(k)
}

/// Same priorities as the PLY lexer: TAG, META, PAREN, LANG, COMMENT, newline, TOKEN, operators
fn lex(line: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = line.chars().collect();
    let s = |a: usize, b: usize| cs[a..b].iter().collect::<String>();
    let (mut i, mut toks) = (0, vec![]);
    while i < cs.len() {
        let c = cs[i];
        let tag = (c == '#').then(|| run(&cs, i + 1, char::is_whitespace)).filter(|&j| run(&cs, j, is_word_char) > j);
        let (tok, end) = if c == ' ' || c == '\t' || c == '\n' {
            i += 1;
            continue;
        } else if let Some(j) = tag {
            let k = run(&cs, j, is_word_char);
            (Tok::Tag(s(j, k)), k)
        } else if c == '/' && cs.get(i + 1) == Some(&'/') {
            let end = run(&cs, i, |c| c != '\n');
            (Tok::Meta(s(i + 2, end)), end)
        } else if let (true, Some(e)) = (c == '(', until(&cs, i, ')')) {
            (Tok::Paren, e + 1)
        } else if let Some(k) = lang_end(&cs, i) {
            (Tok::Lang(s(i, k)), k + 1)
        } else if let (true, Some(e)) = (c == '[', until(&cs, i, ']')) {
            (Tok::Comment(s(i + 1, e)), e + 1)
        } else if is_word_char(c) || "'/.".contains(c) {
            let end = run(&cs, i, |c| is_word_char(c) || "'/.".contains(c));
            (Tok::Token(s(i, end)), end)
        } else {
            match c {
                '-' if cs.get(i + 1) == Some(&'>') => (Tok::Derive, i + 2),
                '{' => (Tok::LUnion, i + 1),
                '}' => (Tok::RUnion, i + 1),
                '=' => (Tok::Eq, i + 1),
                '~' => (Tok::Related, i + 1),
                '+' => (Tok::Plus, i + 1),
                ',' => (Tok::Sep, i + 1),
                _ => return Err(format!("Illegal character {c:?}")),
            }
        };
        toks.push(tok);
        i = end;
    }
    Ok(toks)
}

struct P<'a> {
    db: &'a mut Db,
    toks: Vec<Tok>,
    pos: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn syntax<T>(&self) -> R<T> {
        err(format!("Syntax error at token {:?}", self.peek()))
    }

    /// `// SRC x`, `// NOSRC`, `// LANG x`, `// IGNORE`; anything else is a plain comment
    fn directive(&mut self, meta: &str) -> R<()> {
        let meta = meta.trim();
        let (name, arg) = meta.split_once(char::is_whitespace).unwrap_or((meta, ""));
        let arg = arg.trim();
        match name {
            "SRC" => self.db.source = (!arg.is_empty()).then(|| arg.to_string()),
            "NOSRC" => self.db.source = None,
            "LANG" if arg.is_empty() => return err("// LANG needs a language"),
            "LANG" => self.db.default_lang = arg.into(),
            "IGNORE" => return Err(Stop::Ignore),
            _ => {}
        }
        Ok(())
    }

    /// word chain: `a -> b = c, d` is left associative, each relationship yields its right side
    fn line(&mut self) -> R<()> {
        let mut left = self.group()?;
        let mut meta_done = false;
        while let Some(kind) = match self.peek() {
            Some(Tok::Derive) => Some(Kind::Derived),
            Some(Tok::Eq) => Some(Kind::Equals),
            Some(Tok::Related) => Some(Kind::Related),
            _ => None,
        } {
            self.pos += 1;
            let comment = match self.peek() {
                Some(Tok::Comment(c)) => Some(c.clone()),
                _ => None,
            };
            self.pos += comment.is_some() as usize;
            let right = self.group()?;
            if let Some(Tok::Meta(m)) = self.peek().cloned() {     // the directive wins over the pending relationship
                self.directive(&m)?;
                self.pos += 1;
                meta_done = true;
            }
            match (&left, &right) {
                (Some(l), Some(r)) if l != r || matches!(l, Val::Group(_)) => self.db.relate(kind, l, r, comment.as_deref()),
                (Some(_), Some(_)) => return err("self-referencing relationship is not allowed"),
                _ => return err("a relationship needs a word on both sides"),
            }
            left = right;
        }
        if let (false, Some(Tok::Meta(m))) = (meta_done, self.peek().cloned()) {
            self.directive(&m)?;
            self.pos += 1;
        }
        if self.pos < self.toks.len() {
            return self.syntax();
        }
        Ok(())
    }

    fn group(&mut self) -> R<Option<Val>> {
        let first = self.operand()?;
        if self.peek() != Some(&Tok::Sep) {
            return Ok(first);
        }
        let mut ids = vec![];
        let mut item = first;
        loop {
            match item {
                Some(Val::Word(w)) => ids.push(w),
                _ => return err("group item is empty"),
            }
            if self.peek() != Some(&Tok::Sep) {
                return Ok(Some(Val::Group(ids)));
            }
            self.pos += 1;
            item = self.operand()?;
        }
    }

    fn operand(&mut self) -> R<Option<Val>> {
        match self.peek() {
            Some(Tok::Lang(_) | Tok::Token(_) | Tok::Paren) => Ok(Some(Val::Word(self.word()?))),
            _ => Ok(None),
        }
    }

    /// `[lang:] text [(ignored)] [comment] #tag {a+b}`
    fn word(&mut self) -> R<Id> {
        let lang = match self.peek().cloned() {
            Some(Tok::Lang(l)) => {
                self.pos += 1;
                l
            }
            _ => self.db.default_lang.clone(),
        };
        let mut parts = vec![];
        loop {
            match self.peek().cloned() {
                Some(Tok::Token(t)) => parts.push(t),
                Some(Tok::Paren) => {}
                _ => break,
            }
            self.pos += 1;
        }
        if parts.is_empty() {
            return self.syntax();
        }
        let lang = self.db.lang(&lang);
        let w = self.db.add_word(lang, &parts.join(" "));
        loop {
            match self.peek().cloned() {
                Some(Tok::Paren) => {}
                Some(Tok::Comment(c)) => self.db.words[w].meta.comments.add(&c),
                Some(Tok::Tag(t)) => self.db.add_tag(w, &t),
                Some(Tok::LUnion) => self.union(w)?,
                _ => return Ok(w),
            }
            self.pos += 1;
        }
    }

    /// `{a + b}`: components default to the language of the word (the closing `}` is consumed by the caller)
    fn union(&mut self, w: Id) -> R<()> {
        let saved = std::mem::replace(&mut self.db.default_lang, self.db.langs[self.db.words[w].lang].name.clone());
        self.pos += 1;
        let mut comps = vec![];
        loop {
            if !matches!(self.peek(), Some(Tok::Lang(_) | Tok::Token(_) | Tok::Paren)) {
                return self.syntax();
            }
            comps.push(self.word()?);
            match self.peek() {
                Some(Tok::Plus) => self.pos += 1,
                Some(Tok::RUnion) if comps.len() > 1 => break,
                _ => return self.syntax(),
            }
        }
        self.db.default_lang = saved;
        self.db.add_union(w, comps);
        Ok(())
    }
}

/// parse one statement (the model and parser state in `db` are updated as it goes)
pub fn parse_line(db: &mut Db, text: &str) -> Result<(), Stop> {
    let toks = lex(text).map_err(Stop::Err)?;
    P { db, toks, pos: 0 }.line()
}

fn strip_comment(line: &str) -> &str {
    // a `//` inside `[...]` stays
    let cs: Vec<char> = line.chars().collect();
    let mut kept = String::new();
    let mut i = 0;
    while i < cs.len() {
        match (cs[i] == '[').then(|| until(&cs, i, ']')).flatten() {
            Some(end) => {
                kept += &"_".repeat(end + 1 - i);
                i = end + 1;
            }
            None => {
                kept.push(cs[i]);
                i += 1;
            }
        }
    }
    match kept.find("//") {
        Some(b) => line.char_indices().nth(kept[..b].chars().count()).map_or(line, |(p, _)| &line[..p]),
        None => line,
    }
}

fn continues(code: &str) -> bool {
    ["->", "=", "~", ","].iter().any(|op| code.ends_with(op))
}

/// (first line number, text); a line ending in `->`, `=`, `~` or `,` continues on the next
pub fn statements(lines: &[&str]) -> Vec<(usize, String)> {
    let (mut out, mut parts, mut start) = (vec![], Vec::<&str>::new(), None);
    for (i, &line) in lines.iter().enumerate() {
        let lineno = i + 1;
        if !parts.is_empty() && (line.trim().is_empty() || line.trim_start().starts_with("//")) {
            continue;
        }
        let code = strip_comment(line).trim_end();
        let mut text = line.to_string();
        if !parts.is_empty() || continues(code) {
            start.get_or_insert(lineno);
            if continues(code) {
                parts.push(code);
                continue;
            }
            parts.push(line.trim());
            text = parts.join(" ");
            parts.clear();
        }
        out.push((start.take().unwrap_or(lineno), text));
    }
    if !parts.is_empty() {
        out.push((start.unwrap(), parts.join(" ")));
    }
    out
}

pub fn parse_file(db: &mut Db, path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut result = Ok(());
    for (lineno, text) in statements(&lines) {
        match parse_line(db, &text) {
            Ok(()) => {}
            Err(Stop::Ignore) => break,
            Err(Stop::Err(e)) => {
                result = Err(format!("{}:{lineno}: {e}", path.display()));
                break;
            }
        }
    }
    db.source = None;           // directives end with the file
    db.default_lang = "en".into();
    result
}

/// `.pill` files: a directory's files (sorted) before its subdirectories (sorted)
pub fn get_pills(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    let files = entries.iter().filter(|p| !p.is_dir() && p.extension().is_some_and(|e| e == "pill")).cloned();
    let subs = entries.iter().filter(|p| p.is_dir()).flat_map(|p| get_pills(p));
    files.chain(subs).collect()
}

pub fn db_dir() -> PathBuf {
    std::env::var_os("ETYMOLOG_DB").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../db"))
}

pub fn load_db() -> Result<Db, String> {
    let mut db = Db::new();
    for f in get_pills(&db_dir()) {
        parse_file(&mut db, &f)?;
    }
    Ok(db)
}
