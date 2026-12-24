use laravel::console::{Console, command};

use crate::models::Task;

/// Archive done tasks whose 7-day grace period has elapsed (all users).
#[command("tasks:archive")]
pub async fn archive_tasks(console: &mut Console) -> laravel::Result<()> {
    let archived = Task::archive_due(None).await?;
    console.success(format!("Archived {archived} task(s)."));
    Ok(())
}
