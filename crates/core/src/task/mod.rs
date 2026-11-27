//! Task system for TMM

use std::sync::Arc;
use crate::message::{MessageManager, Message, MessageLevel};

pub trait Task: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn execute_sync(&self, message_manager: Arc<MessageManager>) -> Result<(), TaskError>;
}

#[derive(thiserror::Error, Debug)]
pub enum TaskError {
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("Scraping error: {0}")]
    Scraping(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("General error: {0}")]
    General(String),
}

pub type Result<T, E = TaskError> = std::result::Result<T, E>;

pub struct TaskManager {
    // Future expansion for task pool management
}

impl TaskManager {
    pub fn new() -> Self {
        Self {}
    }

    pub fn spawn<TaskType>(&self, task: TaskType, message_manager: Arc<MessageManager>)
    where
        TaskType: Task + 'static,
    {
        tokio::spawn(async move {
            task.execute_sync(message_manager)
        });
    }
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new()
    }
}

// Movie update task example
pub struct MovieUpdateTask {
    pub movie_id: uuid::Uuid,
}

impl MovieUpdateTask {
    pub fn new(movie_id: uuid::Uuid) -> Self {
        Self { movie_id }
    }
}

impl Task for MovieUpdateTask {
    fn name(&self) -> &str {
        "MovieUpdateTask"
    }

    fn execute_sync(&self, message_manager: Arc<MessageManager>) -> Result<(), TaskError> {
        // Update movie from metadata source
        message_manager.push(Message {
            level: MessageLevel::Info,
            sender: self.name().to_string(),
            id: format!("update_{}", self.movie_id),
            params: vec!["Movie update".to_string()],
            timestamp: chrono::Utc::now(),
        });

        Ok(())
    }
}

// Batch update task
pub struct BatchUpdateTask {
    pub movie_ids: Vec<uuid::Uuid>,
}

impl BatchUpdateTask {
    pub fn new(movie_ids: Vec<uuid::Uuid>) -> Self {
        Self { movie_ids }
    }
}

impl Task for BatchUpdateTask {
    fn name(&self) -> &str {
        "BatchUpdateTask"
    }

    fn execute_sync(&self, message_manager: Arc<MessageManager>) -> Result<(), TaskError> {
        for movie_id in &self.movie_ids {
            let task = MovieUpdateTask::new(*movie_id);
            task.execute_sync(message_manager.clone())?;
        }
        Ok(())
    }
}
