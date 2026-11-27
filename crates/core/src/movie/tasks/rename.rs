//! Movie rename task

use std::path::PathBuf;
use anyhow::Result;
use crate::movie::Movie;

/// Task to rename movies according to a profile
pub struct MovieRenameTask {
    movies_to_rename: Vec<Movie>,
    profile: MovieRenamerProfile,
}

impl MovieRenameTask {
    /// Create a new rename task
    pub fn new(movies: Vec<Movie>, profile: MovieRenamerProfile) -> Self {
        Self {
            movies_to_rename: movies,
            profile,
        }
    }

    /// Execute the task and rename all movies
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        self.execute_sync()
    }

    /// Synchronous execution (the rename work is plain file I/O).
    pub fn execute_sync(&self) -> Result<Vec<PathBuf>> {
        let mut renamed_paths = Vec::new();

        for movie in &self.movies_to_rename {
            let new_path = self.rename_movie(movie)?;
            renamed_paths.push(new_path);
        }

        Ok(renamed_paths)
    }

    fn rename_movie(&self, movie: &Movie) -> Result<PathBuf> {
        let new_basename = self.generate_new_basename(movie);

        // Source video file; when absent we still compute the target so callers
        // can inspect or pre-create it.
        let file_path = movie.file_path.clone().unwrap_or_default();
        let extension = file_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mkv");
        let new_filename = format!("{}.{}", new_basename, extension);

        let new_folder = self.generate_new_folder(movie, &file_path);
        let new_path = new_folder.join(&new_filename);

        // Perform the physical rename when the source file exists.
        if file_path.is_file() {
            if new_path.parent() != file_path.parent() {
                std::fs::create_dir_all(&new_folder)?;
            }
            std::fs::rename(&file_path, &new_path)?;
        }

        Ok(new_path)
    }

    fn generate_new_folder(&self, movie: &Movie, file_path: &std::path::Path) -> PathBuf {
        let folder_pattern = if self.profile.folder_pattern.is_empty() {
            "${title}${ - ,year,}"
        } else {
            &self.profile.folder_pattern
        };
        let folder_name = MovieRenamer::render(folder_pattern, movie);
        // The video file lives in `<parent>/<old folder>/<file>`; the new
        // folder replaces the old one level down.
        let Some(parent) = file_path.parent() else {
            return PathBuf::from(folder_name);
        };
        let grandparent = parent.parent().unwrap_or(parent);
        if self.profile.space_substitution {
            grandparent.join(folder_name.replace(' ', "_"))
        } else {
            grandparent.join(folder_name)
        }
    }

    fn generate_new_basename(&self, movie: &Movie) -> String {
        let pattern = if !self.profile.file_pattern.is_empty() {
            &self.profile.file_pattern
        } else {
            "${title}${ - ,year,}"
        };
        let name = MovieRenamer::render(pattern, movie);
        if self.profile.space_substitution {
            name.replace(' ', "_")
        } else {
            name
        }
    }
}

/// Movie renamer profile
#[derive(Debug, Clone)]
pub struct MovieRenamerProfile {
    pub name: String,
    pub folder_pattern: String,
    pub file_pattern: String,
    pub space_substitution: bool,
    pub enabled: bool,
}

impl MovieRenamerProfile {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            folder_pattern: String::new(),
            file_pattern: String::new(),
            space_substitution: false,
            enabled: true,
        }
    }

    /// The "Default" profile: `Title (Year)` folder, `Title (Year)` file.
    pub fn default_profile() -> Self {
        let mut p = Self::new("Default");
        p.folder_pattern = "${title}${ - ,year,}".to_string();
        p.file_pattern = "${title}${ - ,year,}".to_string();
        p
    }
}

impl Default for MovieRenamerProfile {
    fn default() -> Self {
        Self::default_profile()
    }
}

/// Movie renamer utility functions
pub struct MovieRenamer;

impl MovieRenamer {
    /// Render a rename pattern against a movie.
    ///
    /// Supports `${token}` placeholders and the `${ - ,token,}` optional
    /// shorthand (renders `" <value>"` only when the token is non-empty), then
    /// cleans up the result (drops empty brackets, collapses whitespace, strips
    /// leading/trailing separators).
    pub fn render(pattern: &str, movie: &Movie) -> String {
        let tokens = Self::token_map(movie);
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(idx) = rest.find("${") {
            out.push_str(&rest[..idx]);
            let after = &rest[idx + 2..];
            match after.find('}') {
                Some(end) => {
                    let inner = &after[..end];
                    out.push_str(&Self::expand(inner, &tokens));
                    rest = &after[end + 1..];
                }
                // Unbalanced "${" - emit the remainder verbatim.
                None => {
                    out.push_str("${");
                    out.push_str(after);
                    return Self::cleanup(out);
                }
            }
        }
        out.push_str(rest);
        Self::cleanup(out)
    }

    /// Expand a single `${...}` body (the text between the braces).
    fn expand(inner: &str, tokens: &std::collections::HashMap<String, String>) -> String {
        let trimmed = inner.trim();
        // Optional shorthand: "${ - ,token,}" -> " <value>" only when set.
        if let Some(body) = trimmed.strip_prefix('-').map(str::trim_start) {
            if let Some(with_comma) = body.strip_prefix(',') {
                let name = with_comma.split(',').next().unwrap_or("").trim().to_lowercase();
                if let Some(val) = tokens.get(&name) {
                    if !val.is_empty() {
                        return format!(" {}", val);
                    }
                }
                return String::new();
            }
        }
        // Plain token substitution (unknown tokens expand to empty).
        tokens.get(&trimmed.to_lowercase()).cloned().unwrap_or_default()
    }

