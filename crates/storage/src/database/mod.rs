//! SQLite metadata database (rusqlite) for fast startup + sorted lists.
//!
//! The design (TODO job 3):
//! - `movies(id, title, sort_title, year, release_date, nfo_path, media_path,
//!   scraped_at, json)`
//! - `tvshows(id, title, sort_title, year, air_date, show_dir, nfo_path,
//!   scraped_at, json)` — TV shows use an *air date* (Kodi `<aired>`), not a
//!   release date
//! - `episodes(id, show_id, season, episode, display_season, display_episode,
//!    title, media_path, nfo_path, json)`
//! - `media_files(id, path, kind, parent_id, json)`
//! - `movie_sets(id, name, sort_name, tmdb_id, plot, json)`
//!
//! `scraped_at` (RFC-3339) stamps when the metadata was last scraped so the
//! app can skip re-scraping items whose full data is already here.
//!
//! The full entity JSON is kept in the `json` BLOB so no field is ever lost,
//! while the columns power the fast, pre-sorted queries the UI needs.
//!
//! Sync: `sync_*` take the set of NFO/media paths that exist in the scanned
//! directories and delete every row whose paths are no longer present —
//! "delete entries that are no longer in the parsed directories".

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use tmm_core::media_file::MediaFile;
use tmm_core::movie::Movie;
use tmm_core::movie_set::MovieSet;
use tmm_core::tvshow::{Episode, TvShow};
use uuid::Uuid;

/// Current schema version (SQLite `user_version` pragma).
pub const SCHEMA_VERSION: u32 = 3;

#[derive(thiserror::Error, Debug)]
pub enum DatabaseError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, DatabaseError>;

/// Counts returned by the `sync_*` calls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncResult {
    /// Rows (re)written this run (existing rows updated count as upserts).
    pub upserted: usize,
    /// Rows deleted because their nfo/media path is no longer in the scan set.
    pub removed: usize,
}

/// A SQLite-backed metadata database.
pub struct Database {
    conn: Connection,
}

