//! Media genres for movies and TV shows

use std::cmp::Ordering;

/// Media genres with support for alternate names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MediaGenres {
    pub name: String,
    pub display_name: String,
    pub alternate_names: Vec<String>,
    pub priority: i32,
}

impl MediaGenres {
    fn new(name: &str, display_name: &str, priority: i32) -> Self {
        Self {
            name: name.to_string(),
            display_name: display_name.to_string(),
            alternate_names: Vec::new(),
            priority,
        }
    }

    fn with_alternates(mut self, alternate_names: Vec<String>) -> Self {
        self.alternate_names = alternate_names;
        self
    }

    // Standard movie genres
    pub fn action() -> MediaGenres { MediaGenres::new("ACTION", "Action", 0) }
    pub fn adventure() -> MediaGenres { MediaGenres::new("ADVENTURE", "Adventure", 1) }
    pub fn animation() -> MediaGenres { MediaGenres::new("ANIMATION", "Animation", 2) }
    pub fn anime() -> MediaGenres { MediaGenres::new("ANIME", "Anime", -1) }
    pub fn biography() -> MediaGenres { MediaGenres::new("BIOGRAPHY", "Biography", 3) }
    pub fn comedy() -> MediaGenres { MediaGenres::new("COMEDY", "Comedy", 4) }
    pub fn crime() -> MediaGenres { MediaGenres::new("CRIME", "Crime", 5) }
    pub fn documentary() -> MediaGenres { MediaGenres::new("DOCUMENTARY", "Documentary", 6) }
    pub fn drama() -> MediaGenres { MediaGenres::new("DRAMA", "Drama", 7) }
    pub fn family() -> MediaGenres { MediaGenres::new("FAMILY", "Family", 8) }
    pub fn fantasy() -> MediaGenres { MediaGenres::new("FANTASY", "Fantasy", 9) }
    pub fn foreign() -> MediaGenres { MediaGenres::new("FOREIGN", "Foreign", 10) }
    pub fn history() -> MediaGenres { MediaGenres::new("HISTORY", "History", 11) }
    pub fn horror() -> MediaGenres { MediaGenres::new("HORROR", "Horror", 12) }
    pub fn music() -> MediaGenres { MediaGenres::new("MUSIC", "Music", 13) }
    pub fn mystery() -> MediaGenres { MediaGenres::new("MYSTERY", "Mystery", 14) }
    pub fn romance() -> MediaGenres { MediaGenres::new("ROMANCE", "Romance", 15) }
    pub fn science_fiction() -> MediaGenres {
        MediaGenres::new("SCIENCE_FICTION", "Science Fiction", 16).with_alternates(vec![
            "Sci-Fi".to_string(),
            "Science-Fiction".to_string(),
        ])
    }
    pub fn sport() -> MediaGenres { MediaGenres::new("SPORT", "Sport", 17) }
    pub fn suspense() -> MediaGenres { MediaGenres::new("SUSPENSE", "Suspense", 18) }
    pub fn thriller() -> MediaGenres { MediaGenres::new("THRILLER", "Thriller", 19) }
    pub fn war() -> MediaGenres { MediaGenres::new("WAR", "War", 20) }
    pub fn western() -> MediaGenres { MediaGenres::new("WESTERN", "Western", 21) }

    /// Check if this genre matches a given name (including alternate names)
    pub fn matches(&self, name: &str) -> bool {
        let name_lower = name.to_lowercase();
        self.name.to_lowercase() == name_lower
            || self.display_name.to_lowercase() == name_lower
            || self.alternate_names.iter().any(|alt| alt.to_lowercase() == name_lower)
    }

    /// Get the display name
    pub fn display_name(&self) -> &str {
        &self.display_name
    }
}

impl PartialEq<&str> for MediaGenres {
    fn eq(&self, other: &&str) -> bool {
        self.matches(other)
    }
}

impl PartialOrd for MediaGenres {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for MediaGenres {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority.cmp(&other.priority)
    }
}

/// Get all available genres
pub fn get_all_genres() -> Vec<MediaGenres> {
    vec![
        MediaGenres::action(),
        MediaGenres::adventure(),
        MediaGenres::animation(),
        MediaGenres::anime(),
        MediaGenres::biography(),
        MediaGenres::comedy(),
        MediaGenres::crime(),
        MediaGenres::documentary(),
        MediaGenres::drama(),
        MediaGenres::family(),
        MediaGenres::fantasy(),
        MediaGenres::foreign(),
        MediaGenres::history(),
        MediaGenres::horror(),
        MediaGenres::music(),
        MediaGenres::mystery(),
        MediaGenres::romance(),
        MediaGenres::science_fiction(),
        MediaGenres::sport(),
        MediaGenres::suspense(),
        MediaGenres::thriller(),
        MediaGenres::war(),
        MediaGenres::western(),
    ]
}

/// Get a genre by name
pub fn get_genre_by_name(name: &str) -> Option<MediaGenres> {
    for genre in get_all_genres() {
        if genre.matches(name) {
            return Some(genre);
        }
    }
    None
}
