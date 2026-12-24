use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tasks", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("title").length(120);
            table.date("deadline");
            table.text("notes").default("");
            table
                .enumeration("status", ["pending", "working", "done"])
                .default("pending");
            table.timestamp("done_at").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index(["user_id", "archived_at", "status", "deadline"]);
        })
        .await
}
