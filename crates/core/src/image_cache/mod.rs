//! Image cache for managing scaled and cached images.
//!
//! Cache layout: `<cache_dir>/<md5[0]>/<md5>-<size>.<ext>` where `<md5>` is
//! the MD5 of the source file's full path. The deterministic MD5 makes cache
//! lookups stable across runs (the previous `DefaultHasher`-based key was
//! randomized per process and never hit).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use md5::{Digest, Md5};

use crate::entities::MediaFile;

/// Target scale for cached images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheSize {
    /// Small thumbnails (long side ~250 px).
    Small,
    /// Larger previews (long side ~500 px).
    Big,
    /// Original, unscaled image.
    Original,
}

impl CacheSize {
    /// The maximum long-side dimension in pixels, or `None` for no scaling.
    pub fn target_long_side(self) -> Option<u32> {
        match self {
            CacheSize::Small => Some(250),
            CacheSize::Big => Some(500),
            CacheSize::Original => None,
        }
    }

    /// Cache filename suffix for this size.
    pub fn file_suffix(self) -> &'static str {
        match self {
            CacheSize::Small => "small",
            CacheSize::Big => "big",
            CacheSize::Original => "original",
        }
    }
}

impl Default for CacheSize {
    fn default() -> Self {
        CacheSize::Small
    }
}

/// Output quality when re-encoding cached JPEGs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CacheType {
    Balanced,
    Quality,
    UltraQuality,
}

impl CacheType {
    /// JPEG output quality (0-100).
    pub fn jpeg_quality(self) -> u8 {
        match self {
            CacheType::Balanced => 80,
            CacheType::Quality => 92,
            CacheType::UltraQuality => 100,
        }
    }
}

impl Default for CacheType {
    fn default() -> Self {
        CacheType::Balanced
    }
}

/// Image cache for managing scaled and cached images.
#[derive(Debug, Clone)]
pub struct ImageCache {
    #[allow(dead_code)] // held to own/record the cache dir location
    cache_dir: PathBuf,
}

impl ImageCache {
    /// Initialize the image cache directory (and its MD5 buckets).
    pub fn init() -> Result<()> {
        let cache_dir = Self::get_cache_dir();
        if !cache_dir.exists() {
            fs::create_dir_all(&cache_dir)?;
        }
        Ok(())
    }

    /// Get the cache directory path.
    ///
    /// Honors `TMM_IMAGE_CACHE` for testing/custom locations, otherwise
    /// `~/.cache/tmm/image`.
    pub fn get_cache_dir() -> PathBuf {
        if let Ok(custom) = std::env::var("TMM_IMAGE_CACHE") {
            return PathBuf::from(custom);
        }
        std::env::var("HOME")
            .map(|home| PathBuf::from(home).join(".cache").join("tmm").join("image"))
            .unwrap_or_else(|_| PathBuf::from("/tmp/tmm-image-cache"))
    }

