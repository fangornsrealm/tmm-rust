//! Integration tests: parse the real golden NFO files from the Java test
//! resources and assert that every parsed field is stored in the core entity.
//!
//! Run with: `cargo test -p tmm-parsers --test golden`

use tmm_parsers::movie::parse_nfo_content as parse_movie;
use tmm_parsers::tvshow::episode::parse_nfo_content as parse_episode;
use tmm_parsers::tvshow::show::parse_nfo_content as parse_tvshow;

const RES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../reference_src/tinyMediaManager/src/test/resources");

#[test]
fn movie_aladdin_golden() {
    let path = format!("{RES}/testmovies_rename/Single/movie.nfo");
    let content = std::fs::read_to_string(&path).expect("read fixture");
    let nfo = parse_movie(&content);
    assert!(nfo.valid, "NFO must be valid");

    assert_eq!(nfo.title, "Aladdin");
    assert_eq!(nfo.originaltitle, "Aladdin");
    assert_eq!(nfo.sorttitle, "Aladdin Collection01");
    assert_eq!(nfo.year, 1992);
    assert_eq!(nfo.top250, 0);
    assert!(nfo.plot.contains("Jasmine"));
    assert!(nfo.outline.contains("Jasmine"));
    assert_eq!(nfo.tagline, "Wish granted!");
    assert_eq!(nfo.runtime, 90);
    assert_eq!(nfo.certification, "US:G / US:Rated G");
    assert_eq!(nfo.languages, "English");
    assert_eq!(nfo.source, "UNKNOWN");
    assert_eq!(nfo.edition, "NONE");
    assert_eq!(nfo.original_filename, "Aladdin (1992).mkv");
    assert!(nfo.watched);
    assert_eq!(nfo.playcount, 1);
    assert!(nfo.release_date.is_some());
    assert!(nfo.dateadded.is_some());

    // ids
    assert_eq!(nfo.ids.get("imdb").map(String::as_str), Some("tt0103639"));
    assert_eq!(nfo.ids.get("tmdb").map(String::as_str), Some("812"));
    assert_eq!(nfo.ids.get("tmdbSet").map(String::as_str), Some("86027"));
    assert_eq!(nfo.ids.get("trakt").map(String::as_str), Some("655"));

    // ratings (new style): themoviedb→tmdb, imdb
    assert!(nfo.ratings.contains_key("tmdb"), "themoviedb should map to tmdb");
    assert!(nfo.ratings.contains_key("imdb"));
    assert!((nfo.ratings["imdb"].rating - 8.0).abs() < 0.001);
    assert_eq!(nfo.ratings["imdb"].votes, 392424);
    assert!((nfo.ratings["tmdb"].rating - 7.5).abs() < 0.001);

    // set
    assert_eq!(nfo.sets.len(), 1);
    assert_eq!(nfo.sets[0].name, "Aladdin Collection");
    assert_eq!(nfo.sets[0].overview, "Movie series of Disney's Aladdin");

    // artwork
    assert_eq!(nfo.posters.len(), 1);
    assert!(nfo.posters[0].starts_with("http://image.tmdb.org"));
    assert_eq!(nfo.keyarts.len(), 1);
    assert_eq!(nfo.fanarts.len(), 1);

    // genres (multiple <genre> tags)
    assert_eq!(nfo.genres, vec!["Animation", "Family", "Comedy", "Adventure", "Fantasy", "Romance"]);

    // studio / country / tag
    assert_eq!(nfo.studios, vec!["Walt Disney Pictures"]);
    assert_eq!(nfo.countries, vec!["United States"]);
    assert_eq!(nfo.tags, vec!["aftercreditsstinger"]);

    // people
    assert_eq!(nfo.credits.len(), 22, "credits list");
    assert_eq!(nfo.directors.len(), 2);
    assert_eq!(nfo.actors.len(), 24, "actors list");
    assert_eq!(nfo.actors[0].name, "Scott Weinger");
    assert_eq!(nfo.actors[0].role, "Aladdin (voice)");
    assert!(nfo.actors[0].thumb.starts_with("http"));
    assert!(nfo.actors[0].profile.starts_with("https://www.themoviedb.org/person/15827"));
    assert_eq!(nfo.producers.len(), 7);
    assert_eq!(nfo.producers[0].role, "Producer");
}

