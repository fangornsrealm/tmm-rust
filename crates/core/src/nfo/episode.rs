//! Serialization of a TV-show episode to the Kodi `<episodedetails>` NFO
//! format (the same format `tmm_parsers::tvshow::episode` parses).
//!
//! Port of the Java `EpisodeNfoConnector` / `TvShowEpisodeNfoNaming`
//! writer side: `TvShowRewriteEpisodeNfoAction` writes one `<episodedetails>`
//! block per episode next to the episode's video file.

use crate::nfo::{format_nfo_date, NfoBuf};
use crate::tvshow::Episode;

/// Serialize an `Episode` to a Kodi `<episodedetails>` NFO document.
///
/// `season`/`episode` fall back to the entity's own numbers when they are
/// not set (0). Only non-empty fields are written, matching what the
/// original parser expects.
pub fn to_nfo(episode: &Episode) -> String {
    let mut w = NfoBuf::new();
    let season = episode.season_number;
    let ep = episode.episode_number;
    w.start_with_attrs(
        "episodedetails",
        vec![
            ("season", &season.to_string()),
            ("episode", &ep.to_string()),
        ],
    );

    if !episode.title.is_empty() {
        w.text("title", &episode.title);
    }
    w.opt("originaltitle", episode.original_title.as_deref());
    w.opt("englishtitle", episode.english_title.as_deref());
    w.opt("showtitle", episode.show_title.as_deref());
    w.opt("sorttitle", None);
    if let Some(d) = &episode.release_date {
        w.text("aired", &format_nfo_date(d));
    }
    w.opt("plot", episode.plot.as_deref());
    w.opt("outline", episode.outline.as_deref());
    w.opt("tagline", episode.tagline.as_deref());

    if let Some(r) = episode.runtime {
        w.text("runtime", &r.to_string());
    }
    if let Some(mpaa) = &episode.mpaa {
        w.text("rating", mpaa);
    }

    if !episode.tags.is_empty() {
        w.start("tags");
        for t in &episode.tags {
            w.text("tag", t);
        }
        w.end("tags");
    }
    if let Some(studio) = &episode.studio {
        w.start("studio");
        w.text("studio", studio);
        w.end("studio");
    }

    write_people(&mut w, "directors", &episode.directors);
    write_people(&mut w, "writers", &episode.writers);
    if !episode.guest_stars.is_empty() {
        w.start("gueststars");
        for g in &episode.guest_stars {
            w.text("gueststar", &g.name);
        }
        w.end("gueststars");
    }

    let ratings = if episode.ratings.is_empty() {
        episode
            .rating
            .as_ref()
            .map(|r| std::vec![r.clone()])
            .unwrap_or_default()
    } else {
        episode.ratings.clone()
    };
    if !ratings.is_empty() {
        w.start("ratings");
        for r in &ratings {
            let mut attrs = vec![("name", r.source.as_str())];
            if !r.user {
                attrs.push(("max", "10"));
            }
            w.start_with_attrs("rating", attrs);
            w.text("value", &r.value.to_string());
            if let Some(v) = r.votes {
                w.text("votes", &v.to_string());
            }
            w.end("rating");
        }
        w.end("ratings");
    }

    if let Some(trailer) = &episode.trailer {
        w.text("trailer", trailer);
    }

    // Provider ids: Kodi style `<uniqueid type="...">`.
    let mut uids: Vec<(String, String)> = Vec::new();
    if let Some(imdb) = &episode.ids.imdb_id {
        uids.push(("imdb".into(), imdb.clone()));
    }
    if let Some(tmdb) = episode.ids.tmdb_id {
        uids.push(("tmdb".into(), tmdb.to_string()));
    }
    if let Some(tvdb) = episode.ids.tvdb_id {
        uids.push(("tvdb".into(), tvdb.to_string()));
    }
    for (k, v) in &episode.ids.extra {
        uids.push((k.clone(), v.clone()));
    }
    for (t, v) in uids {
        w.start_with_attrs("uniqueid", vec![("type", t.as_str())]);
        w.text("uniqueid", &v);
        w.end("uniqueid");
    }

    if let Some(n) = &episode.note {
        w.start("user_note");
        w.text("user_note", n);
        w.end("user_note");
    }

    w.text("watched", if episode.watched { "true" } else { "false" });
    w.text("playcount", &episode.play_count.to_string());

    w.end("episodedetails");
    w.into_string()
}

fn write_people(w: &mut NfoBuf, tag: &str, people: &[crate::tvshow::Person]) {
    if people.is_empty() {
        return;
    }
    w.start(tag);
    for p in people {
        w.text(&tag.trim_end_matches('s'), &p.name);
    }
    w.end(tag);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tvshow::Episode;

    #[test]
    fn episode_nfo_roundtrip_fields() {
        let mut e = Episode::default();
        e.season_number = 1;
        e.episode_number = 2;
        e.title = "Pilot".into();
        e.plot = Some("The first one.".into());
        e.runtime = Some(45);
        e.mpaa = Some("PG".into());
        e.watched = true;
        e.play_count = 2;
        e.directors.push(crate::tvshow::Person { name: "Dana".into(), ..Default::default() });

        let xml = to_nfo(&e);
        assert!(xml.contains("<episodedetails"));
        assert!(xml.contains("season=\"1\""));
        assert!(xml.contains("episode=\"2\""));
        assert!(xml.contains("<title>Pilot</title>"));
        assert!(xml.contains("<plot>The first one.</plot>"));
        assert!(xml.contains("<runtime>45</runtime>"));
        assert!(xml.contains("<rating>PG</rating>"));
        assert!(xml.contains("<director>Dana</director>"));
        assert!(xml.contains("<watched>true</watched>"));
        assert!(xml.contains("<playcount>2</playcount>"));
    }
}
