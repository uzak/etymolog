//! Object model. Words, relationships and unions live in arenas and refer to each other by index.
use std::collections::{BTreeSet, HashMap};

pub type Id = usize;

pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Comments in insertion order; text -> language code of a leading `@xx `.
#[derive(Default)]
pub struct Comments(Vec<(String, Option<String>)>);

impl Comments {
    pub fn add(&mut self, text: &str) {
        let (lang, text) = split_lang(text);
        match self.0.iter_mut().find(|(t, _)| *t == text) {
            Some(e) => e.1 = lang,
            None => self.0.push((text, lang)),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// `[text]` or `[@xx text]`, in insertion order
    pub fn strs(&self) -> Vec<String> {
        let f = |(c, l): &(String, Option<String>)| match l {
            Some(l) => format!("[@{l} {c}]"),
            None => format!("[{c}]"),
        };
        self.0.iter().map(f).collect()
    }
    pub fn sorted(&self) -> BTreeSet<&str> {
        self.0.iter().map(|(c, _)| c.as_str()).collect()
    }
}

/// `@de text` -> (Some("de"), "text"); mirrors the regex `@(\w+)\s+(.+)` (DOTALL)
fn split_lang(text: &str) -> (Option<String>, String) {
    if let Some(rest) = text.strip_prefix('@') {
        let n = rest.find(|c| !is_word_char(c)).unwrap_or(rest.len());
        let (lang, tail) = rest.split_at(n);
        let body = tail.trim_start();
        if n > 0 && body.len() < tail.len() {
            if !body.is_empty() {
                return (Some(lang.into()), body.into());
            }
            if tail.chars().count() > 1 {   // the regex gives one whitespace char back to `.+`
                return (Some(lang.into()), tail.chars().last().unwrap().to_string());
            }
        }
    }
    (None, text.into())
}

#[derive(Default)]
pub struct Meta {
    pub comments: Comments,
    pub sources: BTreeSet<String>,
}

pub struct Word {
    pub value: String,
    pub lang: Id,
    pub meta: Meta,
    pub derived_from: Vec<Id>,
    pub derives_to: Vec<Id>,
    pub equals: Vec<Id>,
    pub related: Vec<Id>,
    pub unions: Vec<Id>,
    pub in_unions: Vec<Id>,
    pub tags: BTreeSet<String>,
}

impl Word {
    /// `han/hanti` -> [han, hanti]; `ango/.ere` -> [ango]
    pub fn forms(&self) -> Vec<&str> {
        self.value.split('/').filter(|f| !f.is_empty() && !f.starts_with('.')).collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Derived,
    Equals,
    Related,
}

impl Kind {
    pub fn symbol(self) -> &'static str {
        match self {
            Kind::Derived => "->",
            Kind::Equals => "=",
            Kind::Related => "~",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Derived => "Derived",
            Kind::Equals => "Equals",
            Kind::Related => "Related",
        }
    }
}

pub struct Rel {
    pub kind: Kind,
    pub left: Id,
    pub right: Id,
    pub meta: Meta,
}

pub struct Union {
    pub word: Id,
    pub comps: Vec<Id>,
}

pub struct Language {
    pub name: String,
    pub words: Vec<Id>,
    keys: HashMap<String, Id>,
}

/// Left-hand and right-hand sides of a relationship while parsing
#[derive(Clone, PartialEq)]
pub enum Val {
    Word(Id),
    Group(Vec<Id>),
}

/// key under which a word is stored: case folded (en, gr), language rules applied (en: no `to `)
pub fn fold(lang: &str, value: &str) -> String {
    let mut v = value.to_string();
    if matches!(lang.to_lowercase().as_str(), "en" | "gr") {
        v = v.to_lowercase();
    }
    if lang == "en" {
        if let Some(r) = v.strip_prefix("to ") {
            v = r.into();
        }
    }
    v
}

/// ASCII-typed accents: sk `S` -> `š`
pub fn translate(lang: &str, value: &str) -> String {
    let table: &[(char, char)] = match lang {
        "gr" => &[('A', 'á'), ('O', 'ó'), ('Y', 'ý')],
        "sk" => &[('T', 'ť'), ('L', 'ľ'), ('S', 'š'), ('C', 'č'), ('Z', 'ž'),
                  ('Y', 'ý'), ('I', 'í'), ('E', 'é'), ('A', 'á')],
        _ => &[],
    };
    value.chars().map(|c| table.iter().find(|t| t.0 == c).map_or(c, |t| t.1)).collect()
}

pub struct Db {
    pub langs: Vec<Language>,
    lang_ix: HashMap<String, Id>,
    pub words: Vec<Word>,
    pub rels: Vec<Rel>,
    pub unions: Vec<Union>,
    pub tags: Vec<String>,
    /// parser state (config.py)
    pub default_lang: String,
    pub source: Option<String>,
}

impl Default for Db {
    fn default() -> Self {
        Db::new()
    }
}

impl Db {
    pub fn new() -> Db {
        Db { langs: vec![], lang_ix: HashMap::new(), words: vec![], rels: vec![], unions: vec![],
             tags: vec![], default_lang: "en".into(), source: None }
    }

    pub fn find_lang(&self, name: &str) -> Option<Id> {
        self.lang_ix.get(&name.to_lowercase()).copied()
    }

    /// language by name, created on first use (first-seen spelling is kept)
    pub fn lang(&mut self, name: &str) -> Id {
        if let Some(l) = self.find_lang(name) {
            return l;
        }
        self.langs.push(Language { name: name.into(), words: vec![], keys: HashMap::new() });
        self.lang_ix.insert(name.to_lowercase(), self.langs.len() - 1);
        self.langs.len() - 1
    }

    pub fn fold(&self, lang: Id, value: &str) -> String {
        fold(&self.langs[lang].name, value)
    }

    pub fn add_word(&mut self, lang: Id, value: &str) -> Id {
        let value = translate(&self.langs[lang].name, value);
        let key = self.fold(lang, &value);
        if let Some(&w) = self.langs[lang].keys.get(&key) {
            let word = &mut self.words[w];
            if value.chars().count() > word.value.chars().count() {
                word.value = value;     // `to go` over `go`
            }
            word.meta.sources.extend(self.source.clone());
            return w;
        }
        let w = self.words.len();
        let mut meta = Meta::default();
        meta.sources.extend(self.source.clone());
        self.words.push(Word { value, lang, meta, derived_from: vec![], derives_to: vec![], equals: vec![],
                               related: vec![], unions: vec![], in_unions: vec![], tags: BTreeSet::new() });
        self.langs[lang].keys.insert(key, w);
        self.langs[lang].words.push(w);
        w
    }

    pub fn get_word(&self, lang: Id, value: &str) -> Option<Id> {
        self.langs[lang].keys.get(&self.fold(lang, value)).copied()
    }

    /// words whose value or any form starts with `value`, optionally followed by digits (homonyms)
    pub fn get_words(&self, lang: Id, value: &str) -> Vec<Id> {
        let value = self.fold(lang, value);
        self.langs[lang].words.iter().copied().filter(|&w| {
            let word = &self.words[w];
            std::iter::once(word.value.as_str()).chain(word.forms()).any(|c| {
                self.fold(lang, c).strip_prefix(&value)
                    .is_some_and(|post| post.chars().all(|c| c.is_ascii_digit()))
            })
        }).collect()
    }

    pub fn add_tag(&mut self, w: Id, tag: &str) {
        let tag = tag.to_lowercase();
        if !self.tags.contains(&tag) {
            self.tags.push(tag.clone());
        }
        self.words[w].tags.insert(tag);
    }

    pub fn key(&self, w: Id) -> String {
        format!("{}:{}", self.langs[self.words[w].lang].name, self.words[w].value)
    }

    pub fn union_str(&self, u: Id) -> String {
        let un = &self.unions[u];
        let lang = self.words[un.word].lang;
        let part = |&c: &Id| if self.words[c].lang == lang { self.words[c].value.clone() } else { self.key(c) };
        un.comps.iter().map(part).collect::<Vec<_>>().join("+")
    }

    pub fn as_str(&self, w: Id, comments: bool, unions: bool, tags: bool) -> String {
        let word = &self.words[w];
        let mut s = self.key(w);
        if unions {
            for &u in &word.unions {
                s += &format!(" {{{}}}", self.union_str(u));
            }
        }
        if comments && !word.meta.comments.is_empty() {
            s += &format!(" {}", word.meta.comments.strs().join(" "));
        }
        if tags {
            for t in &word.tags {
                s += &format!(" #{t}");
            }
        }
        s
    }

    /// `str(word)`: key and unions
    pub fn word_str(&self, w: Id) -> String {
        self.as_str(w, false, true, false)
    }

    pub fn rel_str(&self, r: Id) -> String {
        let rel = &self.rels[r];
        format!("({} {} {})", self.word_str(rel.left), rel.kind.symbol(), self.word_str(rel.right))
    }

    fn rels_of(&self, w: Id, kind: Kind) -> &Vec<Id> {
        match kind {
            Kind::Derived => &self.words[w].derives_to,
            Kind::Equals => &self.words[w].equals,
            Kind::Related => &self.words[w].related,
        }
    }

    /// add a relationship, expanding groups: a group on the right yields every member, on the left only the last
    pub fn relate(&mut self, kind: Kind, left: &Val, right: &Val, comment: Option<&str>) {
        match (left, right) {
            (_, Val::Group(rs)) => rs.iter().for_each(|&r| self.relate(kind, left, &Val::Word(r), comment)),
            (Val::Group(ls), _) => self.relate(kind, &Val::Word(*ls.last().unwrap()), right, comment),
            (Val::Word(l), Val::Word(r)) => self.relate_words(kind, *l, *r, comment),
        }
    }

    fn relate_words(&mut self, kind: Kind, l: Id, r: Id, comment: Option<&str>) {
        let found = self.rels_of(l, kind).iter().copied().find(|&i| {
            let rel = &self.rels[i];
            (rel.left == l && rel.right == r) || (kind != Kind::Derived && rel.left == r && rel.right == l)
        });
        let id = match found {
            Some(id) => {
                self.rels[id].meta.sources.extend(self.source.clone());
                id
            }
            None => {
                let id = self.rels.len();
                let mut meta = Meta::default();
                meta.sources.extend(self.source.clone());
                self.rels.push(Rel { kind, left: l, right: r, meta });
                let ws: &[Id] = if l == r { &[l] } else { &[l, r] };
                match kind {
                    Kind::Derived => {
                        self.words[l].derives_to.push(id);
                        self.words[r].derived_from.push(id);
                    }
                    Kind::Equals => ws.iter().for_each(|&w| self.words[w].equals.push(id)),
                    Kind::Related => ws.iter().for_each(|&w| self.words[w].related.push(id)),
                }
                id
            }
        };
        if let Some(c) = comment.filter(|c| !c.is_empty()) {
            self.rels[id].meta.comments.add(c);
        }
    }

    pub fn add_union(&mut self, word: Id, comps: Vec<Id>) {
        if self.words[word].unions.iter().any(|&u| self.unions[u].comps == comps) {
            return;
        }
        let u = self.unions.len();
        for &c in &comps {
            if !self.words[c].in_unions.contains(&u) {
                self.words[c].in_unions.push(u);
            }
        }
        self.unions.push(Union { word, comps });
        self.words[word].unions.push(u);
    }

    /// all relationships of a kind, sorted by (left, right) key
    pub fn all_rels(&self, kind: Kind) -> Vec<Id> {
        let mut v: Vec<(String, String, Id)> = (0..self.rels.len()).filter(|&i| self.rels[i].kind == kind)
            .map(|i| (self.key(self.rels[i].left), self.key(self.rels[i].right), i)).collect();
        v.sort();
        v.into_iter().map(|t| t.2).collect()
    }
}
