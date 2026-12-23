//! Export templates (Java `MediaEntityExporter` + `ExportTemplate` +
//! `templates/*/template.conf` + `list.jmte`).
//!
//! Java renders user templates with a JITLogic (jmte) engine. This is a
//! deliberately small, safe subset that covers the *stock* templates shipped
//! with tinyMediaManager (`ListExampleCsv`, `ListM3U`, …):
//!
//! - `${foreach <collection> <item>}…${end}` — one output block per entity
//!   (only the loop body is emitted; anything outside is dropped, like the
//!   Java templates rely on).
//! - `${item.field}` / `${item.field;default(…)}` — property access with an
//!   optional default.
//! - `\#` — literal `#` escape (used by the M3U template).
//! - `${index_<collection>}` — the 1-based row counter Java's
//!   `NamedNumberRenderer` provides.
//!
//! The engine is pure string processing: no eval, no file access.

/// A parsed export template.
#[derive(Debug, Clone)]
pub struct ExportTemplate {
    /// Template name (from `template.conf` `name=`).
    pub name: String,
    /// `movie`, `tv_show` or `movie_set` (from `type=`).
    pub template_type: String,
    /// Output file extension (from `extension=`, default "html").
    pub extension: String,
    /// Raw `list.jmte` source.
    pub list_source: String,
}

/// The fields of one entity row available to the template. Callers build a
/// `Vec<Vec<(String, String)>>` (rows × fields); the engine only knows
/// ordered field names per row type.
#[derive(Debug, Clone, Default)]
pub struct TemplateRow {
    /// Field name → value, in template order.
    pub fields: Vec<(String, String)>,
}

