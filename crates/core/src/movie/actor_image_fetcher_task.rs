//! Movie actor image fetcher task.
//!
//! The Java `MovieActorImageFetcherTask` downloads a portrait for each cast
//! member into the movie folder's `actor/` subdirectory (Kodi's convention),
//! skipping actors that already have one. The person's image URL comes from
//! the scraper (`Person.thumb_url`). This task owns the pure path logic and
//! the download loop.

use std::path::PathBuf;
use uuid::Uuid;

use anyhow::Result;
use crate::movie::{Movie, Person};
use crate::movie::artwork::helper::download_to;

/// Task for fetching actor images for a movie.
pub struct MovieActorImageFetcherTask {
    movie: Movie,
    cleanup: bool,
}

impl MovieActorImageFetcherTask {
    pub fn new(movie: Movie) -> Self {
        Self { movie, cleanup: true }
    }

    /// Set whether to cleanup existing images.
    pub fn set_cleanup(&mut self, cleanup: bool) {
        self.cleanup = cleanup;
    }

    /// The actors this task will fetch (cast only, in NFO order).
    pub fn persons(&self) -> impl Iterator<Item = &Person> {
        self.movie.actors.iter()
    }

    /// The destination file for `person` under the movie folder.
    ///
    /// Layout: `<movie dir>/actor/<actor name>.jpg`. Falls back to the
    /// person's own directory when the movie has no video path.
    pub fn target_path(&self, person: &Person) -> Option<PathBuf> {
        let dir = self.movie.get_folder()?;
        let name = person.name.trim();
        if name.is_empty() {
            return None;
        }
        Some(dir.join("actor").join(format!("{name}.jpg")))
    }

    /// Execute: download an image for every actor that has a `thumb_url` and
    /// does not already have a file at its target. Returns the paths written.
    pub async fn execute(&self) -> Result<Vec<PathBuf>> {
        let mut written = Vec::new();
        for person in self.movie.actors.iter() {
            let Some(url) = person.thumb_url.as_deref().filter(|u| !u.is_empty()) else {
                continue;
            };
            let Some(dest) = self.target_path(person) else {
                continue;
            };
            if dest.exists() {
                continue;
            }
            if download_to(url, &dest).is_ok() {
                written.push(dest);
            }
        }
        Ok(written)
    }

    /// A helper so the task can be constructed from a bare id + person set
    /// (mirrors the Java constructor shape) without a full `Movie`.
    pub fn from_ids(movie_id: Uuid, persons: Vec<Person>) -> Self {
        let mut movie = Movie::new();
        movie.id = movie_id;
        movie.actors = persons;
        Self { movie, cleanup: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn person(name: &str) -> Person {
        Person::new(name)
    }

    #[test]
    fn target_path_is_actor_subfolder() {
        let mut movie = Movie::new();
        movie.file_path = Some(PathBuf::from("/movies/Inception/Inception.mkv"));
        let task = MovieActorImageFetcherTask::new(movie);
        assert_eq!(
            task.target_path(&person("Leonardo DiCaprio")).as_deref(),
            Some(Path::new("/movies/Inception/actor/Leonardo DiCaprio.jpg"))
        );
    }

    #[test]
    fn empty_cast_yields_no_persons() {
        let mut movie = Movie::new();
        movie.file_path = Some(PathBuf::from("/x/Inception.mkv"));
        let task = MovieActorImageFetcherTask::new(movie.clone());
        assert_eq!(task.persons().count(), 0);
    }

    #[test]
    fn from_ids_uses_given_id() {
        let id = Uuid::new_v4();
        let t = MovieActorImageFetcherTask::from_ids(id, vec![person("A")]);
        assert_eq!(t.movie.id, id);
        assert_eq!(t.persons().count(), 1);
    }
}
