import { test } from 'node:test';
import assert from 'node:assert/strict';
import { droppedTask, groupByStatus } from './tasks.mjs';

const t = (id, status = 'pending') => ({ id, status, title: `t${id}`, notes: '' });

test('groupByStatus buckets known statuses only', () => {
  const g = groupByStatus([t(1), t(2, 'working'), t(3, 'done'), t(4, 'bogus')]);
  assert.deepEqual([g.pending.length, g.working.length, g.done.length], [1, 1, 1]);
});

test('droppedTask finds the task when it changes column', () => {
  assert.equal(droppedTask([t(1), t(12)], '12', 'done').id, 12);
});

test('droppedTask ignores drops on the same column and foreign data', () => {
  assert.equal(droppedTask([t(1, 'done')], '1', 'done'), null);
  for (const data of ['', '2', 'https://example.com/', '1/../../logout']) {
    assert.equal(droppedTask([t(1)], data, 'done'), null, data);
  }
});