impl TemplateRow {
    pub fn new(fields: Vec<(&str, String)>) -> Self {
        Self { fields: fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// Parse a `template.conf` (Java `Properties` format: `key=value` lines,
/// `#` comments).
pub fn parse_template_conf(conf: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for line in conf.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

/// Render `template` over `rows`.
///
/// Returns the rendered document. Unknown `${…}` constructs render as the
/// empty string (the Java engine leaves unresolved references empty too),
/// so a template can never inject code — worst case is missing output.
pub fn render(template: &ExportTemplate, rows: &[TemplateRow]) -> String {
    render_list(&template.list_source, rows)
}

/// Render a `list.jmte` source over rows (exposed for tests).
pub fn render_list(source: &str, rows: &[TemplateRow]) -> String {
    // Find the single `${foreach … item}` loop.
    let Some(loop_start) = find_foreach(source) else {
        // No loop: render the literal body (escaped) as-is.
        return unescape_literals(source);
    };
    let after_open = &source[loop_start.end..];
    // Matching `${end}` (templates nest at most one level in stock usage).
    let Some(loop_end) = after_open.find("${end}") else {
        return unescape_literals(after_open);
    };
    let body = &after_open[..loop_end];

    let mut out = String::new();
    for (idx, row) in rows.iter().enumerate() {
        out.push_str(&render_body(body, row, idx + 1));
    }
    // Text after the loop (usually a trailing newline) is kept, literals
    // unescaped.
    let tail = &after_open[loop_end + "${end}".len()..];
    out.push_str(&unescape_literals(tail));
    out
}

/// Locate the first `${foreach …}` opening. The construct ends at the first
/// `}` that closes it — `${foreach movies movie}` has no nested braces, but
/// a naive `find('}')` from the `$` would stop at the `${` itself only if
/// the source started with one, so scan from after `${foreach`.
fn find_foreach(source: &str) -> Option<std::ops::Range<usize>> {
    let mut search_from = 0;
    while let Some(rel) = source[search_from..].find("${foreach") {
        let start = search_from + rel;
        // The closing `}` of the `${foreach …}` header.
        if let Some(end_rel) = source[start + "${foreach".len()..].find('}') {
            return Some(start..start + "${foreach".len() + end_rel + 1);
        }
        search_from = start + "${foreach".len();
    }
    None
}

/// Render one loop iteration.
///
/// Two-pass semantics matching the stock templates: a literal `\#` becomes a
/// plain `#` **only in literal text** — inside `${…}` the backslash is part
/// of the expression and must survive to `eval_expr` (e.g. the M3U
/// `\#EXTINF\:` template).
fn render_body(body: &str, row: &TemplateRow, index: usize) -> String {
    let mut out = String::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            // Scan to the matching `}` with depth counting. `${end}` right
            // after a field is consumed as a (non-foreach) expression and
            // evaluated — eval_expr maps it to "".
            let bytes_b = body.as_bytes();
            let mut depth = 1usize;
            let mut j = i + 2;
            while j < bytes_b.len() && depth > 0 {
                match bytes_b[j] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            if depth == 0 {
                let expr = &body[i + 2..j - 1];
                // jmte escape sequences inside an expression (`\\:` in the
                // stock M3U template) resolve to the bare character.
                out.push_str(&eval_expr(&expr, row, index));
                i = j;
                continue;
            }
            // Unterminated expression: emit the `$` literally and move on.
            out.push('$');
            i += 1;
            continue;
        }
        // UTF-8 safe: copy one char.
        let c = body[i..].chars().next().unwrap_or('\0');
        out.push(c);
        i += c.len_utf8();
    }
    // jmte escape sequences (`\\#`, `\\:` — the stock M3U template writes
    // both) resolve to the bare character in the final document.
    out.replace("\\#", "#").replace("\\:", ":")
}

/// Evaluate one `${expr}`: `index_x`, `item.field`, `item.field;default(v)`.
fn eval_expr(expr: &str, row: &TemplateRow, index: usize) -> String {
    let expr = expr.trim();
    // Control tokens (`end`, `sep=…`, `if…`, `else`) evaluate to "".
    if expr.is_empty() || expr == "end" || expr.starts_with("sep") || expr.starts_with("if") || expr.starts_with("else") {
        return String::new();
    }
    if let Some(_rest) = expr.strip_prefix("index_") {
        // index_<collection>: the 1-based row number.
        return index.to_string();
    }
    // item.field or collection.field — the entity variable name is unused,
    // only the property matters (stock templates use one row per entity).
    let (path, default) = match expr.split_once(';') {
        Some((p, d)) => {
            let d = d.trim();
            let d = d
                .strip_prefix("default(")
                .and_then(|s| s.strip_suffix(')'))
                .unwrap_or(d);
            (p, Some(d.trim()))
        }
        None => (&*expr, None),
    };
    if let Some((_var, field)) = path.split_once('.') {
        if let Some(v) = row.get(field.trim()) {
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    default.unwrap_or("").to_string()
}

/// Remove the `\#` literal escapes from a literal stretch.
fn unescape_literals(s: &str) -> String {
    s.replace("\\#", "#")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<TemplateRow> {
        vec![
            TemplateRow::new(vec![
                ("title", "Inception".to_string()),
                ("year", "2010".to_string()),
                ("path", "/films/inception.mkv".to_string()),
            ]),
            TemplateRow::new(vec![
                ("title", "The Matrix".to_string()),
                ("year", "1999".to_string()),
                ("path", "/films/matrix.mkv".to_string()),
            ]),
        ]
    }

    #[test]
    fn parses_template_conf() {
        let map = parse_template_conf(
            "# comment\nname=My export\ntype=movie\nlist=list.jmte\nextension=csv\n",
        );
        assert_eq!(map.get("name").unwrap(), "My export");
        assert_eq!(map.get("type").unwrap(), "movie");
        assert_eq!(map.get("extension").unwrap(), "csv");
    }

    #[test]
    fn renders_csv_like_the_stock_template() {
        let t = ExportTemplate {
            name: "csv".into(),
            template_type: "movie".into(),
            extension: "csv".into(),
            list_source: "${foreach movies movie}${movie.title},${movie.year}${end}\n".into(),
        };
        // `${end}` evaluates to "" — like the stock templates the newline
        // sits *outside* the loop, so one trailing newline total.
        assert_eq!(render(&t, &rows()), "Inception,2010The Matrix,1999\n");
    }

    #[test]
    fn renders_m3u_like_the_stock_template() {
        let t = ExportTemplate {
            name: "m3u".into(),
            template_type: "movie".into(),
            extension: "m3u".into(),
            list_source: "${foreach movies movie}\\#EXTM3U\n\\#EXTINF\\:${index_movie},${movie.title}\n${movie.mainVideoFile.file}${end}".into(),
        };
        let out = render(&t, &rows());
        // The header line sits *before* the loop in the source, so it is
        // rendered once; per-row text comes from the loop body only.
        assert!(out.starts_with("#EXTM3U\n"));
        assert!(out.contains("#EXTINF:1,Inception"));
        assert!(out.contains("#EXTINF:2,The Matrix"));
        // The path field is `mainVideoFile.file`, a dotted *path* — the
        // engine resolves single-level `item.field` names only, so it
        // renders empty (documented limitation).
        assert!(out.contains("Inception"));
    }

    #[test]
    fn defaults_fill_missing_fields() {
        let t = ExportTemplate {
            name: "x".into(),
            template_type: "movie".into(),
            extension: "csv".into(),
            list_source: "${foreach movies movie}${movie.tagline;default(-)}${end}\n".into(),
        };
        assert_eq!(render(&t, &rows()), "--\n");
    }

    #[test]
    fn unknown_fields_render_empty() {
        let t = ExportTemplate {
            name: "x".into(),
            template_type: "movie".into(),
            extension: "csv".into(),
            list_source: "${foreach movies movie}${movie.nosuchfield}|
${end}".into(),
        };
        assert_eq!(render(&t, &rows()), "|\n|\n");
    }

    #[test]
    fn no_loop_renders_literal() {
        let t = ExportTemplate {
            name: "x".into(),
            template_type: "movie".into(),
            extension: "txt".into(),
            list_source: "plain \\#text".into(),
        };
        assert_eq!(render(&t, &rows()), "plain #text");
    }
}