    /// Get the MD5 hash of a string (lowercase hex, 32 chars).
    pub fn get_md5(input: &str) -> String {
        let mut hasher = Md5::new();
        hasher.update(input.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// MD5 with the one-level subfolder prefix: `<first>/<md5>`.
    pub fn get_md5_with_subfolder(input: &str) -> String {
        let md5 = Self::get_md5(input);
        let first = md5.chars().next().unwrap_or('0');
        format!("{}/{}", first, md5)
    }

    /// Extension of a media file's filename (defaults to "jpg").
    fn mf_ext(mf: &MediaFile) -> String {
        Path::new(&mf.filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_string()
    }

    /// Full source path for a media file.
    pub fn source_path(mf: &MediaFile) -> PathBuf {
        let dir = Path::new(&mf.path);
        if mf.filename.is_empty() {
            dir.to_path_buf()
        } else {
            dir.join(&mf.filename)
        }
    }

    /// Absolute path of the cached file for a media file at a given size.
    pub fn get_absolute_path(mf: &MediaFile, size: CacheSize) -> PathBuf {
        let src = Self::source_path(mf);
        Self::cache_path_for(&src.to_string_lossy(), &Self::mf_ext(mf), size)
    }

    /// Cache path derived from a source path string.
    pub fn cache_path_for(source: &str, ext: &str, size: CacheSize) -> PathBuf {
        let sub = Self::get_md5_with_subfolder(source);
        let first = sub.chars().next().unwrap_or('0').to_string();
        let hash = sub.split_once('/').map(|(_, h)| h).unwrap_or(sub.as_str()).to_string();
        let dir = Self::get_cache_dir().join(first);
        dir.join(format!("{}-{}.{}", hash, size.file_suffix(), ext))
    }

    /// Cache an image file: returns the cached path, creating it if needed.
    ///
    /// The image is decoded, downscaled (long side) to fit `size`, and
    /// re-encoded: JPEG quality follows `CacheType`, other formats stay
    /// lossless (PNG/GIF/WebP).
    pub fn cache_image(mf: &MediaFile, size: CacheSize) -> Result<PathBuf> {
        let ext = Self::mf_ext(mf);
        Self::cache_file_with_quality(&Self::source_path(mf), &ext, size, CacheType::default())
    }

    /// Cache an image from an explicit source path.
    pub fn cache_file(source: &Path, ext: &str, size: CacheSize) -> Result<PathBuf> {
        Self::cache_file_with_quality(source, ext, size, CacheType::default())
    }

    /// Cache with explicit output quality.
    pub fn cache_file_with_quality(source: &Path, ext: &str, size: CacheSize, quality: CacheType) -> Result<PathBuf> {
        let source = source.to_path_buf();
        let source_str = source.to_string_lossy().into_owned();
        let cache_path = Self::cache_path_for(&source_str, ext, size);
        if cache_path.is_file() {
            return Ok(cache_path);
        }
        if !source.is_file() {
            return Err(anyhow::anyhow!("source image not found: {}", source.display()));
        }
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent)?;
        }
        Self::write_scaled(&source, &cache_path, size, quality)?;
        Ok(cache_path)
    }

    /// Decode, downscale to fit the target long side, and encode.
    fn write_scaled(source: &Path, dest: &Path, size: CacheSize, quality: CacheType) -> Result<()> {
        let img = image::open(source)?;
        let img = match size.target_long_side() {
            Some(max_side) if (img.width().max(img.height()) as u64) > max_side as u64 => {
                img.resize(max_side, max_side, image::imageops::FilterType::Lanczos3)
            }
            _ => img,
        };
        match dest.extension().and_then(|e| e.to_str()) {
            Some("jpg") | Some("jpeg") => {
                let mut buf: Vec<u8> = Vec::new();
                let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_quality());
                img.write_with_encoder(encoder)?;
                fs::write(dest, buf)?;
            }
            _ => img.save(dest)?,
        }
        Ok(())
    }

    /// Get the cached file for a source path string, if present.
    pub fn get_cached_file(source: &str, ext: &str, size: CacheSize) -> Option<PathBuf> {
        let p = Self::cache_path_for(source, ext, size);
        p.is_file().then_some(p)
    }

    /// Get the cached file for a media file, if present.
    pub fn get_cached_file_for_media(mf: &MediaFile, size: CacheSize) -> Option<PathBuf> {
        let p = Self::get_absolute_path(mf, size);
        p.is_file().then_some(p)
    }

    /// Check if an image is cached.
    pub fn is_image_cached(mf: &MediaFile, size: CacheSize) -> bool {
        Self::get_absolute_path(mf, size).is_file()
    }

    /// Check if an explicit source is cached.
    pub fn is_source_cached(source: &str, ext: &str, size: CacheSize) -> bool {
        Self::cache_path_for(source, ext, size).is_file()
    }

    /// Invalidate (delete) the cached image for a media file.
    pub fn invalidate_cached_image(mf: &MediaFile, size: CacheSize) {
        let p = Self::get_absolute_path(mf, size);
        fs::remove_file(p).ok();
    }

    /// Invalidate the cache entry for an explicit source path.
    pub fn invalidate_source(source: &str, ext: &str, size: CacheSize) {
        fs::remove_file(Self::cache_path_for(source, ext, size)).ok();
    }

    /// Cache an image from a path on a background thread.
    pub fn cache_image_silently(source: &Path, size: CacheSize) {
        let source = source.to_path_buf();
        std::thread::spawn(move || {
            let _ = Self::cache_file(&source, "jpg", size);
        });
    }

    /// Clear cached images for a collection of media files.
    pub fn clear_image_cache_for_media_files(mf: &[MediaFile]) {
        for m in mf {
            for size in [CacheSize::Small, CacheSize::Big, CacheSize::Original] {
                Self::invalidate_cached_image(m, size);
            }
        }
    }

    /// Clear the entire image cache.
    pub fn clear_image_cache() -> Result<()> {
        let cache_dir = Self::get_cache_dir();
        if cache_dir.exists() {
            fs::remove_dir_all(&cache_dir)?;
        }
        Self::init()
    }

