//! Synthetic full-coverage tests: exercise every parse path that the Java
//! reference implements but that the golden fixtures don't cover.

use tmm_parsers::movie::parse_nfo_content as parse_movie;
use tmm_parsers::tvshow::episode::parse_nfo_content as parse_episode;
use tmm_parsers::tvshow::season::parse_nfo_content as parse_season;
use tmm_parsers::tvshow::show::parse_nfo_content as parse_tvshow;

#[test]
fn movie_trailer_stores_raw_text_java_semantics() {
    // Java movie parseTrailer() stores the raw NFO text when non-blank.
    let xml = r#"
    <movie>
      <title>T</title>
      <trailer>https://example.com/t.mp4</trailer>
      <trailer>plugin://plugin.video.youtube/play/?video_id=abc123</trailer>
    </movie>"#;
    let nfo = parse_movie(xml);
    assert_eq!(nfo.trailers, vec![
        "https://example.com/t.mp4",
        "plugin://plugin.video.youtube/play/?video_id=abc123",
    ]);
    let movie = nfo.to_core_movie();
    assert_eq!(movie.trailers.len(), 2);
    assert!(movie.trailers.iter().all(|t| t.in_nfo));
    assert!(movie.trailers.iter().all(|t| t.provider.as_deref() == Some("from NFO")));
}

#[test]
fn plugin_trailer_rewrite_helper() {
    // The shared rewrite helper used for shows/episodes resolves plugin links.
    assert_eq!(
        tmm_parsers::common::parsing::normalize_trailer_show("plugin://plugin.video.youtube/play/?video_id=abc123").as_deref(),
        Some("https://www.youtube.com/watch?v=abc123")
    );
    assert_eq!(
        tmm_parsers::common::parsing::normalize_trailer_show("https://example.com/t.mp4").as_deref(),
        Some("https://example.com/t.mp4")
    );
    assert_eq!(
        tmm_parsers::common::parsing::normalize_trailer_show("").is_none(),
        true
    );
}

#[test]
fn movie_all_legacy_styles() {
    let xml = r#"
    <movie>
      <title>M</title>
      <rating>6.5</rating>
      <votes>1,000</votes>
      <userrating>9</userrating>
      <criticrating>87</criticrating>
      <sets><set order="1">Legacy Set</set></sets>
      <credits>John Doe, Jane Smith</credits>
      <director>Dir One / Dir Two</director>
      <studio>Studio A, Studio B</studio>
      <country>US, DE</country>
      <genres><genre>Action / Drama</genre></genres>
      <fanart url="https://prefix.example.com/">bg.jpg</fanart>
      <id>tt1234567</id>
      <languages>English, Deutsch</languages>
      <watched>false</watched>
    </movie>"#;
    let nfo = parse_movie(xml);

    // legacy rating + votes (thousands separator)
    assert!((nfo.ratings["NFO"].rating - 6.5).abs() < 0.001);
    assert_eq!(nfo.ratings["NFO"].votes, 1000);
    // user rating
    assert!((nfo.ratings["user"].rating - 9.0).abs() < 0.001);
    // criticrating → tomatometer, max 100
    assert!((nfo.ratings["tomatometerallcritics"].rating - 87.0).abs() < 0.001);
    assert_eq!(nfo.ratings["tomatometerallcritics"].max_value, 100);

    // legacy <sets>
    assert_eq!(nfo.sets.len(), 1);
    assert_eq!(nfo.sets[0].name, "Legacy Set");

    // single credits tag split on comma
    assert_eq!(nfo.credits.len(), 2);
    assert_eq!(nfo.credits[0].name, "John Doe");
    // single director tag split on /
    assert_eq!(nfo.directors.len(), 2);
    assert_eq!(nfo.directors[1].name, "Dir Two");
    // studio split
    assert_eq!(nfo.studios, vec!["Studio A", "Studio B"]);
    // country split
    assert_eq!(nfo.countries, vec!["US", "DE"]);
    // genre split on /
    assert_eq!(nfo.genres, vec!["Action", "Drama"]);
    // fanart with url prefix
    assert_eq!(nfo.fanarts, vec!["https://prefix.example.com/bg.jpg"]);
    // imdb id
    assert_eq!(nfo.ids.get("imdb").map(String::as_str), Some("tt1234567"));
    // languages
    assert_eq!(nfo.languages, "English, Deutsch");
    // watched
    assert!(!nfo.watched);

    // mapped into the core movie
    let movie = nfo.to_core_movie();
    assert!(movie.ratings.iter().any(|r| r.source == "tomatometerallcritics"));
    assert_eq!(movie.studio.as_deref(), Some("Studio A / Studio B"));
    assert_eq!(movie.countries, vec!["US", "DE"]);
    assert!(movie
        .artwork
        .iter()
        .any(|a| a.url == "https://prefix.example.com/bg.jpg"));
}

