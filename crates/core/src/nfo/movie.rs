//! NFO parsing and serialization for movie metadata.
//!
//! Event-based (quick-xml) parser for the Kodi movie NFO format, producing a
//! `crate::movie::Movie`.

use std::path::Path;
use std::fs::File;
use std::io::Read;

use quick_xml::events::Event;
use quick_xml::events::BytesStart;
use quick_xml::Reader;

use crate::movie::{Movie, Person, PersonType, Rating, Trailer};
use crate::nfo::NfoError;
use crate::nfo::NfoBuf;
use crate::nfo::parse_nfo_date;

/// Read the value of a single attribute from a start tag.
fn attr<'a>(e: &BytesStart<'a>, name: &str) -> String {
    let wanted = name.as_bytes();
    let mut out = String::new();
    if let Ok(attrs) = e.attributes().collect::<Result<Vec<_>, _>>() {
        for a in attrs {
            if a.key.local_name().into_inner() == wanted {
                out = String::from_utf8_lossy(&a.value).into_owned();
            }
        }
    }
    out
}

/// Parse a Kodi movie NFO document (XML) into a `Movie`.
pub fn parse_nfo(content: &str) -> Result<Movie, NfoError> {
    let mut movie = Movie::new();

    let mut reader = Reader::from_str(content);
    reader.trim_text(true);
    let mut buf = Vec::new();

    #[derive(PartialEq, Eq)]
    enum T {
        None, Title, OriginalTitle, SortTitle, Plot, Outline, Tagline,
        Year, Runtime, VotesOld, UserRating, CriticRating, Mpaa, Language,
        Edition, SetName, Genre, Director, Writer, Producer, Studio, Tag,
        ActorName, ActorRole, Trailer, RatingValue, RatingVotes,
        Watched, Playcount, Premiered, ImdbId, TmdbId, TvdbId,
    }

    let mut t = T::None;
    let mut actor_name = String::new();
    let mut actor_role = String::new();
    let mut in_actor = false;
    let mut pending = Rating::default();
    let mut in_rating = 0u32;

    // Route a decoded text / CDATA body through the active field handler.
    macro_rules! text_body {
        ($text:expr) => {
            let text = $text;
            if !text.is_empty() {
                match t {
                    T::Title => movie.title = text,
                    T::OriginalTitle => movie.original_title = Some(text),
                    T::SortTitle => movie.sort_title = text,
                    T::Plot => movie.plot = Some(text),
                    T::Outline => movie.outline = Some(text),
                    T::Tagline => movie.tagline = Some(text),
                    T::Year => movie.year = text.parse().ok(),
                    T::Runtime => movie.runtime = text.parse().ok(),
                    T::VotesOld => pending.votes = text.parse().ok(),
                    T::UserRating => if let Ok(v) = text.parse::<f32>() {
                        movie.ratings.push(Rating { source: "user".into(), value: v, user: true, ..Default::default() });
                    },
                    T::CriticRating => if let Ok(v) = text.parse::<f32>() {
                        movie.ratings.push(Rating::new("critic", v));
                    },
                    T::Mpaa => movie.mpaa = Some(text),
                    T::Language => movie.language = Some(text),
                    T::Edition => movie.edition = Some(text),
                    T::SetName => movie.set = Some(text),
                    T::Genre => movie.genres.push(text),
                    T::Director => movie.directors.push(Person::new(text)),
                    T::Writer => movie.writers.push(Person::new(text)),
                    T::Producer => {} // no dedicated field on Movie
                    T::Studio => if movie.studio.is_none() { movie.studio = Some(text); },
                    T::Tag => movie.tags.push(text),
                    T::ActorName => actor_name = text,
                    T::ActorRole => actor_role = text,
                    T::Trailer => movie.trailers.push(Trailer { url: text, ..Default::default() }),
                    T::RatingValue => pending.value = text.parse().unwrap_or(0.0),
                    T::RatingVotes => pending.votes = text.parse().ok(),
                    T::Watched => movie.watched = text.eq_ignore_ascii_case("true") || text == "1",
                    T::Playcount => movie.play_count = text.parse().unwrap_or(0),
                    T::Premiered => movie.release_date = parse_nfo_date(&text),
                    T::ImdbId => movie.ids.imdb_id = Some(text),
                    T::TmdbId => movie.ids.tmdb_id = text.parse().ok(),
                    T::TvdbId => movie.ids.tvdb_id = text.parse().ok(),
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
                b"outline" => t = T::Outline,
                b"tagline" => t = T::Tagline,
                b"year" => t = T::Year,
                b"runtime" => t = T::Runtime,
                b"votes" if in_rating == 0 => t = T::VotesOld,
                b"userrating" => t = T::UserRating,
                b"criticrating" => t = T::CriticRating,
                b"mpaa" | b"certification" => t = T::Mpaa,
                b"language" | b"languages" => t = T::Language,
                b"edition" => t = T::Edition,
                b"name" => t = if in_actor { T::ActorName } else { T::SetName },
                b"role" => t = T::ActorRole,
                b"genre" => t = T::Genre,
                b"director" => t = T::Director,
                b"writer" => t = T::Writer,
                b"producer" => t = T::Producer,
                b"studio" => t = T::Studio,
                b"tag" => t = T::Tag,
                b"actor" => { in_actor = true; actor_name.clear(); actor_role.clear(); }
                b"trailer" => t = T::Trailer,
                b"value" => t = T::RatingValue,
                b"votes" => t = T::RatingVotes,
                b"watched" => t = T::Watched,
                b"playcount" => t = T::Playcount,
                b"premiered" => t = T::Premiered,
                b"rating" => {
                    in_rating += 1;
                    pending = Rating { source: attr(&e, "name"), value: 0.0, ..Default::default() };
                }
                b"uniqueid" => match attr(&e, "type").as_str() {
                    "tmdb" => t = T::TmdbId,
                    "tvdb" => t = T::TvdbId,
                    _ => t = T::ImdbId,
                },
                b"id" | b"imdb" => t = T::ImdbId,
                b"tmdbid" | b"tmdbId" => t = T::TmdbId,
                b"tvdbid" | b"tvdbId" => t = T::TvdbId,
                _ => {}
            },
            Ok(Event::Text(e)) => {
                text_body!(e.unescape()?.to_string());
            }
            Ok(Event::CData(e)) => {
                text_body!(String::from_utf8_lossy(&e).into_owned());
            }
            Ok(Event::End(e)) => {
                let n = e.local_name().into_inner();
                if n == b"rating" && in_rating > 0 {
                    in_rating -= 1;
                    if in_rating == 0 && pending.value > 0.0 {
                        if pending.source.is_empty() { pending.source = "default".into(); }
                        movie.ratings.push(pending.clone());
                    }
                }
                if n == b"actor" {
                    if !actor_name.is_empty() {
                        movie.actors.push(Person {
                            name: actor_name.clone(),
                            role: if actor_role.is_empty() { None } else { Some(actor_role.clone()) },
                            person_type: PersonType::Actor,
                            ..Default::default()
                        });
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

    Ok(movie)
}

/// Parse a Kodi movie NFO file into a `Movie`.
pub fn parse_nfo_file(path: &Path) -> Result<Movie, NfoError> {
    let mut content = String::new();
    File::open(path)?.read_to_string(&mut content)?;
    parse_nfo(&content)
}

/// Serialize a `Movie` to a Kodi movie NFO XML document.
pub fn to_nfo(movie: &Movie) -> String {
    let mut w = NfoBuf::new();
    w.start("movie");

    w.text("title", &movie.title);
    w.opt("originaltitle", movie.original_title.as_deref());
    w.text("sorttitle", &movie.sort_title);
    w.opt("year", movie.year.map(|y| y.to_string()).as_deref());
    w.opt("plot", movie.plot.as_deref());
    w.opt("outline", movie.outline.as_deref());
    w.opt("tagline", movie.tagline.as_deref());
    w.opt("runtime", movie.runtime.map(|r| r.to_string()).as_deref());

    if !movie.genres.is_empty() {
        w.start("genres");
        for g in &movie.genres { w.text("genre", g); }
        w.end("genres");
    }
    if !movie.actors.is_empty() {
        w.start("actors");
        for a in &movie.actors {
            w.start("actor");
            w.text("name", &a.name);
            if let Some(role) = &a.role { w.text("role", role); }
            w.end("actor");
        }
        w.end("actors");
    }
    write_person_list(&mut w, "directors", "director", &movie.directors);
    write_person_list(&mut w, "writers", "writer", &movie.writers);

    if !movie.ratings.is_empty() {
        w.start("ratings");
        for r in &movie.ratings {
            let mut attrs = vec![("name", r.source.as_str())];
            if !r.user { attrs.push(("max", "10")); }
            w.start_with_attrs("rating", attrs);
            w.text("value", &r.value.to_string());
            if let Some(v) = r.votes { w.text("votes", &v.to_string()); }
            w.end("rating");
        }
        w.end("ratings");
    }

    for tr in &movie.trailers { w.text("trailer", &tr.url); }

    if let Some(set) = &movie.set {
        w.start("set");
        w.text("name", set);
        w.end("set");
    }
    w.opt("mpaa", movie.mpaa.as_deref());
    w.opt("edition", movie.edition.as_deref());
    w.opt("language", movie.language.as_deref());
    if let Some(studio) = &movie.studio { w.text("studio", studio); }
    if !movie.tags.is_empty() {
        w.start("tags");
        for t in &movie.tags { w.text("tag", t); }
        w.end("tags");
    }

    if let Some(imdb) = &movie.ids.imdb_id { w.text("id", imdb); }
    if let Some(tmdb) = movie.ids.tmdb_id { w.text("tmdbId", &tmdb.to_string()); }
    if let Some(tvdb) = movie.ids.tvdb_id { w.text("tvdbId", &tvdb.to_string()); }

    w.text("watched", if movie.watched { "true" } else { "false" });
    w.text("playcount", &movie.play_count.to_string());

    w.end("movie");
    w.into_string()
}

fn write_person_list(w: &mut NfoBuf, plural: &str, singular: &str, people: &[Person]) {
    if people.is_empty() { return; }
    w.start(plural);
    for p in people { w.text(singular, &p.name); }
    w.end(plural);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<movie>
        <title>Matrix</title>
        <originaltitle>The Matrix</originaltitle>
        <year>1999</year>
        <runtime>136</runtime>
        <plot>A hacker learns the truth.</plot>
        <mpaa>PG-13</mpaa>
        <genres><genre>Action</genre><genre>Sci-Fi</genre></genres>
        <actors><actor><name>Will Smith</name><role>Morpheus</role></actor></actors>
        <directors><director>Wachowski</director></directors>
        <ratings><rating name="imdb" max="10"><value>8.7</value><votes>2000000</votes></rating></ratings>
        <trailer>https://youtu.be/abc</trailer>
        <set><name>Matrix Collection</name></set>
        <uniqueid type="imdb">tt0133093</uniqueid>
        <uniqueid type="tmdb">603</uniqueid>
        <watched>true</watched>
        <playcount>3</playcount>
    </movie>"#;

    #[test]
    fn parse_full_movie_nfo() {
        let m = parse_nfo(SAMPLE).unwrap();
        assert_eq!(m.title, "Matrix");
        assert_eq!(m.original_title.as_deref(), Some("The Matrix"));
        assert_eq!(m.year, Some(1999));
        assert_eq!(m.runtime, Some(136));
        assert_eq!(m.plot.as_deref(), Some("A hacker learns the truth."));
        assert_eq!(m.mpaa.as_deref(), Some("PG-13"));
        assert_eq!(m.genres, vec!["Action".to_string(), "Sci-Fi".to_string()]);
        assert_eq!(m.actors.len(), 1);
        assert_eq!(m.actors[0].name, "Will Smith");
        assert_eq!(m.actors[0].role.as_deref(), Some("Morpheus"));
        assert_eq!(m.directors[0].name, "Wachowski");
        assert_eq!(m.ratings.len(), 1);
        assert_eq!(m.ratings[0].source, "imdb");
        assert!((m.ratings[0].value - 8.7_f32).abs() < 0.01);
        assert_eq!(m.ratings[0].votes, Some(2_000_000));
        assert_eq!(m.trailers[0].url, "https://youtu.be/abc");
        assert_eq!(m.set.as_deref(), Some("Matrix Collection"));
        assert_eq!(m.ids.imdb_id.as_deref(), Some("tt0133093"));
        assert_eq!(m.ids.tmdb_id, Some(603));
        assert!(m.watched);
        assert_eq!(m.play_count, 3);
    }

    #[test]
    fn round_trip_preserves_fields() {
        let m1 = parse_nfo(SAMPLE).unwrap();
        let xml = to_nfo(&m1);
        let m2 = parse_nfo(&xml).unwrap();
        assert_eq!(m1.title, m2.title);
        assert_eq!(m1.year, m2.year);
        assert_eq!(m1.runtime, m2.runtime);
        assert_eq!(m1.genres, m2.genres);
        assert_eq!(m1.actors, m2.actors);
        assert_eq!(m1.directors, m2.directors);
        assert_eq!(m1.ratings.len(), m2.ratings.len());
        assert_eq!(m1.set, m2.set);
        assert_eq!(m1.ids, m2.ids);
        assert_eq!(m1.watched, m2.watched);
        assert_eq!(m1.play_count, m2.play_count);
    }

    #[test]
    fn parse_empty_year_is_none() {
        let m = parse_nfo("<movie><title>X</title><year></year></movie>").unwrap();
        assert_eq!(m.title, "X");
        assert_eq!(m.year, None);
    }
}
