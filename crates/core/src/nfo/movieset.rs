//! Serialization of a movie set to the Kodi `set.nfo` format
//! (`<movienfo><title>…</title>…</movienfo>` + `<set>` wrapper as written by
//! the Java `MovieSetNfoConnector` / `MovieSetNfoNaming::KODI2_NFO`).

use crate::movie_set::MovieSet;
use crate::nfo::NfoBuf;

/// Serialize a `MovieSet` to a Kodi `set.nfo` document.
///
/// Kodi's set format is a single `<movienfo>` block describing the
/// collection: name, year, plot, tagline and the provider ids.
pub fn to_nfo(set: &MovieSet) -> String {
    let mut w = NfoBuf::new();
    w.start("movienfo");

    w.text("title", &set.name);
    if set.name.to_lowercase() != set.sort_name {
        w.text("sorttitle", &set.sort_name);
    }
    if let Some(y) = set.year {
        w.text("year", &y.to_string());
    }
    w.opt("plot", set.plot.as_deref());
    w.opt("tagline", set.tagline.as_deref());

    let mut uids: Vec<(String, String)> = Vec::new();
    if let Some(tmdb) = set.tmdb_id {
        uids.push(("tmdb".into(), tmdb.to_string()));
    }
    if let Some(imdb) = &set.imdb_id {
        uids.push(("imdb".into(), imdb.clone()));
    }
    for (t, v) in uids {
        w.start_with_attrs("uniqueid", vec![("type", t.as_str())]);
        w.text("uniqueid", &v);
        w.end("uniqueid");
    }

    w.end("movienfo");
    w.into_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_nfo_contains_name_and_ids() {
        let mut set = MovieSet::with_name("Matrix Collection");
        set.year = Some(1999);
        set.plot = Some("The Matrix films.".into());
        set.tmdb_id = Some(364);

        let xml = to_nfo(&set);
        assert!(xml.contains("<movienfo>"));
        assert!(xml.contains("<title>Matrix Collection</title>"));
        assert!(xml.contains("<year>1999</year>"));
        assert!(xml.contains("<plot>The Matrix films.</plot>"));
        assert!(xml.contains("type=\"tmdb\""));
        assert!(xml.contains("<uniqueid>364</uniqueid>"));
    }
}
