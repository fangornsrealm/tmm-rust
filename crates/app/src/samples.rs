/// Invented, neutral sample data in the shape of a real media library.
use crate::model::*;

fn video_file(title: &str, mib: f64, codec: &str, audio: &str, res: &str, runtime: &str) -> MediaFile {
    MediaFile {
        filename: format!("{title}.mkv"),
        mtype: "Video".into(),
        size_kib: mib * 1024.0,
        video_codec: codec.into(),
        audio_codec: audio.into(),
        resolution: res.into(),
        runtime: runtime.into(),
        subtitle: "EN, DE".into(),
        created: "02.03.2025".into(),
    }
}

fn art_file(name: &str, mtype: &str, size_kib: f64, res: &str) -> MediaFile {
    MediaFile {
        filename: name.into(),
        mtype: mtype.into(),
        size_kib,
        video_codec: "-".into(),
        audio_codec: "-".into(),
        resolution: res.into(),
        runtime: "-".into(),
        subtitle: "-".into(),
        created: "02.03.2025".into(),
    }
}

fn sub_file(lang: &str, ext: &str, size_kib: f64) -> MediaFile {
    MediaFile {
        filename: format!("subtitles.{lang}.{ext}"),
        mtype: "Subtitle".into(),
        size_kib,
        video_codec: "-".into(),
        audio_codec: "-".into(),
        resolution: "-".into(),
        runtime: "-".into(),
        subtitle: lang.into(),
        created: "02.03.2025".into(),
    }
}

fn trailer(source: &str, quality: &str, name: &str) -> Trailer {
    Trailer { source: source.into(), quality: quality.into(), name: name.into() }
}

fn art(label: &str, dims: &str, lang: &str) -> Artwork {
    Artwork { label: label.into(), dimensions: dims.into(), language: lang.into(), path: String::new() }
}

pub fn sample_movies() -> Vec<Row> {
    let entries: [(&str, &str, i32, &str, &str, &str); 8] = [
        ("Aurora Horizon", "Aurora, Horizon, The", 2024, "A231001", "1 h 52 m", "PG-13"),
        ("Bright Meadow", "Bright Meadow, The", 2023, "A231002", "2 h 04 m", "PG-13"),
        ("Coastal Lights", "Coastal Lights", 2024, "A231003", "1 h 41 m", "PG"),
        ("Dawn Signal", "Dawn Signal", 2022, "A231004", "1 h 58 m", "R"),
        ("Ember Falls", "Ember Falls", 2025, "A231005", "2 h 12 m", "PG-13"),
        ("Foggy Harbour", "Foggy Harbour", 2023, "A231006", "1 h 47 m", "PG-13"),
        ("Golden Ridge", "Golden Ridge", 2024, "A90007", "1 h 36 m", "PG"),
        ("Harbour Moon", "Harbour Moon", 2025, "A231008", "2 h 08 m", "PG-13"),
    ];
    let cast: [(&str, &str); 4] = [
        ("Avery Stone", "Director"),
        ("Riley Hart", "Producer"),
        ("Noa Blake", "Writer"),
        ("Jude Mercer", "Composer"),
    ];
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let (title, sort, year, id, runtime, cert) = (e.0, e.1, e.2, e.3, e.4, e.5);
            let year = year as i32;
            let mut r = Row::default_for(Category::Movies, title, (1000 + i) as u64);
            r.sort_title = sort.to_owned();
            r.year = Some(year);
            r.external_id = id.to_owned();
            r.runtime = runtime.to_owned();
            r.certification = cert.to_owned();
            r.tagline = "A quiet world, a long road home.".into();
            r.plot = "A fictional drama about a small harbour town and the people tied to it: seasons changing, debts coming due, and one summer that decides everything.".into();
            for (n, role) in cast.iter().take(3 + (i % 2)) {
                r.crew.push(CrewMember { name: (*n).into(), role: (*role).into() });
            }
            r.media_files.push(video_file(title, 1800.0 + (i as f64) * 200.0, "H.265 (HEVC)", "E-AC-3", "3840x2160", runtime));
            r.media_files.push(art_file("nfo.xml", "NFO", 1.4, "-"));
            r.media_files.push(art_file("poster.jpg", "Poster", 348.0, "1280x1874"));
            r.media_files.push(art_file("fanart.jpg", "Fanart", 470.0, "1920x1080"));
            r.media_files.push(sub_file("EN", "srt", 68.0));
            r.media_files.push(sub_file("DE", "srt", 71.0));
            r.trailers.push(trailer("YouTube", "1080p", "Official Trailer"));
            r.trailers.push(trailer("YouTube", "720p", "Scene Preview"));
            r.artwork.push(art("Poster", "1280x1874", "EN"));
            r.artwork.push(art("Poster", "1280x1874", "DE"));
            r.artwork.push(art("Fanart", "1920x1080", "EN"));
            r.artwork.push(art("Fanart", "1920x1080", "DE"));
            r.artwork.push(art("Clear logo", "844x272", ""));
            r.artwork.push(art("Theme", "2448x2448", ""));
            r
        })
        .collect()
}