    /// Remove cache entries whose mtime is older than `max_age_days`.
    pub fn cleanup_image_cache(max_age_days: u64) -> Result<usize> {
        let cache_dir = Self::get_cache_dir();
        let mut removed = 0usize;
        if !cache_dir.exists() {
            return Ok(0);
        }
        let now = std::time::SystemTime::now();
        let max_age = std::time::Duration::from_secs(max_age_days * 24 * 3600);
        let mut stack = vec![cache_dir.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let old = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| now.duration_since(t).ok())
                    .map(|age| age > max_age)
                    .unwrap_or(false);
                if old && fs::remove_file(&path).is_ok() {
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }
}

impl Default for ImageCache {
    fn default() -> Self {
        Self {
            cache_dir: Self::get_cache_dir(),
        }
    }
}

/// Decode an image file at `path` into raw RGBA pixels.
///
/// Returns `(width, height, rgba_bytes)`, or `None` if the file cannot be read
/// or decoded. Used by the UI to render real poster/fanart/banner artwork.
pub fn decode_image_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let rgba = img.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.as_raw().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn tmp_mf(dir: &Path, name: &str) -> MediaFile {
        let mut mf = MediaFile::new();
        mf.path = dir.to_string_lossy().into_owned();
        mf.filename = name.to_string();
        mf
    }

    fn write_png(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let p = dir.join(name);
        let img = RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 100, 255]));
        img.save(&p).unwrap();
        p
    }

    /// Tests that mutate the process-global `TMM_IMAGE_CACHE` env var must run
    /// one at a time, so they share this lock (holding the guard for the whole
    /// test serializes them against each other).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        // A poisoned lock from an earlier panic still lets the test proceed.
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn md5_is_deterministic_and_32_hex_chars() {
        let h1 = ImageCache::get_md5("/movies/matrix/poster.jpg");
        let h2 = ImageCache::get_md5("/movies/matrix/poster.jpg");
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 32);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit()));
        // Known MD5 of the empty string.
        assert_eq!(ImageCache::get_md5(""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn cache_path_layout_uses_subfolder() {
        let mf = tmp_mf(Path::new("/media"), "poster.jpg");
        let p = ImageCache::get_absolute_path(&mf, CacheSize::Small);
        let s = p.to_string_lossy().into_owned();
        let md5 = ImageCache::get_md5("/media/poster.jpg");
        assert!(s.contains(&format!("/{}/", &md5[..1])), "path: {}", s);
        assert!(s.contains(&md5));
        assert!(s.ends_with("-small.jpg"));
    }

    #[test]
    fn cache_and_lookup_roundtrip() {
        let _env = lock_env();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("TMM_IMAGE_CACHE", dir.path().join("cache"));
        let img = write_png(dir.path(), "poster.png", 10, 8);
        let _ = img;
        let mf = tmp_mf(dir.path(), "poster.png");

        assert!(!ImageCache::is_image_cached(&mf, CacheSize::Small));
        let cached = ImageCache::cache_image(&mf, CacheSize::Small).unwrap();
        assert!(cached.is_file());
        assert!(ImageCache::is_image_cached(&mf, CacheSize::Small));

        // Second call hits the cache (same path).
        let again = ImageCache::cache_image(&mf, CacheSize::Small).unwrap();
        assert_eq!(cached, again);

        // Different size = different cache entry.
        let big = ImageCache::cache_image(&mf, CacheSize::Big).unwrap();
        assert_ne!(cached, big);

        ImageCache::invalidate_cached_image(&mf, CacheSize::Small);
        assert!(!ImageCache::is_image_cached(&mf, CacheSize::Small));
    }

    #[test]
    fn clear_for_media_files_removes_all_sizes() {
        let _env = lock_env();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("TMM_IMAGE_CACHE", dir.path().join("cache"));
        let _ = write_png(dir.path(), "banner.png", 6, 4);
        let mf = tmp_mf(dir.path(), "banner.png");
        for size in [CacheSize::Small, CacheSize::Big, CacheSize::Original] {
            ImageCache::cache_image(&mf, size).unwrap();
        }
        ImageCache::clear_image_cache_for_media_files(&[mf.clone()]);
        for size in [CacheSize::Small, CacheSize::Big, CacheSize::Original] {
            assert!(!ImageCache::is_image_cached(&mf, size));
        }
    }

    #[test]
    fn cache_image_downscales_to_target_size() {
        let _env = lock_env();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("TMM_IMAGE_CACHE", dir.path().join("cache"));
        let _ = write_png(dir.path(), "big.png", 500, 300);
        let mf = tmp_mf(dir.path(), "big.png");

        // Small: long side must be 250 (downscaled from 500).
        let small = ImageCache::cache_image(&mf, CacheSize::Small).unwrap();
        let img = image::open(&small).unwrap();
        assert_eq!((img.width(), img.height()), (250, 150), "small dims");

        // Big: long side must be 500 (unchanged, exactly at limit).
        let big = ImageCache::cache_image(&mf, CacheSize::Big).unwrap();
        let img = image::open(&big).unwrap();
        assert_eq!((img.width(), img.height()), (500, 300));

        // Original: untouched.
        let orig = ImageCache::cache_image(&mf, CacheSize::Original).unwrap();
        let img = image::open(&orig).unwrap();
        assert_eq!((img.width(), img.height()), (500, 300));
    }
}
