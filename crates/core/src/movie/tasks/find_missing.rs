//! Movie find missing task

use std::path::PathBuf;
use std::collections::HashSet;
use anyhow::Result;

/// Task to find missing movie files in the data sources
pub struct MovieFindMissingTask {
    data_sources: Vec<String>,
}

impl MovieFindMissingTask {
    pub fn new() -> Self {
        Self {
            data_sources: Vec::new(),
        }
    }

    pub fn with_datasource(data_source: &str) -> Self {
        Self {
            data_sources: vec![data_source.to_string()],
        }
    }

    /// Recursively find all large files (>100MB) in a folder
    pub fn get_big_files_recursive(folder: &PathBuf) -> Result<HashSet<PathBuf>> {
        let mut found = HashSet::new();
        Self::walk_folder(folder, &mut found)?;
        Ok(found)
    }

    fn walk_folder(folder: &PathBuf, found: &mut HashSet<PathBuf>) -> Result<()> {
        if !folder.exists() {
            return Ok(());
        }

        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_dir() {
                // Skip trash folders
                if let Some(name) = path.file_name() {
                    if name.to_string_lossy() == ".trash" || name.to_string_lossy() == "trash" {
                        continue;
                    }
                }
                Self::walk_folder(&path, found)?;
            } else if path.is_file() {
                // Only include files larger than 100MB
                if let Ok(metadata) = std::fs::metadata(&path) {
                    if metadata.len() > 100 * 1024 * 1024 {
                        found.insert(path);
                    }
                }
            }
        }

        Ok(())
    }

    /// Execute the task and return found movie files
    pub async fn execute(&self) -> Result<HashSet<PathBuf>> {
        let mut found = HashSet::new();

        for datasource in &self.data_sources {
            let path = PathBuf::from(datasource);
            if path.exists() {
                let files = Self::get_big_files_recursive(&path)?;
                found.extend(files);
            }
        }

        Ok(found)
    }
}
