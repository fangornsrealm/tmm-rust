//! Movie remove datasource task

use anyhow::Result;

/// Task to remove a data source and all movies from it
pub struct MovieRemoveDatasourceTask {
    datasource: String,
}

impl MovieRemoveDatasourceTask {
    pub fn new(datasource: &str) -> Self {
        Self { datasource: datasource.to_string() }
    }

    /// Execute the task and remove the datasource
    pub async fn execute(&self) -> Result<()> {
        // Placeholder - would remove datasource from settings
        Ok(())
    }
}
