// Pure helpers shared by pages; unit-tested offline with `node --test`.

export function groupByStatus(tasks) {
  const groups = { pending: [], working: [], done: [] };
  for (const task of tasks) {
    if (groups[task.status]) groups[task.status].push(task);
  }
  return groups;
}

// The task a drop should move, or null when there is nothing to do. The drag
// data is whatever the browser hands over (a link or a file from elsewhere
// can be dropped too), so it only counts when it names a task on this board.
export function droppedTask(tasks, data, status) {
  const task = tasks.find((t) => String(t.id) === data);
  return task && task.status !== status ? task : null;
}