fn season(number: u32, year: Option<i32>, n_eps: u32) -> Season {
    let base_titles = ["Pilot", "First light", "Quiet road", "Long rain", "The other shore", "Last winter"];
    Season {
        number,
        year,
        plot: format!("Season {number}: a small group of people meet again, one evening at a time."),
        episodes: (1..=n_eps)
            .map(|e| Episode {
                number: e,
                title: format!("E{:02} {}", e, base_titles[((e - 1) as usize) % base_titles.len()]),
                runtime: format!("42 m {}", (e * 3) % 12) + " s",
                watched: (e % 3 == 0),
                flags: Default::default(),
            })
            .collect(),
    }
}

fn tv_show(id: u64, title: &str, year: i32, n_seasons: u32, eps_per: u32, status: &str, rating: &str) -> Row {
    let mut r = Row::default_for(Category::TvShows, title, id);
    r.year = Some(year);
    r.show_status = status.into();
    r.certification = rating.into();
    r.seasons = (1..=n_seasons)
        .map(|s| season(s, Some(year + s as i32 - 1), eps_per))
        .collect();
    r.seasons_total = n_seasons;
    r.episodes_total = n_seasons * eps_per;
    r.crew.push(CrewMember { name: "Dana Ruiz".into(), role: "Creator & Executive Producer".into() });
    r.crew.push(CrewMember { name: "Iris Calloway".into(), role: "Writer".into() });
    r.crew.push(CrewMember { name: "Owen Brandt".into(), role: "Director".into() });
    r.crew.push(CrewMember { name: "Mara Sol".into(), role: "Composer".into() });
    r.crew.push(CrewMember { name: "Ellis Vane".into(), role: "Actor".into() });
    r.crew.push(CrewMember { name: "June Park".into(), role: "Actress".into() });
    r.media_files.push(video_file(&format!("{title} S01E01"), 420.0, "H.264 (AVC)", "AAC", "1920x1080", "42 m 10 s"));
    r.media_files.push(video_file(&format!("{title} S01E02"), 418.0, "H.264 (AVC)", "AAC", "1920x1080", "44 m 03 s"));
    r.media_files.push(art_file("nfo.xml", "NFO", 1.8, "-"));
    r.media_files.push(art_file("poster.png", "Poster", 312.0, "1080x1620"));
    r.media_files.push(art_file("fanart.jpg", "Fanart", 255.0, "1920x1080"));
    r.media_files.push(art_file("clearlogo.png", "Clear logo", 64.0, "1920x608"));
    r.media_files.push(sub_file("EN", "srt", 30.0));
    r.media_files.push(sub_file("DE", "ass", 34.0));
    r.trailers.push(trailer("YouTube", "1080p", "Official Preview"));
    r.trailers.push(trailer("YouTube", "720p", "Recap"));
    r.artwork.push(art("Poster", "1080x1620", ""));
    r.artwork.push(art("Fanart", "1920x1080", ""));
    r.artwork.push(art("Season card", "800x450", ""));
    r.tagline = format!("Every season, a different door. ({rating})");
    r.plot = "Original fictional series: a fictional crew travels between towns solving small, human problems, one season at a time. Neutral placeholder text.".into();
    r
}

