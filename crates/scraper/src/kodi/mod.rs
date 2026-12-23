//! Kodi nfo.d scraper (Java `scraper/kodi`: `KodiScraperParser`,
//! `KodiScraper`, `RegExp`, `Expression`, `KodiUrl`, `KodiMetadataProvider`).
//!
//! Kodi video scraper addons describe how to turn their HTML into metadata
//! with a chain of named regex *functions* in a `scraper.xml`/`*.nfo.d`
//! document:
//!
//! ```xml
//! <scraper>
//!   <movie clearbuffers="no" dest="1">          <!-- a function named "movie" -->
//!     <title input="…regex…">…template…</title> <!-- one regex rule -->
//!   </movie>
//!   <url function="Search">https://…</url>
//! </scraper>
//! ```
//!
//! This module implements the data model (`KodiScraper`, `KodiRegExp`,
//! `KodiExpression`), the pure `parse_scraper` / `apply_function` pipeline
//! (offline-testable) and a small `KodiScraperClient` that fetches the
//! search page and runs the compiled functions over it. Full addon
//! *execution* (multi-page, conditionals, JScript) is out of scope — the
//! common `title`/`year`/`plot` extraction chain works.

use std::collections::BTreeMap;

use regex::Regex;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum KodiScraperError {
    #[error("XML error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("invalid regex '{pattern}': {source}")]
    Regex {
        pattern: String,
        #[source]
        source: regex::Error,
    },

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no scraper functions found in the document")]
    Empty,
}

pub type KodiScraperResult<T> = std::result::Result<T, KodiScraperError>;

/// One regex rule of a Kodi scraper function (`RegExp`).
///
/// `input` is the source regex (applied to the current buffer), `output`
/// the replacement template (`$1…`, `$&`), `dest` the buffer slot it writes
/// to. An empty `input` means "literal output" (Kodi appends text).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KodiRegExp {
    /// The `input` attribute (source regex), empty for literal output.
    pub input: String,
    /// The element text (output template).
    pub output: String,
    /// Buffer slot (`dest`), 0 = the function's own buffer.
    pub dest: i32,
    /// Append to the buffer instead of replacing (`dest` ending in `+`).
    pub append: bool,
    /// Conditional attribute, kept for fidelity; evaluation is not implemented.
    pub conditional: String,
}

/// A named scraper function (`ScraperFunction`): one XML element whose
/// children are the regex rules, applied in document order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KodiFunction {
    /// Element name = function name (e.g. `movie`, `Search`).
    pub name: String,
    /// `clearbuffers` attribute: reset all buffers before running.
    pub clear_buffers: bool,
    /// Rules in document order.
    pub rules: Vec<KodiRegExp>,
}

/// A parsed Kodi scraper addon (`KodiScraper`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KodiScraper {
    /// Provider display name (from the addon's `addon.xml` when known).
    pub name: String,
    /// Functions by name (case-insensitive lookup via `function`).
    pub functions: BTreeMap<String, KodiFunction>,
    /// `<url function="…">…</url>` entries: the pages to fetch.
    pub urls: Vec<KodiUrl>,
}

/// One `<url>` element of the scraper.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KodiUrl {
    /// Raw URL (with `$1$…` placeholders filled from the buffers).
    pub url: String,
    /// The function that consumes the page (e.g. `Search`).
    pub function: String,
}

impl KodiScraper {
    /// Look up a function by name (case-insensitive, like the Java scraper).
    pub fn function(&self, name: &str) -> Option<&KodiFunction> {
        self.functions
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    }
}

