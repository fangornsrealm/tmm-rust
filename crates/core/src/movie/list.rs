//! Movie list module - manages a collection of movies and movie sets

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use uuid::Uuid;

use crate::movie::Movie;
use crate::movie_set::MovieSet;

/// Movie list - manages a collection of movies and movie sets
pub struct MovieList {
    movie_list: Vec<Movie>,
    movie_set_list: Vec<MovieSet>,
    by_db_id: HashMap<Uuid, Movie>,
    by_path: HashMap<PathBuf, Vec<Movie>>,
}

impl Default for MovieList {
    fn default() -> Self {
        Self::new()
    }
}

impl MovieList {
    pub fn new() -> Self {
        Self {
            movie_list: Vec::new(),
            movie_set_list: Vec::new(),
            by_db_id: HashMap::new(),
            by_path: HashMap::new(),
        }
    }

    /// Add a movie to the list
    pub fn add_movie(&mut self, movie: Movie) {
        let id = movie.id;
        let paths = movie.media_files.iter().filter_map(|_| movie.file_path.clone()).collect::<Vec<_>>();
        
        self.movie_list.push(movie.clone());
        self.by_db_id.insert(id, movie.clone());
        
        for path in paths {
            self.by_path.entry(path).or_insert_with(Vec::new).push(movie.clone());
        }
    }

    /// Get all movies
    pub fn get_movies(&self) -> &[Movie] {
        &self.movie_list
    }

    /// Get a movie by its database ID
    pub fn find_by_db_id(&self, id: Uuid) -> Option<&Movie> {
        self.by_db_id.get(&id)
    }

    /// Find movies by path
    pub fn find_by_path(&self, path: &PathBuf) -> Vec<Movie> {
        self.by_path.get(path).cloned().unwrap_or_default()
    }

    /// Get the count of movies
    pub fn get_movie_count(&self) -> usize {
        self.movie_list.len()
    }

    /// Add a movie set to the list
    pub fn add_movie_set(&mut self, movie_set: MovieSet) {
        self.movie_set_list.push(movie_set);
    }

    /// Get all movie sets
    pub fn get_movie_set_list(&self) -> &[MovieSet] {
        &self.movie_set_list
    }

    /// Get the count of movie sets
    pub fn get_movie_set_count(&self) -> usize {
        self.movie_set_list.len()
    }

    /// Find a movie set by name and (optionally) TMDB ID.
    pub fn find_movie_set(&self, title: &str, tmdb_id: i32) -> Option<&MovieSet> {
        self.movie_set_list.iter().find(|ms| {
            ms.name == title
                && ms.tmdb_id.map_or(true, |id| id as i32 == tmdb_id)
        })
    }

    /// Get a movie set by title and TMDB ID
    pub fn get_movie_set(&self, title: &str, tmdb_id: i32) -> Option<&MovieSet> {
        self.find_movie_set(title, tmdb_id)
    }

    /// Search for movies matching a search term
    pub fn search_movies(&self, search_term: &str) -> Vec<&Movie> {
        let term = search_term.to_lowercase();
        self.movie_list.iter().filter(|m| {
            m.title.to_lowercase().contains(&term) || 
            m.sort_title.to_lowercase().contains(&term) ||
            m.original_title.as_ref().map_or(false, |t| t.to_lowercase().contains(&term))
        }).collect()
    }

    /// Find duplicate movies based on title and path
    pub fn find_duplicates(&self) -> Vec<Vec<&Movie>> {
        let mut groups: HashMap<String, Vec<&Movie>> = HashMap::new();
        
        for movie in &self.movie_list {
            let key = movie.title.to_lowercase();
            groups.entry(key).or_default().push(movie);
        }
        
        groups.into_values().filter(|v| v.len() > 1).collect()
    }

    /// Get unique years from movies
    pub fn get_years(&self) -> Vec<i32> {
        let mut years: HashSet<i32> = HashSet::new();
        for movie in &self.movie_list {
            if let Some(year) = movie.year {
                years.insert(year);
            }
        }
        let mut years_vec: Vec<i32> = years.into_iter().collect();
        years_vec.sort();
        years_vec
    }

    /// Get unique genres from movies
    pub fn get_genres(&self) -> Vec<String> {
        let mut genres: HashSet<String> = HashSet::new();
        for movie in &self.movie_list {
            for genre in &movie.genres {
                genres.insert(genre.clone());
            }
        }
        let mut genres_vec: Vec<String> = genres.into_iter().collect();
        genres_vec.sort();
        genres_vec
    }

    /// Get movies that haven't been scraped yet
    pub fn get_unscraped_movies(&self) -> Vec<&Movie> {
        self.movie_list.iter().filter(|m| !m.is_scraped()).collect()
    }

    /// Get movies that are marked as new
    pub fn get_new_movies(&self) -> Vec<&Movie> {
        self.movie_list.iter().filter(|m| m.play_count == 0 && m.last_played.is_none()).collect()
    }
}
