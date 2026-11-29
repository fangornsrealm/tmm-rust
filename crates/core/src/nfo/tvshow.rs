//! NFO parsing and serialization for TV show metadata.
//!
//! Event-based (quick-xml) parser for the Kodi/tvdb `<tvshow>` NFO format,
//! producing a `crate::tvshow::TvShow`.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

use chrono::Datelike;
use crate::nfo::NfoBuf;
use crate::nfo::NfoError;
use crate::nfo::parse_nfo_date;
use crate::nfo::format_nfo_date;
use crate::tvshow::{Person, Rating, TvShow};

/// Parse a Kodi/tvdb TV show NFO document (XML) into a `TvShow`.
pub fn parse_nfo(content: &str) -> Result<TvShow, NfoError> {
    let mut show = TvShow::new();

    let mut reader = Reader::from_str(content);
    reader.trim_text(true);
    let mut buf = Vec::new();

    #[derive(PartialEq, Eq)]
    enum T {
        None, Title, OriginalTitle, SortTitle, Plot, Tagline, Year, Rating,
        Genre, ActorName, Creator, Studio, Watched, Playcount, Premiered,
    }

    let mut t = T::None;
    let mut in_actor = false;
    let mut actor_name = String::new();
    let mut rating_value = 0.0_f32;
    let mut has_rating = false;

    // Route a decoded text / CDATA body through the active field handler.
    macro_rules! text_body {
        ($text:expr) => {
            let text = $text;
            if !text.is_empty() {
                match t {
                    T::Title => show.title = text,
                    T::OriginalTitle => show.original_title = Some(text),
                    T::SortTitle => show.sort_title = text,
                    T::Plot => show.plot = Some(text),
                    T::Tagline => show.tagline = Some(text),
                    T::Year => show.year = text.parse().ok(),
                    T::Rating => if let Ok(v) = text.parse::<f32>() {
                        rating_value = v; has_rating = true;
                    },
                    T::Genre => show.genres.push(text),
                    T::ActorName => actor_name = text,
                    T::Creator => show.creators.push(Person { name: text, role: None, ..Default::default() }),
                    T::Studio => if show.studio.is_none() { show.studio = Some(text); },
                    T::Watched => show.watched = text.eq_ignore_ascii_case("true") || text == "1",
                    T::Playcount => show.play_count = text.parse().unwrap_or(0),
                    T::Premiered => if let Some(dt) = parse_nfo_date(&text) {
                        show.release_date = Some(dt);
                        if show.year.is_none() { show.year = Some(dt.year()); }
                    },
                    T::None => {}
                }
            }
        };
    }

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().into_inner() {
                b"title" => t = T::Title,
                b"originaltitle" => t = T::OriginalTitle,
                b"sorttitle" => t = T::SortTitle,
                b"plot" => t = T::Plot,
                b"tagline" => t = T::Tagline,
                b"year" => t = T::Year,
                b"rating" => t = T::Rating,
                b"genre" => t = T::Genre,
                b"actor" => { in_actor = true; actor_name.clear(); }
                b"name" => if in_actor { t = T::ActorName; },
                b"creator" => t = T::Creator,
                b"studio" => t = T::Studio,
                b"watched" => t = T::Watched,
                b"playcount" => t = T::Playcount,
                b"premiered" => t = T::Premiered,
                _ => {}
            },
            Ok(Event::Text(e)) => {
                text_body!(e.unescape()?.to_string());
            }
            Ok(Event::CData(e)) => {
                text_body!(String::from_utf8_lossy(&e).into_owned());
            }
            Ok(Event::End(e)) => {
                if e.local_name().into_inner() == b"actor" {
                    if !actor_name.is_empty() {
                        show.actors.push(Person { name: actor_name.clone(), role: None, ..Default::default() });
                    }
                    in_actor = false;
                }
                t = T::None;
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(NfoError::Xml(err)),
            _ => {}
        }
        buf.clear();
    }

    if has_rating {
        show.rating = Some(Rating::new("NFO", rating_value));
    }

    Ok(show)
}