#[test]
fn movie_set_with_tmdbcolid() {
    let xml = r#"
    <movie>
      <title>M</title>
      <set tmdbcolid="12345">
        <name>My Collection</name>
        <setdescription>desc</setdescription>
      </set>
    </movie>"#;
    let nfo = parse_movie(xml);
    assert_eq!(nfo.sets.len(), 1);
    assert_eq!(nfo.sets[0].name, "My Collection");
    assert_eq!(nfo.sets[0].overview, "desc");
    assert_eq!(nfo.sets[0].tmdb_id, 12345);

    let movie = nfo.to_core_movie();
    assert_eq!(movie.set.as_deref(), Some("My Collection"));
    assert_eq!(movie.set_tmdb_id, Some(12345));
}

#[test]
fn movie_nextpvr_style() {
    let xml = r#"
    <recording>
      <title>Recorded Movie</title>
      <description>A recorded film.</description>
      <rating>PG-13</rating>
      <genres><genre>Drama</genre></genres>
    </recording>"#;
    let nfo = parse_movie(xml);
    assert!(nfo.valid);
    assert_eq!(nfo.title, "Recorded Movie");
    assert_eq!(nfo.plot, "A recorded film.");
    // certification comes from the rating tag in nextpvr style
    assert_eq!(nfo.certification, "PG-13");
    assert_eq!(nfo.genres, vec!["Drama"]);
}

#[test]
fn tvshow_fanart_prefix_and_season_artwork() {
    let xml = r#"
    <tvshow>
      <title>S</title>
      <thumb aspect="poster" type="season" season="2">https://x.example.com/s2p.jpg</thumb>
      <thumb aspect="banner" type="season" season="1">https://x.example.com/s1b.jpg</thumb>
      <namedseason number="3">The Third Year</namedseason>
      <seasonplot number="3">Plot of season 3.</seasonplot>
      <episode_groups>
        <episode id="aired" name="Aired" active="true" season="1" episode="5"/>
        <episode id="display" name="DVD" active="false" season="2" episode="1"/>
      </episode_groups>
      <status>Continuing</status>
    </tvshow>"#;
    let nfo = parse_tvshow(xml);
    assert!(nfo.valid);
    assert_eq!(nfo.title, "S");

    // season artwork maps
    assert_eq!(nfo.season_posters[&2], vec!["https://x.example.com/s2p.jpg"]);
    assert_eq!(nfo.season_banners[&1], vec!["https://x.example.com/s1b.jpg"]);
    // named seasons
    assert_eq!(nfo.season_titles[&3], "The Third Year");
    assert_eq!(nfo.season_plots[&3], "Plot of season 3.");
    // episode groups
    assert_eq!(nfo.episode_groups.len(), 2);
    assert_eq!(nfo.episode_groups[0].group, "Aired");
    assert_eq!(nfo.episode_groups[0].season, 1);
    assert_eq!(nfo.episode_groups[0].episode, 5);
    assert_eq!(nfo.episode_group_active.as_deref(), Some("aired"));
    // status
    assert!(matches!(nfo.status, tmm_core::tvshow::AiredStatus::Continuing));

    let show = nfo.to_core_tvshow();
    assert!(matches!(show.status, Some(tmm_core::tvshow::AiredStatus::Continuing)));
    // seasons created from namedseason/seasonplot/season artwork
    assert!(show.seasons.iter().any(|s| s.season_number == 3));
    let s3 = show.seasons.iter().find(|s| s.season_number == 3).unwrap();
    assert_eq!(s3.title.as_deref(), Some("The Third Year"));
    assert_eq!(s3.plot.as_deref(), Some("Plot of season 3."));
    assert!(show
        .seasons
        .iter()
        .find(|s| s.season_number == 2)
        .unwrap()
        .artwork
        .iter()
        .any(|a| a.kind == tmm_core::movie::ArtworkKind::Poster));
    // episode groups + active group stored on the show
    assert_eq!(show.episode_groups.len(), 2);
    assert!(show
        .episode_groups
        .iter()
        .any(|n| n.group.eq_ignore_ascii_case("aired") && n.season == 1 && n.episode == 5));
    assert_eq!(show.episode_group.as_deref(), Some("aired"));
}

#[test]
fn season_nfo_full() {
    let xml = r#"
    <season>
      <seasonnumber>4</seasonnumber>
      <title>Fourth Season</title>
      <sorttitle>s04</sorttitle>
      <plot>Season four plot.</plot>
      <user_note>My note</user_note>
      <thumb aspect="poster">https://p.example.com/p.jpg</thumb>
      <thumb aspect="landscape">https://t.example.com/t.jpg</thumb>
      <fanart url="https://prefix.example.com/">f.jpg</fanart>
    </season>"#;
    let nfo = parse_season(xml);
    assert!(nfo.valid);
    assert_eq!(nfo.season, 4);
    assert_eq!(nfo.title, "Fourth Season");
    assert_eq!(nfo.sort_title, "s04");
    assert_eq!(nfo.plot, "Season four plot.");
    assert_eq!(nfo.user_note, "My note");
    assert_eq!(nfo.posters, vec!["https://p.example.com/p.jpg"]);
    assert_eq!(nfo.thumbs, vec!["https://t.example.com/t.jpg"]);
    assert_eq!(nfo.fanarts, vec!["https://prefix.example.com/f.jpg"]);

    let season = nfo.to_core_season();
    assert_eq!(season.season_number, 4);
    assert_eq!(season.title.as_deref(), Some("Fourth Season"));
    assert_eq!(season.plot.as_deref(), Some("Season four plot."));
    assert_eq!(season.note.as_deref(), Some("My note"));
    assert_eq!(season.artwork.len(), 3);
}