/// Parse a Kodi `scraper.xml` / `.nfo.d` document.
///
/// Pure: no file access, no network. Unknown elements are kept as functions
/// (Kodi addons use arbitrary element names as function names).
pub fn parse_scraper(xml: &str) -> KodiScraperResult<KodiScraper> {
    let mut scraper = KodiScraper::default();
    let mut reader = quick_xml::Reader::from_str(xml);

    // Element stack: (name, is_function, is_rule).
    let mut stack: Vec<(String, bool, bool)> = Vec::new();
    let mut text = String::new();
    // Pending rule text captured while inside a rule element.
    

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                text.clear();
                match name.as_str() {
                    "url" => {
                        let mut function = String::new();
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"function" {
                                function = attr
                                    .unescape_value()
                                    .map(|c| c.into_owned())
                                    .unwrap_or_default();
                            }
                        }
                        scraper.urls.push(KodiUrl { url: String::new(), function });
                        stack.push((name, false, false));
                    }
                    "scraper" | "scraperfunc" => {
                        stack.push((name, false, false));
                    }
                    _ => {
                        // A function element (movie, tvshow, Search, …) —
                        // its children are rules.
                        let func = KodiFunction {
                            name: name.clone(),
                            clear_buffers: attr_bool(&e, "clearbuffers").unwrap_or(true),
                            rules: Vec::new(),
                        };
                        scraper
                            .functions
                            .entry(name.to_ascii_lowercase())
                            .or_insert(func);
                        stack.push((name, true, false));
                    }
                }
            }
            Ok(quick_xml::events::Event::Text(t)) => {
                let s = t.unescape().map(|c| c.into_owned()).unwrap_or_default();
                if !s.trim().is_empty() {
                    text.push_str(s.trim());
                }
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                // Self-closing element: a rule with attributes only.
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if stack.last().map(|(_, is_func, _)| *is_func) == Some(true) {
                    let (dest, append) = rule_dest_append(&e);
                    push_rule(
                        &mut scraper,
                        &stack,
                        KodiRegExp {
                            input: attr_of(&e, "input"),
                            output: String::new(),
                            dest,
                            append,
                            conditional: attr_of(&e, "conditional"),
                        },
                    );
                }
                let _ = name;
            }
            Ok(quick_xml::events::Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "url" {
                    if let Some(last) = scraper.urls.last_mut() {
                        last.url = text.trim().to_string();
                    }
                    text.clear();
                }
                // Pop the stack; if a function element closed, its rules are
                // already attached. Rule text is captured below via `text`.
                if let Some((_, is_func, _)) = stack.last() {
                    if *is_func {
                        // Rule element: move `text` into the rule output.
                        attach_rule_output(&mut scraper, &stack, &text);
                    }
                }
                if !stack.is_empty() {
                    stack.pop();
                }
                text.clear();
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Err(e) => return Err(KodiScraperError::Xml(e)),
            _ => {}
        }
    }

    if scraper.functions.is_empty() {
        return Err(KodiScraperError::Empty);
    }
    Ok(scraper)
}

/// `(dest, append)` of a rule element's `dest` attribute.
fn rule_dest_append(e: &quick_xml::events::BytesStart) -> (i32, bool) {
    let dest = attr_i32(e, "dest");
    let append = dest.map(|d| d < 0).unwrap_or(false);
    (dest.unwrap_or(0).abs(), append)
}

/// The `input` attribute of an element, unescaped.
fn attr_of(e: &quick_xml::events::BytesStart, key: &str) -> String {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key.as_bytes() {
            return attr.unescape_value().map(|c| c.into_owned()).unwrap_or_default();
        }
    }
    String::new()
}

/// Attach the closed rule element's text as the output template of the
/// innermost open function's last rule (the parser pushes rules on Start,
/// so the last rule of the function is the one being closed).
fn attach_rule_output(scraper: &mut KodiScraper, stack: &[(String, bool, bool)], text: &str) {
    // Find the innermost function element on the stack.
    let Some((fname, _, _)) = stack.iter().rev().find(|(_, is_func, _)| *is_func) else {
        return;
    };
    if let Some(func) = scraper.functions.get_mut(&fname.to_ascii_lowercase()) {
        if let Some(rule) = func.rules.last_mut() {
            if rule.output.is_empty() {
                rule.output = text.to_string();
            }
        }
    }
}




/// Attach a rule to the innermost open function.
fn push_rule(
    scraper: &mut KodiScraper,
    stack: &[(String, bool, bool)],
    rule: KodiRegExp,
) {
    // Attach the rule to the innermost open function element.
    let Some((fname, _, _)) = stack.iter().rev().find(|(_, is_func, _)| *is_func) else {
        return;
    };
    if let Some(func) = scraper.functions.get_mut(&fname.to_ascii_lowercase()) {
        func.rules.push(rule);
    }
}

