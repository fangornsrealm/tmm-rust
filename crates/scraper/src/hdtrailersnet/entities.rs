//! HD-Trailers.net trailer entities.
//!
//! Mirrors the Java `hdtrailersnet` provider: each trailer is a row on the
//! movie page (`tr[itemprop="trailer"]`) carrying a title, a date and one or
//! more resolution links (`bottomTableResolution`). The link may be a direct
//! URL or a `yahoo-redir.php?id=…&resolution=…` redirect that must be resolved
//! through Yahoo's video API.

/// A single trailer found on the HD-Trailers.net movie page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HdTrailersTrailer {
    /// Display name, e.g. `"Trailer (2010)"`.
    pub name: String,
    /// Release date as shown on the page (e.g. `"2010-07-15"`).
    pub date: String,
    /// Quality label from the page (e.g. `"480p"`, `"720p"`).
    pub quality: String,
    /// The trailer URL (resolved if it was a `yahoo-redir` link).
    pub url: String,
    /// Source/provider derived from the URL (e.g. `"youtube"`, `"hdtrailers"`).
    pub provider: String,
}
