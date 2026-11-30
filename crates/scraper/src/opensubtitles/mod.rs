//! Legacy OpenSubtitles (opensubtitles.org, XML-RPC) subtitle scraper.
//!
//! Mirrors the Java `opensubtitles` provider, which talks to
//! `http://www.opensubtitles.org/api/xmlrpc` over **XML-RPC**:
//! - `LogIn(user, hash, email, apikey)` → session id, then
//! - `SearchSubtitles(sessionId, params)` where `params` is a struct of
//!   `query` / `imdbID` / `languages` / `subLimit` …
//!
//! The response is XML-RPC (`<methodResponse><params><param><value><struct>`
//! with one `<struct>` per subtitle, keyed by `SubTitleFileID`, `FileName`,
//! `LanguageISO639`, `URL` etc.). We build the request XML and parse the
//! response with a pure function so both are offline-testable.

use crate::shared::SubtitleHit;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum OpenSubtitlesError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("no subtitle found for '{0}'")]
    NotFound(String),

    #[error("OpenSubtitles error: {0}")]
    Api(String),
}

pub type OpenSubtitlesResult<T> = std::result::Result<T, OpenSubtitlesError>;

const SERVICE_URL: &str = "http://www.opensubtitles.org/api/xmlrpc";

/// Legacy OpenSubtitles (XML-RPC) subtitle scraper.
pub struct OpenSubtitlesScraper {
    api_key: String,
    base_url: String,
}

impl Default for OpenSubtitlesScraper {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl OpenSubtitlesScraper {
    /// Create a new scraper with the OpenSubtitles API key.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), base_url: SERVICE_URL.to_string() }
    }

    /// Create a scraper against a custom endpoint (testing).
    pub fn with_base_url(base_url: String) -> Self {
        Self { api_key: String::new(), base_url }
    }

    fn post(&self, body: &str) -> OpenSubtitlesResult<String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("tinyMediaManager v5")
            .build()
            .map_err(OpenSubtitlesError::Http)?;
        let resp = client
            .post(&self.base_url)
            .header("Content-Type", "text/xml; charset=utf-8")
            .header("User-Agent", "tinyMediaManager v5")
            .body(body.to_string())
            .send()
            .map_err(OpenSubtitlesError::Http)?;
        let status = resp.status();
        let text = resp.text().map_err(OpenSubtitlesError::Http)?;
        if !status.is_success() {
            return Err(OpenSubtitlesError::Api(format!("HTTP {status}: {}", text.trim())));
        }
        Ok(text)
    }

    /// Search subtitles (title or IMDb id). Uses `LogIn` + `SearchSubtitles`.
    pub fn search(
        &self,
        query: &str,
        imdb_id: Option<&str>,
        languages: Option<&str>,
    ) -> OpenSubtitlesResult<Vec<SubtitleHit>> {
        let login = self.login()?;
        let body = build_search_xmlrpc(&login, query, imdb_id, languages);
        let response = self.post(&body)?;
        Ok(parse_xmlrpc_response(&response))
    }

    /// Log in and return the XML-RPC session id.
    fn login(&self) -> OpenSubtitlesResult<String> {
        let body = build_login_xmlrpc(&self.api_key);
        let response = self.post(&body)?;
        // The session id is the last <string> in the response (the return
        // value of LogIn).
        let re = regex::Regex::new(r"(?s)<string>([^<]+)</string>").expect("static");
        let mut last = String::new();
        for m in re.captures_iter(&response) {
            last = m.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        }
        if last.trim().is_empty() {
            return Err(OpenSubtitlesError::Api("no session id in login response".into()));
        }
        Ok(last)
    }
}

/// Build the `LogIn` XML-RPC request body.
pub fn build_login_xmlrpc(api_key: &str) -> String {
    let esc = xml_escape(api_key);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<methodCall><methodName>LogIn</methodName><params>
<param><value><string>tinyMediaManager</string></value></param>
<param><value><string>{esc}</string></value></param>
<param><value><string></string></value></param>
<param><value><string>{esc}</string></value></param>
</params></methodCall>"#
    )
}

/// Build the `SearchSubtitles` XML-RPC request body.
pub fn build_search_xmlrpc(session: &str, query: &str, imdb_id: Option<&str>, languages: Option<&str>) -> String {
    let imdb = imdb_id.unwrap_or("").trim();
    let query = if imdb.is_empty() { query } else { "" };
    let lang = languages.unwrap_or("en");
    let (i, q) = (xml_escape(imdb), xml_escape(query));
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<methodCall><methodName>SearchSubtitles</methodName><params>
<param><value><string>{session}</string></value></param>
<param><value><struct>
<member><name>imdbID</name><value><string>{i}</string></value></member>
<member><name>query</name><value><string>{q}</string></value></member>
<member><name>languages</name><value><array><data><value><string>{lang}</string></value></data></array></value></member>
<member><name>subLimit</name><value><int>50</int></value></member>
</struct></value></param>
</params></methodCall>"#
    )
}

