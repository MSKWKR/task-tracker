use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::config::today;
use crate::domain;
use crate::models::{Task, TaskStatus, User};

#[derive(Serialize)]
pub struct TaskView {
    id: i64,
    title: String,
    deadline: String,
    notes: String,
    status: TaskStatus,
    overdue: bool,
    done_at: Option<String>,
    archived_at: Option<String>,
}

impl TaskView {
    fn from_task(task: &Task, today: Date) -> Self {
        Self {
            id: task.id,
            title: task.title.clone(),
            deadline: task.deadline.to_string(),
            notes: task.notes.clone(),
            status: task.status,
            overdue: task.status != TaskStatus::Done && task.deadline < today,
            done_at: task.done_at.map(|t| t.to_string()),
            archived_at: task.archived_at.map(|t| t.to_string()),
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
#[serde(deny_unknown_fields)]
pub struct TaskInput {
    #[validate(required, max_length(120))]
    title: String,
    deadline: Date,
    /// Optional. The framework turns an empty string into null, so a plain
    /// `String` here would reject every task without notes.
    #[serde(default)]
    #[validate(max_length(2000))]
    notes: Option<String>,
}

impl TaskInput {
    /// The title and notes to store, or field errors for the form.
    fn text(&self) -> Result<(String, String), InvalidInput> {
        let title = domain::validate_title(&self.title)
            .map_err(|message| InvalidInput::new().with("title", message))?;
        let notes = domain::validate_notes(self.notes.as_deref().unwrap_or_default())
            .map_err(|message| InvalidInput::new().with("notes", message))?;
        Ok((title, notes))
    }
}

#[laravel::input]
#[validate(authenticated)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    status: TaskStatus,
}

async fn owned_task(user: &User, id: i64) -> laravel::Result<Task> {
    // Owner-scoped fetch: another user's id is indistinguishable from a
    // nonexistent id (generic 404, no existence leak).
    Task::query()
        .filter(Task::id.eq(id) & Task::user_id.eq(user.id))
        .first()
        .await?
        .or_abort(404)
}

#[laravel::auth::page(home)]
pub async fn board(user: Authenticated<User>) -> laravel::Result<Page> {
    Task::archive_due(Some(user.id)).await?;
    let today = today();
    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::archived_at.is_null())
        .order_by(Task::deadline.asc())
        .order_by(Task::id.asc())
        .get()
        .await?;
    let views: Vec<TaskView> = tasks
        .iter()
        .map(|t| TaskView::from_task(t, today))
        .collect();
    Ok(inertia::render(
        "Board",
        props! { tasks => views, today => today.to_string() },
    ))
}

pub async fn next(user: Authenticated<User>) -> laravel::Result<Page> {
    Task::archive_due(Some(user.id)).await?;
    let today = today();
    // Ascending deadline already puts overdue tasks first, most overdue on top.
    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::archived_at.is_null())
        .filter(Task::status.ne(TaskStatus::Done))
        .order_by(Task::deadline.asc())
        .order_by(Task::id.asc())
        .get()
        .await?;
    let views: Vec<TaskView> = tasks
        .iter()
        .map(|t| TaskView::from_task(t, today))
        .collect();
    Ok(inertia::render(
        "Next",
        props! { tasks => views, today => today.to_string() },
    ))
}

pub async fn archive(user: Authenticated<User>) -> laravel::Result<Page> {
    Task::archive_due(Some(user.id)).await?;
    let today = today();
    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id))
        .filter(Task::archived_at.is_not_null())
        .order_by(Task::archived_at.desc())
        .order_by(Task::id.desc())
        .get()
        .await?;
    let views: Vec<TaskView> = tasks
        .iter()
        .map(|t| TaskView::from_task(t, today))
        .collect();
    Ok(inertia::render("Archive", props! { tasks => views }))
}

pub async fn store(
    user: Authenticated<User>,
    Valid(form): Valid<TaskInput>,
) -> laravel::Result<Redirect> {
    let (title, notes) = form.text()?;
    let count = Task::query()
        .filter(Task::user_id.eq(user.id))
        .count()
        .await?;
    if count >= domain::TASK_CAP {
        return Err(InvalidInput::new()
            .with(
                "title",
                format!(
                    "You have reached the limit of {} tasks, including archived ones.",
                    domain::TASK_CAP
                ),
            )
            .into());
    }
    create!(Task {
        user_id: user.id,
        title,
        deadline: form.deadline,
        notes,
        status: TaskStatus::Pending,
    })
    .await?;
    Ok(Redirect::back())
}

pub async fn update_task(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<TaskInput>,
) -> laravel::Result<Redirect> {
    let mut task = owned_task(&user, id).await?;
    let (title, notes) = form.text()?;
    update!(task {
        title,
        deadline: form.deadline,
        notes,
    })
    .await?;
    Ok(Redirect::back())
}

pub async fn move_task(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<MoveInput>,
) -> laravel::Result<Redirect> {
    let mut task = owned_task(&user, id).await?;
    // Dropping a card back on its own column changes nothing. In particular it
    // must not restart the archive countdown of a done task.
    if form.status == task.status && task.archived_at.is_none() {
        return Ok(Redirect::back());
    }
    let done_at = if form.status == TaskStatus::Done {
        Some(laravel::now().timestamp())
    } else {
        None
    };
    update!(task {
        status: form.status,
        done_at,
        archived_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    Ok(Redirect::back())
}

pub async fn restore(
    user: Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let mut task = owned_task(&user, id).await?;
    // A stale tab may restore a task that is already back on the board, and
    // must not mark it done again.
    if task.archived_at.is_none() {
        return Ok(Redirect::back());
    }
    // Restore to Done with a fresh grace period so it is not instantly
    // re-archived by the next sweep.
    update!(task {
        status: TaskStatus::Done,
        done_at: laravel::now().timestamp(),
        archived_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    Ok(Redirect::back())
}

pub async fn destroy(
    user: Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let task = owned_task(&user, id).await?;
    task.delete().await?;
    Ok(Redirect::back())
}