/// Parse a TV show NFO file into a `TvShow`.
pub fn parse_nfo_file(path: &Path) -> Result<TvShow, NfoError> {
    let mut content = String::new();
    File::open(path)?.read_to_string(&mut content)?;
    parse_nfo(&content)
}

/// Serialize a `TvShow` to a Kodi/tvdb TV show NFO XML document.
pub fn to_nfo(show: &TvShow) -> String {
    let mut w = NfoBuf::new();
    w.start("tvshow");

    w.text("title", &show.title);
    w.opt("originaltitle", show.original_title.as_deref());
    w.text("sorttitle", &show.sort_title);
    if let Some(release) = &show.release_date {
        w.text("premiered", &format_nfo_date(release));
    }
    w.opt("year", show.year.map(|y| y.to_string()).as_deref());
    if let Some(rating) = &show.rating {
        w.text("rating", &rating.value.to_string());
    }
    w.opt("plot", show.plot.as_deref());
    w.opt("tagline", show.tagline.as_deref());

    if !show.genres.is_empty() {
        w.start("genres");
        for g in &show.genres { w.text("genre", g); }
        w.end("genres");
    }
    if !show.actors.is_empty() {
        w.start("actors");
        for a in &show.actors {
            w.start("actor");
            w.text("name", &a.name);
            w.end("actor");
        }
        w.end("actors");
    }
    if !show.creators.is_empty() {
        w.start("creators");
        for c in &show.creators { w.text("creator", &c.name); }
        w.end("creators");
    }
    w.opt("studio", show.studio.as_deref());

    w.text("watched", if show.watched { "true" } else { "false" });
    w.text("playcount", &show.play_count.to_string());

    w.end("tvshow");
    w.into_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<tvshow>
        <title>The Wire</title>
        <originaltitle>The Wire</originaltitle>
        <premiered>2002-06-02</premiered>
        <rating>8.9</rating>
        <plot>Baltimore police.</plot>
        <genres><genre>Crime</genre><genre>Drama</genre></genres>
        <actors><actor><name>Idris Elba</name></actor></actors>
        <creators><creator>David Simon</creator></creators>
        <studio>HBO</studio>
        <watched>true</watched>
        <playcount>12</playcount>
    </tvshow>"#;

    #[test]
    fn parse_full_tvshow_nfo() {
        let s = parse_nfo(SAMPLE).unwrap();
        assert_eq!(s.title, "The Wire");
        assert_eq!(s.original_title.as_deref(), Some("The Wire"));
        assert_eq!(s.year, Some(2002));
        assert!(s.release_date.is_some());
        let rating = s.rating.unwrap();
        assert!((rating.value - 8.9_f32).abs() < 0.01);
        assert_eq!(s.genres, vec!["Crime".to_string(), "Drama".to_string()]);
        assert_eq!(s.actors.len(), 1);
        assert_eq!(s.actors[0].name, "Idris Elba");
        assert_eq!(s.creators.len(), 1);
        assert_eq!(s.creators[0].name, "David Simon");
        assert_eq!(s.studio.as_deref(), Some("HBO"));
        assert!(s.watched);
        assert_eq!(s.play_count, 12);
    }

    #[test]
    fn round_trip_tvshow() {
        let s1 = parse_nfo(SAMPLE).unwrap();
        let xml = to_nfo(&s1);
        let s2 = parse_nfo(&xml).unwrap();
        assert_eq!(s1.title, s2.title);
        assert_eq!(s1.genres, s2.genres);
        assert_eq!(s1.actors, s2.actors);
        assert_eq!(s1.creators, s2.creators);
        assert_eq!(s1.studio, s2.studio);
        assert_eq!(s1.watched, s2.watched);
        assert_eq!(s1.play_count, s2.play_count);
    }

    #[test]
    fn tvshow_entity_from_and_to_nfo() {
        let s = TvShow::from_nfo(SAMPLE).unwrap();
        assert_eq!(s.title, "The Wire");
        let xml = s.to_nfo();
        assert!(xml.contains("<title>The Wire</title>"));
    }
}