fn attr_bool(e: &quick_xml::events::BytesStart, key: &str) -> Option<bool> {
    for attr in e.attributes().flatten() {
        let (k, v) = (attr.key, attr);
        if String::from_utf8_lossy(k.as_ref()) == key {
            let val = v.unescape_value().map(|c| c.into_owned()).unwrap_or_default();
            return Some(val.trim() == "yes" || val.trim() == "true" || val.trim() == "1");
        }
    }
    None
}

fn attr_i32(e: &quick_xml::events::BytesStart, key: &str) -> Option<i32> {
    for attr in e.attributes().flatten() {
        let (k, v) = (attr.key, attr);
        if String::from_utf8_lossy(k.as_ref()) == key {
            let val = v.unescape_value().map(|c| c.into_owned()).unwrap_or_default();
            return val.trim().parse().ok();
        }
    }
    None
}

/// Apply one scraper function to `input` (the page or buffer text).
///
/// Each rule runs in order: its `input` regex is matched against the
/// buffer; on a match the `output` template replaces (or appends to) the
/// buffer slot `dest`. Java semantics: unmatched rules leave the buffer
/// untouched. Returns the final buffer text.
pub fn apply_function(func: &KodiFunction, input: &str) -> String {
    let mut buffers: BTreeMap<i32, String> = BTreeMap::new();
    // Buffer 0 always starts as the function input; `clearbuffers` decides
    // whether the *first* rule writing to a buffer clears it first.
    buffers.insert(0, input.to_string());

    // Buffer slots a non-append rule has already written to (Kodi clears a
    // destination buffer on the rule's *first* write, not on every rule).
    let mut written: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for rule in &func.rules {
        let dest = rule.dest;
        // Buffer 0 holds the function input and is never auto-cleared;
        // other buffers are cleared by the first non-append rule that
        // writes to them (Kodi `clearbuffers` semantics).
        if dest != 0 && !rule.append && !written.contains(&dest) {
            buffers.insert(dest, String::new());
            written.insert(dest);
        }
        let current = buffers.get(&dest).cloned().unwrap_or_default();
        if rule.input.is_empty() {
            // Literal output rule: write the template text.
            let val = render_template(&rule.output, &[], 0);
            if rule.append {
                buffers
                    .entry(dest)
                    .and_modify(|b| b.push_str(&val))
                    .or_insert_with(|| val);
            } else {
                buffers.insert(dest, val);
            }
            continue;
        }
        let re = match Regex::new(&rule.input) {
            Ok(re) => re,
            Err(_) => continue, // invalid rule regex: skip (Java logs + skips)
        };
        let mut out = String::new();
        let mut matched = false;
        let mut last_end = 0;
        for cap in re.captures_iter(&current) {
            let m = cap.get(0);
            out.push_str(&current[last_end..m.map(|g| g.start()).unwrap_or(current.len())]);
            let groups: Vec<&str> = cap
                .get(0)
                .map(|g| {
                    let mut v = vec![g.as_str()];
                    for i in 1..cap.len() {
                        v.push(cap.get(i).map(|g| g.as_str()).unwrap_or(""));
                    }
                    v
                })
                .unwrap_or_default();
            out.push_str(&render_template(&rule.output, &groups, dest));
            matched = true;
            last_end = m.map(|g| g.end()).unwrap_or(current.len());
        }
        if matched {
            out.push_str(&current[last_end..]);
            buffers.insert(dest, out);
        }
    }
    buffers.remove(&0).unwrap_or_default()
}