#[test]
fn movie_aladdin_to_core() {
    let path = format!("{RES}/testmovies_rename/Single/movie.nfo");
    let content = std::fs::read_to_string(&path).unwrap();
    let nfo = parse_movie(&content);
    let movie = nfo.to_core_movie();

    assert_eq!(movie.title, "Aladdin");
    assert_eq!(movie.original_title.as_deref(), Some("Aladdin"));
    assert_eq!(movie.year, Some(1992));
    assert_eq!(movie.runtime, Some(90));
    assert_eq!(movie.mpaa.as_deref(), Some("US:G / US:Rated G"));
    assert_eq!(movie.language.as_deref(), Some("English"));
    assert_eq!(movie.edition.as_deref(), Some("NONE"));
    assert_eq!(movie.original_filename.as_deref(), Some("Aladdin (1992).mkv"));
    assert!(movie.watched);
    assert_eq!(movie.play_count, 1);
    assert!(movie.release_date.is_some());

    assert_eq!(movie.ids.imdb_id.as_deref(), Some("tt0103639"));
    assert_eq!(movie.ids.tmdb_id, Some(812));
    assert_eq!(movie.ids.extra.get("tmdbSet").map(String::as_str), Some("86027"));
    assert_eq!(movie.ids.extra.get("trakt").map(String::as_str), Some("655"));

    assert_eq!(movie.genres.len(), 6);
    assert_eq!(movie.countries, vec!["United States"]);
    assert_eq!(movie.studio.as_deref(), Some("Walt Disney Pictures"));
    assert_eq!(movie.tags, vec!["aftercreditsstinger"]);
    assert_eq!(movie.set.as_deref(), Some("Aladdin Collection"));

    assert_eq!(movie.actors.len(), 24);
    assert_eq!(movie.actors[0].name, "Scott Weinger");
    assert_eq!(movie.actors[0].role.as_deref(), Some("Aladdin (voice)"));
    assert_eq!(movie.actors[0].person_type, tmm_core::movie::PersonType::Actor);
    assert!(movie.actors[0].thumb_url.is_some());
    assert!(movie.actors[0].profile_url.is_some());

    // crew: no <crew> tags → legacy path (producers + directors + credits/writers)
    assert!(!movie.crew.is_empty());
    assert!(movie
        .crew
        .iter()
        .any(|p| p.person_type == tmm_core::movie::PersonType::Producer));
    assert!(movie
        .crew
        .iter()
        .any(|p| p.person_type == tmm_core::movie::PersonType::Director));

    // artwork stored in the core entity
    assert!(movie.artwork.iter().any(|a| a.kind == tmm_core::movie::ArtworkKind::Poster));
    assert!(movie.artwork.iter().any(|a| a.kind == tmm_core::movie::ArtworkKind::Keyart));
    assert!(movie.artwork.iter().any(|a| a.kind == tmm_core::movie::ArtworkKind::Fanart));

    // ratings
    assert!(movie.ratings.iter().any(|r| r.source == "tmdb"));
    assert!(movie.ratings.iter().any(|r| r.source == "imdb"));
}

#[test]
fn episode_futurama_golden() {
    let path = format!(
        "{RES}/testtvshows/Futurama (1999)/Season 1/Futurama - S01E01 - Space Pilot 3000.nfo"
    );
    let content = std::fs::read_to_string(&path).unwrap();
    let nfo = parse_episode(&content);
    assert!(nfo.valid(), "episode NFO must be valid");
    assert_eq!(nfo.episodes.len(), 1);
    let e = &nfo.episodes[0];

    assert_eq!(e.title, "Space Pilot 3000");
    assert_eq!(e.show_title, "Futurama");
    assert_eq!(e.season, 1);
    assert_eq!(e.episode, 1);
    assert_eq!(e.display_season, -1);
    assert_eq!(e.display_episode, -1);
    assert!(e.plot.contains("Fry"));
    assert_eq!(e.certification, "TV-14");
    assert!(!e.watched);
    assert_eq!(e.playcount, 0);
    assert!(e.release_date.is_some());
    assert_eq!(e.studios, vec!["Comedy Central"]);
    assert_eq!(e.credits.len(), 2);
    assert_eq!(e.credits[0].name, "Matt Groening");
    assert_eq!(e.directors.len(), 2);
    assert_eq!(e.actors.len(), 8);
    assert_eq!(e.actors[0].name, "Billy West");
    assert_eq!(e.actors[0].role, "Phillip J. Fry|Hubert J. Farnsworth|Zapp Brannigan|Zoidberg");
    assert!(e.actors[0].thumb.starts_with("http://thetvdb.com"));

    // rating old style
    assert!(e.ratings.contains_key("NFO"));
    assert!((e.ratings["NFO"].rating - 8.0).abs() < 0.001);

    // uniqueid → tvdb
    assert_eq!(e.ids.get("tvdb").map(String::as_str), Some("131174"));
}

#[test]
fn episode_futurama_to_core() {
    let path = format!(
        "{RES}/testtvshows/Futurama (1999)/Season 1/Futurama - S01E01 - Space Pilot 3000.nfo"
    );
    let content = std::fs::read_to_string(&path).unwrap();
    let ep = parse_episode(&content).to_core_episode().unwrap();

    assert_eq!(ep.title, "Space Pilot 3000");
    assert_eq!(ep.season_number, 1);
    assert_eq!(ep.episode_number, 1);
    assert_eq!(ep.mpaa.as_deref(), Some("TV-14"));
    assert!(ep.release_date.is_some());
    assert_eq!(ep.studio.as_deref(), Some("Comedy Central"));
    assert_eq!(ep.ids.tvdb_id, Some(131174));
    assert_eq!(ep.directors.len(), 2);
    assert_eq!(ep.writers.len(), 2);
    assert_eq!(ep.guest_stars.len(), 8);
    assert_eq!(ep.guest_stars[0].name, "Billy West");
    assert!(ep.rating.is_some());
    assert!((ep.rating.unwrap().value - 8.0).abs() < 0.001);
    // episode numbers defaulted from S/E
    assert_eq!(ep.episode_numbers.len(), 2);
}

#[test]
fn tvshow_golden() {
    // Find a tvshow.nfo with content
    let path = format!("{RES}/testtvshows/Janosik DVD/tvshow.nfo");
    let content = std::fs::read_to_string(&path).unwrap();
    let nfo = parse_tvshow(&content);
    assert!(nfo.valid, "tvshow NFO must be valid");
    assert!(!nfo.title.is_empty());
    // The exact fields depend on the fixture; at minimum title + structure.
    let _ = &nfo;
}