impl Database {
    /// Open (creating if needed) a database file at `path`, creating the
    /// schema on first use and applying versioned migrations afterwards.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::initialize(conn)
    }

    /// Open an in-memory database (for tests).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::initialize(conn)
    }

    fn initialize(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version == 0 {
            // Fresh database: create the base schema.
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(SCHEMA_V1)?;
            tx.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_movies_title ON movies(title);
                 CREATE INDEX IF NOT EXISTS idx_movies_year ON movies(year);
                 CREATE INDEX IF NOT EXISTS idx_tvshows_title ON tvshows(title);
                 CREATE INDEX IF NOT EXISTS idx_episodes_show ON episodes(show_id, season, episode);
                 CREATE INDEX IF NOT EXISTS idx_media_files_parent ON media_files(parent_id);
                 CREATE INDEX IF NOT EXISTS idx_movie_sets_name ON movie_sets(name);",
            )?;
            tx.commit()?;
            conn.pragma_update(None, "user_version", 1u32)?;
        }
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    /// Versioned migrations, applied in order. Each step bumps `user_version`.
    fn migrate(&self) -> Result<()> {
        let version: u32 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 2 {
            // v2: remember when an entity's metadata was last scraped so the
            // app can skip re-scraping items we already have full data for.
            let cols: Vec<String> = {
                let mut stmt = self
                    .conn
                    .prepare("PRAGMA table_info(movies)")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
                rows.filter_map(|r| r.ok()).collect()
            };
            if !cols.iter().any(|c| c == "scraped_at") {
                self.conn.execute("ALTER TABLE movies ADD COLUMN scraped_at TEXT", [])?;
            }
            let cols: Vec<String> = {
                let mut stmt = self
                    .conn
                    .prepare("PRAGMA table_info(tvshows)")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
                rows.filter_map(|r| r.ok()).collect()
            };
            if !cols.iter().any(|c| c == "scraped_at") {
                self.conn.execute("ALTER TABLE tvshows ADD COLUMN scraped_at TEXT", [])?;
            }
        }
        if version < 3 {
            // v3: TV shows use "air date" (Kodi `<aired>`), not a release
            // date. The column is populated from TvShow::release_date.
            let cols: Vec<String> = {
                let mut stmt = self
                    .conn
                    .prepare("PRAGMA table_info(tvshows)")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
                rows.filter_map(|r| r.ok()).collect()
            };
            if !cols.iter().any(|c| c == "air_date") {
                self.conn.execute("ALTER TABLE tvshows ADD COLUMN air_date TEXT", [])?;
            }
        }
        self.conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    }

    /// The schema version this database was created/migrated to.
    pub fn schema_version(&self) -> u32 {
        SCHEMA_VERSION
    }

    // ── Movies ────────────────────────────────────────────────────────────

    /// Insert or update a movie (keyed by uuid id).
    ///
    /// `scraped_at` is the RFC-3339 timestamp the metadata was last scraped
    /// (TMDB/…), or `None` to leave the existing value untouched.
    pub fn upsert_movie(&self, movie: &Movie) -> Result<()> {
        self.upsert_movie_scraped(movie, None)
    }

    /// [`upsert_movie`](Self::upsert_movie) with an explicit scraped
    /// timestamp.
    pub fn upsert_movie_scraped(
        &self,
        movie: &Movie,
        scraped_at: Option<&str>,
    ) -> Result<()> {
        let json = serde_json::to_vec(movie)?;
        self.conn.execute(
            "INSERT INTO movies (id, title, sort_title, year, release_date, nfo_path, media_path, json, scraped_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title, sort_title=excluded.sort_title,
               year=excluded.year, release_date=excluded.release_date,
               nfo_path=excluded.nfo_path, media_path=excluded.media_path,
               json=excluded.json,
               scraped_at=COALESCE(excluded.scraped_at, movies.scraped_at)",
            params![
                movie.id.to_string(),
                movie.title,
                movie.sort_title,
                movie.year,
                movie.release_date.map(|d| d.to_rfc3339()),
                movie.nfo_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                movie.file_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                json,
                scraped_at,
            ],
        )?;
        Ok(())
    }

    /// Delete a movie by id.
    pub fn delete_movie(&self, id: &Uuid) -> Result<()> {
        self.conn.execute("DELETE FROM movies WHERE id = ?1", params![id.to_string()])?;
        Ok(())
    }

    /// Load one movie from its JSON blob.
    pub fn load_movie(&self, id: &Uuid) -> Result<Option<Movie>> {
        let json: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT json FROM movies WHERE id = ?1", params![id.to_string()], |r| {
                r.get(0)
            })
            .optional()?;
        match json {
            Some(b) => Ok(Some(serde_json::from_slice(&b)?)),
            None => Ok(None),
        }
    }

    /// List movies sorted by title (fast path for the UI list).
    pub fn list_movies(&self) -> Result<Vec<Movie>> {
        self.list_movies_by(&MovieQuery::default())
    }

    /// List movies with optional filters, sorted by `sort_title` (fallback
    /// `title`), then `year`. The `scraped` filter is applied in Rust (the
    /// scraped state lives inside the JSON blob, where a SQL LIKE filter on
    /// it would be fragile).
    pub fn list_movies_by(&self, query: &MovieQuery) -> Result<Vec<Movie>> {
        let mut sql = String::from("SELECT json FROM movies WHERE 1=1");
        let mut args: Vec<String> = Vec::new();
        if let Some(title) = &query.title_contains {
            args.push(format!("%{title}%"));
            let n = args.len();
            sql.push_str(&format!(" AND (title LIKE ?{n} OR sort_title LIKE ?{n})"));
        }
        if let Some(year) = query.year {
            args.push(year.to_string());
            sql.push_str(&format!(" AND year = ?{}", args.len()));
        }
        sql.push_str(" ORDER BY sort_title COLLATE NOCASE, year");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
            r.get::<_, Vec<u8>>(0)
        })?;
        let mut out = Vec::new();
        for row in rows {
            let json = row?;
            let movie: Movie = serde_json::from_slice(&json)?;
            if let Some(only_scraped) = query.scraped {
                if movie.is_scraped() != only_scraped {
                    continue;
                }
            }
            out.push(movie);
        }
        Ok(out)
    }

    // ── TV shows ──────────────────────────────────────────────────────────

    /// Insert or update a TV show (keyed by uuid id).
    ///
    /// Leaves the existing `scraped_at` untouched; use
    /// [`upsert_tvshow_scraped`](Self::upsert_tvshow_scraped) right after a
    /// scrape to stamp it.
    pub fn upsert_tvshow(&self, show: &TvShow) -> Result<()> {
        self.upsert_tvshow_scraped(show, None)
    }

    /// [`upsert_tvshow`](Self::upsert_tvshow) with an explicit
    /// `scraped_at` timestamp (the RFC-3339 string the caller already has).
    pub fn upsert_tvshow_scraped(
        &self,
        show: &TvShow,
        scraped_at: Option<&str>,
    ) -> Result<()> {
        let json = serde_json::to_vec(show)?;
        let show_dir = show
            .nfo_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_string_lossy().into_owned());
        self.conn.execute(
            "INSERT INTO tvshows (id, title, sort_title, year, show_dir, nfo_path, json, scraped_at, air_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title, sort_title=excluded.sort_title,
               year=excluded.year, show_dir=excluded.show_dir,
               nfo_path=excluded.nfo_path, json=excluded.json,
               scraped_at=COALESCE(excluded.scraped_at, tvshows.scraped_at),
               air_date=excluded.air_date",
            params![
                show.id.to_string(),
                show.title,
                show.sort_title,
                show.year,
                show_dir,
                show.nfo_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                json,
                scraped_at,
                show.release_date.map(|d| d.to_rfc3339()),
            ],
        )?;
        // Replace the show's episode rows (they are children of the show).
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM episodes WHERE show_id = ?1", params![show.id.to_string()])?;
        for ep in &show.episodes {
            Self::insert_episode_raw(
                &tx,
                show.id,
                ep,
                // Episode paths are not stored on the core entity; the show
                // dir is the stable prefix the sync uses.
                show
                    .nfo_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|p| p.to_string_lossy().into_owned()),
                show.nfo_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn insert_episode_raw(
        conn: &Connection,
        show_id: Uuid,
        ep: &Episode,
        media_path: Option<String>,
        nfo_path: Option<String>,
    ) -> Result<()> {
        let json = serde_json::to_vec(ep)?;
        conn.execute(
            "INSERT INTO episodes (id, show_id, season, episode, display_season, display_episode, title, media_path, nfo_path, json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               season=excluded.season, episode=excluded.episode,
               display_season=excluded.display_season, display_episode=excluded.display_episode,
               title=excluded.title, media_path=excluded.media_path,
               nfo_path=excluded.nfo_path, json=excluded.json",
            params![
                ep_id(show_id, ep.season_number, ep.episode_number),
                show_id.to_string(),
                ep.season_number,
                ep.episode_number,
                ep.display_season,
                ep.display_episode,
                ep.title,
                media_path,
                nfo_path,
                json,
            ],
        )?;
        Ok(())
    }

    /// Delete a TV show and its episodes by id.
    pub fn delete_tvshow(&self, id: &Uuid) -> Result<()> {
        self.conn.execute(
            "DELETE FROM tvshows WHERE id = ?1",
            params![id.to_string()],
        )?;
        self.conn.execute("DELETE FROM episodes WHERE show_id = ?1", params![id.to_string()])?;
        Ok(())
    }

    /// Load one TV show (episodes from the `episodes` table win over the
    /// embedded copy when present).
    pub fn load_tvshow(&self, id: &Uuid) -> Result<Option<TvShow>> {
        let json: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT json FROM tvshows WHERE id = ?1", params![id.to_string()], |r| {
                r.get(0)
            })
            .optional()?;
        let mut show: TvShow = serde_json::from_slice(&json.ok_or(DatabaseError::Sqlite(
            rusqlite::Error::QueryReturnedNoRows,
        ))?)?;
        // Prefer the episodes table (kept in sync on upsert).
        let eps = self.list_episodes_by(id, None)?;
        if !eps.is_empty() {
            show.episodes = eps;
        }
        Ok(Some(show))
    }

    /// List TV shows sorted by title.
    pub fn list_tvshows(&self) -> Result<Vec<TvShow>> {
        let mut stmt = self.conn.prepare("SELECT json FROM tvshows ORDER BY sort_title COLLATE NOCASE, year")?;
        let rows = stmt.query_map([], |r| r.get::<_, Vec<u8>>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let json = row?;
            out.push(serde_json::from_slice(&json)?);
        }
        Ok(out)
    }

    // ── Episodes ──────────────────────────────────────────────────────────

    /// Load one episode by its deterministic id.
    pub fn load_episode(&self, show_id: Uuid, season: u32, episode: u32) -> Result<Option<Episode>> {
        let json: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT json FROM episodes WHERE id = ?1",
                params![ep_id(show_id, season, episode)],
                |r| r.get(0),
            )
            .optional()?;
        match json {
            Some(b) => Ok(Some(serde_json::from_slice(&b)?)),
            None => Ok(None),
        }
    }

    /// List the episodes of one show (optionally one season), sorted by
    /// season, episode — the sorted episode list the UI needs.
    pub fn list_episodes_by(&self, show_id: &Uuid, season: Option<u32>) -> Result<Vec<Episode>> {
        let mut stmt = self.conn.prepare(
            "SELECT json FROM episodes WHERE show_id = ?1 AND (?2 IS NULL OR season = ?2)
             ORDER BY season, episode",
        )?;
        let rows = stmt.query_map(params![show_id.to_string(), season], |r| {
            r.get::<_, Vec<u8>>(0)
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_slice(&row?)?);
        }
        Ok(out)
    }

    // ── Media files ───────────────────────────────────────────────────────

    /// Insert or update a media file. `parent_id` ties it to a movie or TV
    /// show when known; `kind` is the file type (VIDEO/POSTER/SUBTITLE/...).
    pub fn upsert_media_file(
        &self,
        file: &MediaFile,
        parent_id: Option<&Uuid>,
    ) -> Result<()> {
        let json = serde_json::to_vec(file)?;
        let path = if file.path.is_empty() {
            file.file_path.to_string_lossy().into_owned()
        } else {
            file.path.clone()
        };
        self.conn.execute(
            "INSERT INTO media_files (id, path, kind, parent_id, json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               path=excluded.path, kind=excluded.kind,
               parent_id=excluded.parent_id, json=excluded.json",
            params![
                file.id.to_string(),
                path,
                file.file_type,
                parent_id.map(|p| p.to_string()),
                json,
            ],
        )?;
        Ok(())
    }

    /// List all media files referenced by the given parent ids.
    pub fn list_media_files(&self, parent_ids: &[Uuid]) -> Result<Vec<MediaFile>> {
        if parent_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare("SELECT json FROM media_files WHERE parent_id = ?1")?;
        let mut out = Vec::new();
        for id in parent_ids {
            let rows = stmt.query_map(params![id.to_string()], |r| r.get::<_, Vec<u8>>(0))?;
            for row in rows {
                out.push(serde_json::from_slice(&row?)?);
            }
        }
        Ok(out)
    }

    // ── Movie sets ────────────────────────────────────────────────────────

    /// Insert or update a movie set.
    pub fn upsert_movie_set(&self, set: &MovieSet) -> Result<()> {
        let json = serde_json::to_vec(set)?;
        self.conn.execute(
            "INSERT INTO movie_sets (id, name, sort_name, tmdb_id, plot, json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, sort_name=excluded.sort_name,
               tmdb_id=excluded.tmdb_id, plot=excluded.plot, json=excluded.json",
            params![
                set.id.to_string(),
                set.name,
                set.sort_name,
                set.tmdb_id,
                set.plot,
                json,
            ],
        )?;
        Ok(())
    }

    /// List movie sets sorted by name.
    pub fn list_movie_sets(&self) -> Result<Vec<MovieSet>> {
        let mut stmt = self.conn.prepare("SELECT json FROM movie_sets ORDER BY name COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| r.get::<_, Vec<u8>>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_slice(&row?)?);
        }
        Ok(out)
    }

    // ── Sync ──────────────────────────────────────────────────────────────

    /// Reconcile the movie table with the scan results:
    /// upsert every `present` movie, then delete every row whose nfo/media
    /// path is not in `present_paths`. Returns (upserted, removed).
    pub fn sync_movies(&self, present: &[Movie], present_paths: &HashSet<String>) -> Result<SyncResult> {
        for m in present {
            self.upsert_movie(m)?;
        }
        let removed = self.delete_movies_not_in(present_paths)?;
        Ok(SyncResult {
            upserted: present.len(),
            removed,
        })
    }

    /// Reconcile the TV-show table (and its episodes):
    /// upsert every `present` show, then delete every show whose nfo/show dir
    /// is not in `present_paths` (episodes go with their show).
    pub fn sync_tvshows(&self, present: &[TvShow], present_paths: &HashSet<String>) -> Result<SyncResult> {
        for s in present {
            self.upsert_tvshow(s)?;
        }
        let removed = self.delete_tvshows_not_in(present_paths)?;
        Ok(SyncResult {
            upserted: present.len(),
            removed,
        })
    }

    fn delete_movies_not_in(&self, present_paths: &HashSet<String>) -> Result<usize> {
        let stale: Vec<(String, Option<String>, Option<String>)> = {
            let mut stmt = self.conn.prepare("SELECT id, nfo_path, media_path FROM movies")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let mut removed = 0usize;
        for (id, nfo_path, media_path) in stale {
            let present = nfo_path
                .as_deref()
                .map(|p| present_paths.contains(p))
                .unwrap_or(false)
                || media_path
                    .as_deref()
                    .map(|p| present_paths.contains(p))
                    .unwrap_or(false)
                // A row with no recorded paths is kept (sample/library entries
                // without NFO files) so we never delete unknown data.
                || (nfo_path.is_none() && media_path.is_none() && present_paths.is_empty());
            if !present {
                self.conn.execute("DELETE FROM movies WHERE id = ?1", params![id])?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn delete_tvshows_not_in(&self, present_paths: &HashSet<String>) -> Result<usize> {
        let stale: Vec<(String, Option<String>)> = {
            let mut stmt = self.conn.prepare("SELECT id, nfo_path FROM tvshows")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let mut removed = 0usize;
        for (id, nfo_path) in stale {
            let present = nfo_path
                .as_deref()
                .map(|p| present_paths.contains(p))
                .unwrap_or(false)
                || (nfo_path.is_none() && present_paths.is_empty());
            if !present {
                self.conn
                    .execute("DELETE FROM episodes WHERE show_id = ?1", params![id])?;
                self.conn.execute("DELETE FROM tvshows WHERE id = ?1", params![id])?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// True when the database has at least one movie or TV show row.
    pub fn has_content(&self) -> Result<bool> {
        let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM movies", [], |r| r.get(0))?;
        if n > 0 {
            return Ok(true);
        }
        let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM tvshows", [], |r| r.get(0))?;
        Ok(n > 0)
    }
}

/// Deterministic episode id: `show_id` + season/episode number.
fn ep_id(show_id: Uuid, season: u32, episode: u32) -> String {
    format!("{show_id}:s{season}e{episode}")
}

/// Query filters for [`Database::list_movies_by`].
#[derive(Debug, Clone, Default)]
pub struct MovieQuery {
    /// Case-insensitive substring match on title/sort_title.
    pub title_contains: Option<String>,
    /// Exact year match.
    pub year: Option<i32>,
    /// If `Some`, only rows whose scraped state matches are returned.
    pub scraped: Option<bool>,
}

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS movies (
    id           TEXT PRIMARY KEY,
    title        TEXT NOT NULL,
    sort_title   TEXT NOT NULL DEFAULT '',
    year         INTEGER,
    release_date TEXT,
    nfo_path     TEXT,
    media_path   TEXT,
    json         BLOB
);
CREATE TABLE IF NOT EXISTS tvshows (
    id       TEXT PRIMARY KEY,
    title    TEXT NOT NULL,
    sort_title TEXT NOT NULL DEFAULT '',
    year     INTEGER,
    show_dir TEXT,
    nfo_path TEXT,
    json     BLOB
);
CREATE TABLE IF NOT EXISTS episodes (
    id             TEXT PRIMARY KEY,
    show_id        TEXT NOT NULL,
    season         INTEGER NOT NULL,
    episode        INTEGER NOT NULL,
    display_season INTEGER,
    display_episode INTEGER,
    title          TEXT NOT NULL DEFAULT '',
    media_path     TEXT,
    nfo_path       TEXT,
    json           BLOB
);
CREATE TABLE IF NOT EXISTS media_files (
    id        TEXT PRIMARY KEY,
    path      TEXT NOT NULL,
    kind      TEXT,
    parent_id TEXT,
    json      BLOB
);
CREATE TABLE IF NOT EXISTS movie_sets (
    id       TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    sort_name TEXT NOT NULL DEFAULT '',
    tmdb_id  INTEGER,
    plot     TEXT,
    json     BLOB
);
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tmm_core::tvshow::Season;

    fn sample_movie(title: &str, year: i32, nfo: Option<&str>) -> Movie {
        let mut m = Movie::new();
        m.title = title.to_string();
        m.sort_title = title.to_string();
        m.year = Some(year);
        m.nfo_path = nfo.map(PathBuf::from);
        m
    }

    #[test]
    fn upsert_and_load_movie() {
        let db = Database::in_memory().unwrap();
        let m = sample_movie("Inception", 2010, Some("/media/Inception.nfo"));
        db.upsert_movie(&m).unwrap();

        let loaded = db.load_movie(&m.id).unwrap().unwrap();
        assert_eq!(loaded.title, "Inception");
        assert_eq!(loaded.year, Some(2010));

        // Upsert updates in place (no duplicate).
        let mut m2 = m.clone();
        m2.title = "Inception (2010)".into();
        db.upsert_movie(&m2).unwrap();
        assert_eq!(db.list_movies().unwrap().len(), 1);
        assert_eq!(db.list_movies().unwrap()[0].title, "Inception (2010)");
    }

    #[test]
    fn movies_sorted_by_title() {
        let db = Database::in_memory().unwrap();
        db.upsert_movie(&sample_movie("Zulu", 2013, None)).unwrap();
        db.upsert_movie(&sample_movie("Alpha", 2018, None)).unwrap();
        db.upsert_movie(&sample_movie("beta", 2000, None)).unwrap();
        let titles: Vec<String> = db
            .list_movies()
            .unwrap()
            .into_iter()
            .map(|m| m.title)
            .collect();
        assert_eq!(
            titles,
            vec!["Alpha".to_string(), "beta".to_string(), "Zulu".to_string()]
        );
    }

    #[test]
    fn movie_query_filters() {
        let db = Database::in_memory().unwrap();
        db.upsert_movie(&sample_movie("Star Trek", 2009, None)).unwrap();
        db.upsert_movie(&sample_movie("Star Wars", 1977, None)).unwrap();
        db.upsert_movie(&sample_movie("Batman", 1989, None)).unwrap();

        let q = MovieQuery {
            title_contains: Some("star".into()),
            ..Default::default()
        };
        let r = db.list_movies_by(&q).unwrap();
        assert_eq!(r.len(), 2);

        let q = MovieQuery {
            year: Some(1977),
            ..Default::default()
        };
        let r = db.list_movies_by(&q).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].title, "Star Wars");
    }

    #[test]
    fn tvshow_with_episodes() {
        let db = Database::in_memory().unwrap();
        let mut show = TvShow::new();
        show.title = "Futurama".into();
        show.sort_title = "Futurama".into();
        show.year = Some(1999);
        show.nfo_path = Some("/tv/Futurama/tvshow.nfo".into());
        let mut ep = Episode::default();
        ep.season_number = 1;
        ep.episode_number = 1;
        ep.title = "Space Pilot 3000".into();
        ep.display_season = Some(1);
        ep.display_episode = Some(1);
        show.episodes.push(ep);
        show.seasons.push(Season::new(1));

        db.upsert_tvshow(&show).unwrap();

        let loaded = db.load_tvshow(&show.id).unwrap().unwrap();
        assert_eq!(loaded.title, "Futurama");
        assert_eq!(loaded.episodes.len(), 1);
        assert_eq!(loaded.episodes[0].title, "Space Pilot 3000");

        let eps = db
            .list_episodes_by(&show.id, Some(1))
            .unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].season_number, 1);
        assert_eq!(eps[0].episode_number, 1);
    }

    #[test]
    fn episodes_sorted_by_season_episode() {
        let db = Database::in_memory().unwrap();
        let mut show = TvShow::new();
        show.title = "S".into();
        show.nfo_path = Some("/tv/S/tvshow.nfo".into());
        for (s, e) in [(1u32, 2), (1, 10), (2, 1)] {
            let mut ep = Episode::default();
            ep.season_number = s;
            ep.episode_number = e;
            ep.title = format!("S{s}E{e}");
            show.episodes.push(ep);
        }
        db.upsert_tvshow(&show).unwrap();
        let eps = db.list_episodes_by(&show.id, None).unwrap();
        let got: Vec<(u32, u32)> = eps.iter().map(|e| (e.season_number, e.episode_number)).collect();
        assert_eq!(got, vec![(1, 2), (1, 10), (2, 1)]);
    }

    #[test]
    fn media_file_upsert_and_list() {
        let db = Database::in_memory().unwrap();
        let m = sample_movie("M", 2020, Some("/m.nfo"));
        let mut f = MediaFile::new(PathBuf::from("/media/M.mkv"));
        f.file_type = "VIDEO".into();
        db.upsert_media_file(&f, Some(&m.id)).unwrap();
        let files = db.list_media_files(&[m.id]).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_type, "VIDEO");
    }

    #[test]
    fn movie_set_roundtrip() {
        let db = Database::in_memory().unwrap();
        let set = MovieSet::with_name("Star Wars");
        db.upsert_movie_set(&set).unwrap();
        let sets = db.list_movie_sets().unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].name, "Star Wars");
    }

    #[test]
    fn sync_movies_removes_stale() {
        let db = Database::in_memory().unwrap();
        let keep = sample_movie("Keep", 2020, Some("/keep.nfo"));
        let drop = sample_movie("Drop", 2010, Some("/drop.nfo"));
        db.upsert_movie(&keep).unwrap();
        db.upsert_movie(&drop).unwrap();
        assert_eq!(db.list_movies().unwrap().len(), 2);

        // Rescan only finds /keep.nfo → /drop.nfo must disappear.
        let present = vec![keep.clone()];
        let paths: HashSet<String> = ["/keep.nfo".to_string()].into_iter().collect();
        let r = db.sync_movies(&present, &paths).unwrap();
        assert_eq!(r.upserted, 1);
        assert_eq!(r.removed, 1);
        let movies = db.list_movies().unwrap();
        assert_eq!(movies.len(), 1);
        assert_eq!(movies[0].title, "Keep");
    }

    #[test]
    fn sync_tvshows_removes_stale_and_episodes() {
        let db = Database::in_memory().unwrap();
        let mut keep = TvShow::new();
        keep.title = "Keep".into();
        keep.nfo_path = Some("/tv/Keep/tvshow.nfo".into());
        let mut drop = TvShow::new();
        drop.title = "Drop".into();
        drop.nfo_path = Some("/tv/Drop/tvshow.nfo".into());
        let mut ep = Episode::default();
        ep.title = "E1".into();
        drop.episodes.push(ep);
        db.upsert_tvshow(&keep).unwrap();
        db.upsert_tvshow(&drop).unwrap();
        assert_eq!(db.list_tvshows().unwrap().len(), 2);

        let paths: HashSet<String> = ["/tv/Keep/tvshow.nfo".to_string()].into_iter().collect();
        let r = db.sync_tvshows(&[keep], &paths).unwrap();
        assert_eq!(r.removed, 1);
        assert_eq!(db.list_tvshows().unwrap().len(), 1);
        // The dropped show's episodes are gone with it.
        let remaining = db.list_tvshows().unwrap();
        assert_eq!(db.list_episodes_by(&remaining[0].id, None).unwrap().len(), 0);
    }

    #[test]
    fn has_content_reflects_rows() {
        let db = Database::in_memory().unwrap();
        assert!(!db.has_content().unwrap());
        db.upsert_movie(&sample_movie("M", 2020, None)).unwrap();
        assert!(db.has_content().unwrap());
    }

    #[test]
    fn v1_database_migrates_to_v2() {
        // Build a v1 database: base schema + user_version=1, no scraped_at.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA_V1).unwrap();
        conn.pragma_update(None, "user_version", 1u32).unwrap();
        conn.execute(
            "INSERT INTO movies (id, title, sort_title, year, json) VALUES ('a','Old','Old',2000, x'00')",
            [],
        )
        .unwrap();
        drop(conn);

        // A v2 Database on a file: create it, migrate, and reopen.
        let dir = std::env::temp_dir().join("tmm_storage_test_v1");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v1.sqlite");
        let _ = std::fs::remove_file(&path);
        // Write the v1 file.
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(SCHEMA_V1).unwrap();
            c.pragma_update(None, "user_version", 1u32).unwrap();
            c.execute(
                "INSERT INTO movies (id, title, sort_title, year, json) VALUES ('a','Old','Old',2000, x'00')",
                [],
            )
            .unwrap();
        }
        // Open with Database → migration runs.
        let db = Database::open(&path).unwrap();
        let cols: Vec<String> = {
            let mut stmt = db.conn.prepare("PRAGMA table_info(movies)").unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, String>(1)).unwrap();
            rows.filter_map(|r| r.ok()).collect()
        };
        assert!(
            cols.iter().any(|c| c == "scraped_at"),
            "scraped_at missing after migration: {cols:?}"
        );
        // Pre-existing row survives the migration (its json blob is intact).
        let json: Vec<u8> = db
            .conn
            .query_row("SELECT json FROM movies WHERE id='a'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(json, vec![0u8]);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(&path.with_extension("sqlite-shm"));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn scraped_at_roundtrips_and_persists() {
        let db = Database::in_memory().unwrap();
        let m = sample_movie("Scraped", 2022, Some("/sc.nfo"));
        db.upsert_movie_scraped(&m, Some("2026-01-02T03:04:05Z"))
            .unwrap();
        let ts: String = db
            .conn
            .query_row(
                "SELECT scraped_at FROM movies WHERE id=?1",
                params![m.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ts, "2026-01-02T03:04:05Z");
        // A plain upsert must NOT wipe the scraped timestamp.
        db.upsert_movie(&m).unwrap();
        let ts: String = db
            .conn
            .query_row(
                "SELECT scraped_at FROM movies WHERE id=?1",
                params![m.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ts, "2026-01-02T03:04:05Z");
    }

    /// A movie with *every* field populated must round-trip through the DB
    /// with not a single value changed (the JSON blob preserves all of it).
    #[test]
    fn fully_populated_movie_roundtrips_losslessly() {
        let db = Database::in_memory().unwrap();
        let mut m = Movie::new();
        m.title = "Full Movie".into();
        m.sort_title = "Full Movie".into();
        m.original_title = Some("Original".into());
        m.year = Some(2011);
        m.release_date = Some(chrono::DateTime::parse_from_rfc3339("2011-09-21T00:00:00Z").unwrap().with_timezone(&chrono::Utc));
        m.runtime = Some(140);
        m.outline = Some("outline".into());
        m.plot = Some("plot".into());
        m.tagline = Some("tagline".into());
        m.critic_rating = Some("Certified Fresh".into());
        m.genres = vec!["Drama".into(), "Thriller".into()];
        m.countries = vec!["US".into()];
        m.tags = vec!["neo-noir".into()];
        m.actors.push(tmm_core::movie::Person::with_role("A. Actor", "Role"));
        m.directors.push(tmm_core::movie::Person::new("D. Director"));
        m.studio = Some("Studio".into());
        m.mpaa = Some("PG-13".into());
        m.edition = Some("Extended".into());
        m.language = Some("en".into());
        m.set = Some("Franchise".into());
        m.set_tmdb_id = Some(42);
        m.ratings.push(tmm_core::movie::Rating::new("IMDb", 8.8));
        m.trailers.push(tmm_core::movie::Trailer { url: "https://youtu.be/x".into(), ..Default::default() });
        m.top250 = 7;
        m.english_title = Some("Full Movie EN".into());
        m.note = Some("note".into());
        m.locked = true;
        m.showlinks = vec!["Link".into()];
        m.source = Some("BluRay".into());
        m.original_filename = Some("movie.mkv".into());
        m.crew.push(tmm_core::movie::Person { name: "C. Crew".into(), person_type: tmm_core::movie::PersonType::Crew, ..Default::default() });
        m.artwork.push(tmm_core::movie::Artwork { kind: tmm_core::movie::ArtworkKind::Poster, url: "https://img/p.jpg".into() });
        m.watched = true;
        m.play_count = 3;
        m.file_path = Some(PathBuf::from("/media/Full Movie.mkv"));
        m.poster_path = Some(PathBuf::from("/media/Full Movie/poster.jpg"));
        m.fanart_path = Some(PathBuf::from("/media/Full Movie/fanart.jpg"));
        m.nfo_path = Some(PathBuf::from("/media/Full Movie.nfo"));
        m.ids.imdb_id = Some("tt1375666".into());
        m.ids.tmdb_id = Some(49624);
        m.ids.tvdb_id = Some(99);
        m.ids.extra.insert("trakt".into(), "123".into());
        let before = serde_json::to_value(&m).unwrap();

        db.upsert_movie(&m).unwrap();
        let after = db.load_movie(&m.id).unwrap().unwrap();
        assert_eq!(serde_json::to_value(&after).unwrap(), before, "field lost in round trip");

        // And it's queryable by the overview columns (title, year, release_date).
        let q = MovieQuery { title_contains: Some("Full".into()), ..Default::default() };
        let list = db.list_movies_by(&q).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].ids.imdb_id.as_deref(), Some("tt1375666"));
    }

    /// Same lossless guarantee for a fully-populated TV show (incl. episodes).
    #[test]
    fn fully_populated_tvshow_roundtrips_losslessly() {
        let db = Database::in_memory().unwrap();
        let mut s = TvShow::new();
        s.title = "Full Show".into();
        s.sort_title = "Full Show".into();
        s.year = Some(1999);
        s.release_date = Some(chrono::DateTime::parse_from_rfc3339("1999-03-28T00:00:00Z").unwrap().with_timezone(&chrono::Utc));
        s.genres = vec!["Sci-Fi".into()];
        s.actors.push(tmm_core::movie::Person::new("Actor"));
        s.plot = Some("show plot".into());
        s.ids.tmdb_id = Some(1563);
        s.ids.imdb_id = Some("tt0149460".into());
        s.episode_group = Some("aired".into());
        let mut ep = Episode::default();
        ep.season_number = 1;
        ep.episode_number = 5;
        ep.title = "E5".into();
        ep.plot = Some("ep plot".into());
        ep.ratings.push(tmm_core::movie::Rating::new("NFO", 8.5));
        ep.ids.tvdb_id = Some(3221);
        s.episodes.push(ep);
        s.seasons.push(Season::new(1));
        let before = serde_json::to_value(&s).unwrap();

        db.upsert_tvshow(&s).unwrap();
        let after = db.load_tvshow(&s.id).unwrap().unwrap();
        assert_eq!(serde_json::to_value(&after).unwrap(), before, "field lost in round trip");

        // Episodes are individually addressable + lossless.
        let e = db.load_episode(s.id, 1, 5).unwrap().unwrap();
        assert_eq!(e.ids.tvdb_id, Some(3221));
        assert_eq!(e.plot.as_deref(), Some("ep plot"));
    }

    /// The tvshows table must store the air date (not a release date).
    #[test]
    fn tvshow_air_date_stored() {
        let db = Database::in_memory().unwrap();
        let mut s = TvShow::new();
        s.title = "Air".into();
        s.release_date = Some(chrono::DateTime::parse_from_rfc3339("2004-01-04T00:00:00Z").unwrap().with_timezone(&chrono::Utc));
        db.upsert_tvshow(&s).unwrap();
        let air: Option<String> = db
            .conn
            .query_row("SELECT air_date FROM tvshows WHERE id=?1", params![s.id.to_string()], |r| r.get(0))
            .unwrap();
        assert_eq!(air.as_deref(), Some("2004-01-04T00:00:00+00:00"));
        // …and the column set is what we expect.
        let cols: Vec<String> = {
            let mut stmt = db.conn.prepare("PRAGMA table_info(tvshows)").unwrap();
            stmt.query_map([], |r| r.get::<_, String>(1)).unwrap().filter_map(|r| r.ok()).collect()
        };
        assert!(cols.iter().any(|c| c == "air_date"));
        assert!(!cols.iter().any(|c| c == "release_date"));
    }

    /// Full lifecycle on a *file* database: fill on "startup", reload on
    /// "restart" (fast path, no re-scan), then a "refresh" that drops one
    /// movie and picks up a new one.
    #[test]
    fn file_db_startup_refresh_delete_cycle() {
        let dir = std::env::temp_dir().join("tmm_storage_test_cycle");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cycle.sqlite");
        let _ = std::fs::remove_file(&path);

        let a = sample_movie("Alpha", 2020, Some("/lib/Alpha.nfo"));
        let b = sample_movie("Bravo", 2015, Some("/lib/Bravo.nfo"));

        // Startup: scan finds A + B, fill the DB.
        {
            let db = Database::open(&path).unwrap();
            let paths: HashSet<String> = ["/lib/Alpha.nfo", "/lib/Bravo.nfo"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let r = db.sync_movies(&[a.clone(), b.clone()], &paths).unwrap();
            assert_eq!(r.upserted, 2);
            assert_eq!(r.removed, 0);
        }

        // Restart: fast path — load from DB (no re-parse).
        {
            let db = Database::open(&path).unwrap();
            assert!(db.has_content().unwrap());
            let titles: Vec<String> =
                db.list_movies().unwrap().into_iter().map(|m| m.title).collect();
            assert_eq!(titles, vec!["Alpha".to_string(), "Bravo".to_string()]);
        }

        // Refresh: Bravo is gone, Charlie appeared.
        {
            let db = Database::open(&path).unwrap();
            let c = sample_movie("Charlie", 2021, Some("/lib/Charlie.nfo"));
            let paths: HashSet<String> = ["/lib/Alpha.nfo", "/lib/Charlie.nfo"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let r = db.sync_movies(&[a.clone(), c], &paths).unwrap();
            assert_eq!(r.removed, 1, "stale Bravo not removed");
            let titles: Vec<String> =
                db.list_movies().unwrap().into_iter().map(|m| m.title).collect();
            assert_eq!(titles, vec!["Alpha".to_string(), "Charlie".to_string()]);
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(&path.with_extension("sqlite-shm"));
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn file_db_roundtrip() {
        let dir = std::env::temp_dir().join("tmm_storage_test_db");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.sqlite");
        let _ = std::fs::remove_file(&path);
        let db = Database::open(&path).unwrap();
        db.upsert_movie(&sample_movie("Persist", 2021, Some("/p.nfo"))).unwrap();
        drop(db);

        // Reopen → data is there.
        let db2 = Database::open(&path).unwrap();
        assert!(db2.has_content().unwrap());
        assert_eq!(db2.list_movies().unwrap()[0].title, "Persist");
        drop(db2);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(&path.with_extension("sqlite-shm"));
        let _ = std::fs::remove_dir(&dir);
    }
}