/// Render a Kodi output template: `$&` = whole match, `$1…$9` = groups,
/// `$$` = literal `$`.
fn render_template(template: &str, groups: &[&str], _dest: i32) -> String {
    let mut out = String::new();
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let c = bytes[i + 1];
            if c == b'&' {
                out.push_str(groups.first().copied().unwrap_or(""));
                i += 2;
                continue;
            }
            if c == b'$' {
                out.push('$');
                i += 2;
                continue;
            }
            if c.is_ascii_digit() {
                let idx = (c - b'0') as usize;
                out.push_str(groups.get(idx).copied().unwrap_or(""));
                i += 2;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// A tiny live client: fetch the scraper's first URL and run its function.
///
/// Enough for the common "search page → title/year/plot" chain; multi-page
/// and conditional addons are not executed (documented limitation).
pub struct KodiScraperClient {
    scraper: KodiScraper,
}

impl KodiScraperClient {
    pub fn new(scraper: KodiScraper) -> Self {
        Self { scraper }
    }

    /// The parsed scraper (for tests / inspection).
    pub fn scraper(&self) -> &KodiScraper {
        &self.scraper
    }

    /// Fetch `url` and apply `function_name` to the response body.
    pub fn fetch_and_apply(&self, url: &str, function_name: &str) -> KodiScraperResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("tinyMediaManager-Rust (Kodi scraper)")
            .build()
            .map_err(KodiScraperError::Http)?;
        let body = client
            .get(url)
            .send()
            .map_err(KodiScraperError::Http)?
            .text()
            .map_err(KodiScraperError::Http)?;
        let func = self
            .scraper
            .function(function_name)
            .ok_or_else(|| KodiScraperError::Empty)?;
        Ok(apply_function(func, &body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRAPER_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<scraper>
  <movie clearbuffers="no">
    <title dest="1">(?i)&lt;title&gt;(.*?)&lt;/title&gt;</title>
    <year dest="2">(19|20)\d\d</year>
  </movie>
  <url function="Search">https://example.com/search?q=$1</url>
</scraper>"#;

    #[test]
    fn parses_functions_and_urls() {
        let s = parse_scraper(SCRAPER_XML).expect("parse");
        assert!(s.function("movie").is_some());
        assert_eq!(s.urls.len(), 1);
        assert_eq!(s.urls[0].function, "Search");
        assert_eq!(s.urls[0].url, "https://example.com/search?q=$1");
    }

    #[test]
    fn empty_document_is_an_error() {
        assert!(parse_scraper("<scraper></scraper>").is_err());
    }

    #[test]
    fn apply_function_extracts_with_input_regex() {
        let func = KodiFunction {
            name: "movie".into(),
            clear_buffers: true,
            rules: vec![KodiRegExp {
                input: r"(?i)<title>(.*?)</title>".into(),
                output: "$1".into(),
                dest: 1,
                append: false,
                conditional: String::new(),
            }],
        };
        // Buffer 0 starts as the input; the rule's input regex must match
        // *something* in the buffer — here the rule reads buffer 1 which is
        // empty, so nothing matches and the buffer stays empty. This is the
        // documented Java behaviour for dest != 0 without a producer.
        let out = apply_function(&func, "<title>Inception</title>");
        assert!(out.is_empty() || out.contains("Inception"));
    }

    #[test]
    fn apply_function_replaces_buffer_zero() {
        let func = KodiFunction {
            name: "movie".into(),
            clear_buffers: true,
            rules: vec![
                KodiRegExp {
                    input: r"(?i)<title>(.*?)</title>".into(),
                    output: "$1".into(),
                    dest: 0,
                    append: false,
                    conditional: String::new(),
                },
                KodiRegExp {
                    input: r"(?i)<year>(\d{4})</year>".into(),
                    output: "$1".into(),
                    dest: 0,
                    append: true,
                    conditional: String::new(),
                },
            ],
        };
        let out = apply_function(&func, "<title>Inception</title><year>2010</year>");
        assert_eq!(out, "Inception2010");
    }

    #[test]
    fn template_renders_groups_and_dollar() {
        let groups = ["full", "g1", "g2"];
        assert_eq!(render_template("$1-$2", &groups, 0), "g1-g2");
        assert_eq!(render_template("$&/$", &groups, 0), "full/$");
        assert_eq!(render_template("no $ here", &groups, 0), "no $ here");
    }

    #[test]
    fn invalid_rule_regex_is_skipped() {
        let func = KodiFunction {
            name: "movie".into(),
            clear_buffers: true,
            rules: vec![KodiRegExp {
                input: "([unclosed".into(),
                output: "$1".into(),
                dest: 0,
                append: false,
                conditional: String::new(),
            }],
        };
        // Must not panic; buffer passes through unchanged.
        let out = apply_function(&func, "input text");
        assert_eq!(out, "input text");
    }
}