#[test]
fn season_nfo_invalid_without_number() {
    let xml = "<season><title>X</title></season>";
    let nfo = parse_season(xml);
    assert!(!nfo.valid, "season NFO without seasonnumber is invalid");
}

#[test]
fn episode_nextpvr_style() {
    let xml = r#"
    <recording>
      <subtitle>Recorded Episode</subtitle>
      <description>Plot of the episode.</description>
      <rating>TV-14</rating>
      <original_air_date>2001-05-01</original_air_date>
      <genres><genre>Sci-Fi</genre></genres>
    </recording>"#;
    let nfo = parse_episode(xml);
    assert_eq!(nfo.episodes.len(), 1);
    let e = &nfo.episodes[0];
    assert_eq!(e.title, "Recorded Episode");
    assert_eq!(e.plot, "Plot of the episode.");
    assert_eq!(e.certification, "TV-14");
    assert!(e.release_date.is_some());
    assert_eq!(e.genres, vec!["Sci-Fi"]);
}

#[test]
fn episode_multiple_episodedetails_and_display_numbers() {
    let xml = r#"
    <episodedetails>
      <title>Ep One</title>
      <season>2</season>
      <episode>10</episode>
      <displayseason>3</displayseason>
      <displayepisode>2</displayepisode>
      <actor><name>Guy</name><type>GuestStar</type><role>Part</role></actor>
      <crew><name>C</name><role>Writer</role><subrole>Script</subrole></crew>
    </episodedetails>"#;
    let nfo = parse_episode(xml);
    assert!(nfo.valid());
    let ep = nfo.to_core_episode().unwrap();
    assert_eq!(ep.season_number, 2);
    assert_eq!(ep.episode_number, 10);
    assert_eq!(ep.display_season, Some(3));
    assert_eq!(ep.display_episode, Some(2));

    // guest star actor
    assert_eq!(ep.guest_stars.len(), 1);
    assert_eq!(ep.guest_stars[0].person_type, tmm_core::movie::PersonType::Guest);
    assert_eq!(ep.guest_stars[0].role.as_deref(), Some("Part"));

    // crew with type + subrole
    assert_eq!(ep.crew.len(), 1);
    assert_eq!(ep.crew[0].name, "C");
    assert_eq!(ep.crew[0].person_type, tmm_core::movie::PersonType::Crew);
    assert_eq!(ep.crew[0].role.as_deref(), Some("Writer"));
}

#[test]
fn episode_episode_groups() {
    let xml = r#"
    <episodedetails>
      <title>Ep</title>
      <season>1</season>
      <episode>1</episode>
      <episode_groups>
        <episode id="aired" name="Aired" season="1" episode="1"/>
        <episode id="display" name="Display" season="2" episode="7"/>
      </episode_groups>
    </episodedetails>"#;
    let nfo = parse_episode(xml);
    assert_eq!(nfo.episodes[0].episode_numbers.len(), 2, "raw episode numbers parsed: {:?}", nfo.episodes[0].episode_numbers);
    let ep = nfo.to_core_episode().unwrap();
    assert_eq!(ep.episode_numbers.len(), 2, "core episode numbers: {:?}", ep.episode_numbers);
    assert_eq!(ep.episode_numbers.len(), 2);
    assert!(ep.episode_numbers.iter().any(|n| n.group == "aired" && n.season == 1 && n.episode == 1));
    assert!(ep
        .episode_numbers
        .iter()
        .any(|n| n.group == "display" && n.season == 2 && n.episode == 7));
}

#[test]
fn unsupported_elements_are_captured() {
    let xml = r#"
    <movie>
      <title>T</title>
      <customwidget foo="bar">whatever</customwidget>
    </movie>"#;
    let nfo = parse_movie(xml);
    assert!(
        nfo.unsupported_elements.iter().any(|e| e.contains("customwidget")),
        "custom element should be recorded as unsupported, got {:?}",
        nfo.unsupported_elements
    );
}

#[test]
fn unsupported_elements_tvshow_ignores_epbookmark() {
    let xml = r#"
    <tvshow>
      <title>T</title>
      <epbookmark>x</epbookmark>
      <unknownthing>z</unknownthing>
    </tvshow>"#;
    let nfo = parse_tvshow(xml);
    assert!(
        !nfo.unsupported_elements.iter().any(|e| e.contains("epbookmark")),
        "epbookmark is in the IGNORE list and must not be unsupported"
    );
    assert!(nfo
        .unsupported_elements
        .iter()
        .any(|e| e.contains("unknownthing")));
}
