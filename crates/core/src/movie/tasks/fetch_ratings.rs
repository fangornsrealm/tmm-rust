//! Movie fetch ratings task.
//!
//! The network half (calling Trakt/TMDB/OMDb) lives in the scraper crate,
//! which `core` must not depend on (circular). This task therefore owns the
//! **pure** half: given the ratings a provider resolved for a movie, fold
//! them onto the movie's existing list — replacing a rating from the same
//! source rather than duplicating it, and never clobbering the user's own
//! rating — mirroring the Java `MovieFetchRatingsTask` / `setRating`.

use crate::movie::{Movie, Rating};

/// Task to fold provider-resolved ratings onto a set of movies.
pub struct MovieFetchRatingsTask {
    movies: Vec<Movie>,
    /// The ratings each provider produced (resolved by the scraper), keyed
    /// implicitly by position: `ratings[i]` belongs to `movies[i]`.
    resolved: Vec<Vec<Rating>>,
}

impl MovieFetchRatingsTask {
    pub fn new(movies: Vec<Movie>, resolved: Vec<Vec<Rating>>) -> Self {
        Self { movies, resolved }
    }

    /// Apply the resolved ratings and return the updated movies.
    pub fn execute(&self) -> Vec<Movie> {
        self.movies
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut m = m.clone();
                if let Some(r) = self.resolved.get(i) {
                    apply_ratings(&mut m, r);
                }
                m
            })
            .collect()
    }
}

/// Merge `incoming` provider ratings into `movie.ratings`.
///
/// * A rating for a `source` that already exists is **replaced** in place.
/// * The user's own rating (source "user", case-insensitive) is never
///   touched, even if a provider reports the same source key.
/// * Order of pre-existing ratings is preserved; new ones are appended.
pub fn apply_ratings(movie: &mut Movie, incoming: &[Rating]) {
    let user_source = |r: &Rating| -> bool {
        r.source.eq_ignore_ascii_case("user") || r.user
    };
    for inc in incoming {
        if inc.value <= 0.0 && inc.votes.is_none() {
            continue;
        }
        if let Some(existing) = movie
            .ratings
            .iter_mut()
            .find(|r| r.source.eq_ignore_ascii_case(&inc.source))
        {
            if user_source(existing) {
                continue;
            }
            *existing = inc.clone();
        } else {
            let mut r = inc.clone();
            if user_source(&r) {
                r.user = true;
            }
            movie.ratings.push(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rating(source: &str, value: f32, votes: Option<u32>, user: bool) -> Rating {
        Rating {
            source: source.to_string(),
            value,
            votes,
            user,
            max_value: 10,
        }
    }

    #[test]
    fn folds_resolved_ratings_onto_movies() {
        let mut movie = Movie::new();
        movie.ratings.push(rating("imdb", 8.0, Some(100), false));
        let mut other = Movie::new();

        let task = MovieFetchRatingsTask::new(
            vec![movie.clone(), other],
            vec![vec![rating("trakt", 8.2, Some(500), false)], vec![rating("tmdb", 7.9, None, false)]],
        );
        let out = task.execute();
        assert_eq!(out[0].ratings.len(), 2);
        assert_eq!(out[0].ratings.iter().find(|r| r.source == "trakt").unwrap().value, 8.2);
        assert_eq!(out[1].ratings.len(), 1);
    }

    #[test]
    fn replaces_same_source_instead_of_duplicating() {
        let mut movie = Movie::new();
        movie.ratings.push(rating("imdb", 7.0, Some(10), false));
        apply_ratings(&mut movie, &[rating("imdb", 8.4, Some(900), false)]);
        assert_eq!(movie.ratings.len(), 1);
        assert_eq!(movie.ratings[0].value, 8.4);
    }

    #[test]
    fn never_overwrites_user_rating() {
        let mut movie = Movie::new();
        movie.ratings.push(rating("imdb", 9.9, None, true));
        apply_ratings(&mut movie, &[rating("imdb", 6.0, Some(5), false)]);
        assert_eq!(movie.ratings.len(), 1);
        assert_eq!(movie.ratings[0].value, 9.9);
        assert!(movie.ratings[0].user);
    }

    #[test]
    fn empty_ratings_are_skipped() {
        let mut movie = Movie::new();
        apply_ratings(&mut movie, &[rating("imdb", 0.0, None, false)]);
        assert!(movie.ratings.is_empty());
    }
}