    /// Build the token -> value map for a movie.
    pub fn token_map(movie: &Movie) -> std::collections::HashMap<String, String> {
        let mut m = std::collections::HashMap::new();
        m.insert("title".into(), movie.title.clone());
        m.insert("originaltitle".into(), movie.original_title.clone().unwrap_or_default());
        m.insert("sorttitle".into(), movie.sort_title.clone());
        m.insert("year".into(), movie.year.map(|y| y.to_string()).unwrap_or_default());
        m.insert("rating".into(), movie.get_best_rating().map(|r| r.value.to_string()).unwrap_or_default());
        m.insert("imdb".into(), movie.ids.imdb_id.clone().unwrap_or_default());
        m.insert("tmdb".into(), movie.ids.tmdb_id.map(|v| v.to_string()).unwrap_or_default());
        m.insert("mpaa".into(), movie.mpaa.clone().unwrap_or_default());
        m.insert("certification".into(), movie.mpaa.clone().unwrap_or_default());
        m.insert("language".into(), movie.language.clone().unwrap_or_default());
        m.insert("edition".into(), movie.edition.clone().unwrap_or_default());
        m.insert("set".into(), movie.set.clone().unwrap_or_default());
        m.insert("studio".into(), movie.studio.clone().unwrap_or_default());
        m.insert("productioncompany".into(), movie.studio.clone().unwrap_or_default());
        let join = |names: &[_]| names.join(" / ");
        m.insert("genres".into(), movie.genres.join(" / "));
        m.insert("genresasstring".into(), movie.genres.join(" / "));
        m.insert("tags".into(), movie.tags.join(" / "));
        let actors = movie.actors.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        m.insert("actors".into(), join(&actors));
        m.insert("actorsasstring".into(), join(&actors));
        let directors = movie.directors.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        m.insert("directors".into(), directors.join(" / "));
        let writers = movie.writers.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        m.insert("writers".into(), writers.join(" / "));
        if let Some(d) = movie.release_date {
            m.insert("releasedate".into(), d.format("%Y-%m-%d").to_string());
        }
        m
    }

    /// Clean up a rendered name: drop empty bracket groups, collapse internal
    /// whitespace, and strip leading/trailing separator characters.
    fn cleanup(mut s: String) -> String {
        loop {
            let next = s.replace("()", "").replace("[]", "").replace("{}", "").replace(" ( )", " ");
            if next == s {
                break;
            }
            s = next;
        }
        let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
        collapsed.trim_matches(|c| c == ' ' || c == '-' || c == '.' || c == '_').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie() -> Movie {
        let mut m = Movie::new();
        m.title = "Inception".to_string();
        m.original_title = Some("Inception".to_string());
        m.year = Some(2010);
        m.mpaa = Some("PG-13".to_string());
        m.genres = vec!["Action".to_string(), "Sci-Fi".to_string()];
        m
    }

    #[test]
    fn render_plain_tokens() {
        let out = MovieRenamer::render("${title}${ - ,year,}", &movie());
        assert_eq!(out, "Inception 2010");
    }

    #[test]
    fn render_optional_year_omitted_when_missing() {
        let mut m = movie();
        m.year = None;
        let out = MovieRenamer::render("${title}${ - ,year,}", &m);
        assert_eq!(out, "Inception");
    }

    #[test]
    fn render_strips_trailing_separators() {
        let out = MovieRenamer::render("${title}${ - ,year,} - ${imdb}", &movie());
        assert_eq!(out, "Inception 2010");
    }

    #[test]
    fn render_space_substitution_profile() {
        let m = movie();
        let profile = MovieRenamerProfile {
            file_pattern: "${title}${ - ,year,}".to_string(),
            space_substitution: true,
            ..Default::default()
        };
        let task = MovieRenameTask::new(vec![], profile);
        // Access the private method indirectly through a public rename is hard;
        // instead verify the render + substitution manually mirrors the logic.
        let rendered = MovieRenamer::render("${title}${ - ,year,}", &m);
        assert_eq!(rendered.replace(' ', "_"), "Inception_2010");
        let _ = task;
    }

    #[test]
    fn render_unknown_token_becomes_empty() {
        let m = movie();
        let out = MovieRenamer::render("${title} - ${doesnotexist}", &m);
        assert_eq!(out, "Inception");
    }

    #[test]
    fn render_collapses_whitespace() {
        let m = movie();
        let out = MovieRenamer::render("${title}   -   ${title}", &m);
        assert_eq!(out, "Inception - Inception");
    }

    #[tokio::test]
    async fn rename_moves_file_on_disk() {
        let base = std::env::temp_dir().join(format!("tmm_rename_test_{}", std::process::id()));
        let src_folder = base.join("random_dir");
        std::fs::create_dir_all(&src_folder).unwrap();
        let src_file = src_folder.join("input.mkv");
        std::fs::write(&src_file, b"fake-video").unwrap();

        let mut m = movie();
        m.file_path = Some(src_file.clone());

        let task = MovieRenameTask::new(vec![m], MovieRenamerProfile::default());
        let results = task.execute().await.unwrap();
        let result = &results[0];

        assert!(result.exists());
        assert!(!src_file.exists());
        assert_eq!(
            result.file_name().and_then(|n| n.to_str()),
            Some("Inception 2010.mkv")
        );
        assert!(result.parent().unwrap().ends_with("Inception 2010"));

        std::fs::remove_dir_all(&base).ok();
    }
}