pub fn sample_tv_shows() -> Vec<Row> {
    vec![
        tv_show(2001, "Riverstone", 2021, 3, 8, "Ended", "TV-14"),
        tv_show(2002, "Northbound", 2019, 2, 8, "Ended", "TV-MA"),
        tv_show(2003, "Signal Hill", 2020, 1, 10, "Continuing", "TV-PG"),
        tv_show(2004, "The Quiet House", 2022, 4, 10, "Continuing", "TV-14"),
        tv_show(2005, "Windswept", 2023, 2, 9, "Ended", "TV-PG"),
        tv_show(2006, "Paper Lanterns", 2018, 3, 12, "Canceled", "TV-MA"),
        tv_show(2007, "Saltwater Bay", 2024, 1, 8, "Continuing", "TV-14"),
        tv_show(2008, "The Meadow Walk", 2020, 2, 12, "Ended", "TV-PG"),
        tv_show(2009, "Lantern Row", 2021, 2, 10, "Continuing", "TV-14"),
        tv_show(2010, "Harbor & Pine", 2017, 3, 12, "Ended", "TV-MA"),
        tv_show(2011, "Brightwater", 2022, 1, 6, "Continuing", "TV-PG"),
        tv_show(2012, "Old Pines", 2015, 3, 12, "Ended", "TV-MA"),
        tv_show(2013, "Stonebridge", 2019, 2, 11, "Canceled", "TV-14"),
    ]
}

pub fn sample_movie_sets() -> Vec<Row> {
    // The member titles here match real entries already in sample_movies().
    let sets: [(&str, i32, i32, &str, &[&str]); 8] = [
        ("Aurora Collection", 2021, 2024, "A90001", &["Aurora Horizon", "Bright Meadow", "Coastal Lights"]),
        ("Coastal Collection", 2022, 2025, "A90002", &["Coastal Lights", "Dawn Signal"]),
        ("Golden Collection", 2020, 2023, "A90003", &["Golden Ridge", "Foggy Harbour", "Dawn Signal"]),
        ("Harbour Collection", 2023, 2025, "A90004", &["Harbour Moon", "Foggy Harbour"]),
        ("Meadow Collection", 2021, 2024, "A90005", &["Bright Meadow", "Ember Falls", "Aurora Horizon"]),
        ("North Collection", 2020, 2022, "A90006", &["Dawn Signal", "Golden Ridge", "Ember Falls"]),
        ("Riverstone Collection", 2022, 2024, "A90007", &["Riverstone", "Harbour Moon"]),
        ("Windswept Collection", 2021, 2023, "A90008", &["Windswept", "Coastal Lights", "Aurora Horizon"]),
    ];
    sets.iter()
        .enumerate()
        .map(|(i, e)| {
            let title = e.0;
            let y1 = e.1;
            let y2 = e.2;
            let id = e.3;
            let members_tuple: &[&str] = e.4;
            let mut r = Row::default_for(Category::MovieSets, title, (3000 + i) as u64);
            r.year = Some(y2);
            r.external_id = id.to_owned();
            r.runtime = format!("{y1}-{y2}");
            r.members = members_tuple.iter().map(|s| (*s).to_owned()).collect();
            let n = r.members.len();
            r.plot = format!("A fictional collection of {n} related films ({y1}-{y2}).\n\nNeutral placeholder text for the collection summary.");
            r.crew.push(CrewMember { name: "Avery Stone".into(), role: "Curator".into() });
            r.crew.push(CrewMember { name: "Riley Hart".into(), role: "Producer".into() });
            r.media_files.push(art_file("nfo.xml", "NFO", 2.4, "-"));
            r.media_files.push(art_file("setposter.jpg", "Poster", 402.0, "1980x2970"));
            r.artwork.push(art("Set poster", "1980x2970", ""));
            r.artwork.push(art("Set banner", "1920x1080", ""));
            r
        })
        .collect()
}