/// Escape XML special characters.
pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Parse the `<methodResponse>` of a `SearchSubtitles` call into subtitle hits.
///
/// The payload is an array of structs (one per subtitle) whose members are
/// `SubTitleFileID`, `FileName`, `LanguageISO639`, `URL`, `HearingImpaired`,
/// `SubTitleRelease` etc.
pub fn parse_xmlrpc_response(xml: &str) -> Vec<SubtitleHit> {
    let mut out = Vec::new();
    // Each subtitle is one `<struct>…</struct>` containing `<member>` blocks.
    let struct_re =
        regex::Regex::new(r"(?s)<struct>(.*?)</struct>").expect("static");
    for m in struct_re.captures_iter(xml) {
        let block = m.get(1).map(|g| g.as_str()).unwrap_or("");
        let id = member_value(block, "SubTitleFileID").unwrap_or_default();
        if id.is_empty() {
            // A top-level metadata struct (no file id) — skip.
            continue;
        }
        let name = member_value(block, "FileName").unwrap_or_default();
        let lang = member_value(block, "LanguageISO639").unwrap_or_default();
        let url = member_value(block, "URL").unwrap_or_default();
        let release = member_value(block, "SubTitleRelease").unwrap_or_default();
        let hi = member_value(block, "HearingImpaired").map(|v| v == "1").unwrap_or(false);
        let title = if name.is_empty() { release.clone() } else { name };
        out.push(SubtitleHit {
            provider: "opensubtitles".to_string(),
            id,
            title,
            release_name: release,
            language: lang,
            rating: 0.0,
            votes: 0,
            hearing_impaired: hi,
            ai_translated: false,
            machine_translated: false,
            url,
            season: 0,
            episode: 0,
        });
    }
    out
}

/// Return the `<value>…</value>` text of the `<member name="key">` in `block`.
fn member_value(block: &str, key: &str) -> Option<String> {
    let re = regex::Regex::new(&format!(r"(?s)<member>\s*<name>{}</name>\s*<value>(.*?)</value>", regex::escape(key))).ok()?;
    let cap = re.captures(block)?;
    let inner = cap.get(1)?.as_str();
    // Unwrap the innermost value container (string/int/boolean/double/i4).
    let val_re = regex::Regex::new(r"(?s)<(?:string|int|boolean|double|i4|base64)>([^<]*)</(?:string|int|boolean|double|i4|base64)>").ok()?;
    let cap2 = val_re.captures(inner)?;
    Some(cap2.get(1).map(|g| g.as_str().trim().to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESPONSE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<methodResponse><params><param><value><array><data>
<value><struct>
<member><name>SubTitleFileID</name><value><string>987654</string></value></member>
<member><name>FileName</name><value><string>Inception.2010.1080p.Eng.srt</string></value></member>
<member><name>LanguageISO639</name><value><string>en</string></value></member>
<member><name>URL</name><value><string>http://dl.opensubtitles.org/download/987654</string></value></member>
<member><name>SubTitleRelease</name><value><string>Inception.2010.1080p.BluRay.x264</string></value></member>
<member><name>HearingImpaired</name><value><int>1</int></value></member>
</struct></value>
</data></array></value></param></params></methodResponse>"#;

    #[test]
    fn parse_xmlrpc_response_extracts_subtitles() {
        let hits = parse_xmlrpc_response(RESPONSE);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].provider, "opensubtitles");
        assert_eq!(hits[0].id, "987654");
        assert_eq!(hits[0].language, "en");
        assert!(hits[0].url.contains("opensubtitles.org"));
        assert!(hits[0].hearing_impaired);
        assert_eq!(hits[0].release_name, "Inception.2010.1080p.BluRay.x264");
    }

    #[test]
    fn empty_response_yields_no_hits() {
        let xml = "<methodResponse><params><param><value><array><data/></array></value></param></params></methodResponse>";
        assert!(parse_xmlrpc_response(xml).is_empty());
    }

    #[test]
    fn build_login_contains_api_key() {
        let xml = build_login_xmlrpc("mykey");
        assert!(xml.contains("<methodName>LogIn</methodName>"));
        assert!(xml.contains("mykey"));
    }
}
