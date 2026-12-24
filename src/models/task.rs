use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

use crate::domain;
use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Working,
    Done,
}

#[model]
pub struct Task {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub deadline: Date,
    #[default]
    pub notes: String,
    #[default]
    pub status: TaskStatus,
    pub done_at: Option<Timestamp>,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Task {
    /// Archive done tasks whose grace period has elapsed, for one user or
    /// for everyone, and return how many were archived.
    ///
    /// This is one conditional UPDATE, so a task that is moved out of "done"
    /// at the same moment is either archived first or not matched at all.
    pub async fn archive_due(user_id: Option<i64>) -> laravel::Result<u64> {
        let now = laravel::now();
        let cutoff = now.minus(domain::ARCHIVE_AFTER_DAYS.days()).timestamp();
        let mut due = Task::query()
            .filter(Task::status.eq(TaskStatus::Done))
            .filter(Task::archived_at.is_null())
            .filter(Task::done_at.le(cutoff));
        if let Some(user_id) = user_id {
            due = due.filter(Task::user_id.eq(user_id));
        }
        due.update().archived_at(now.timestamp()).await
    }
}
