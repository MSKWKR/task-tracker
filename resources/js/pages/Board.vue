<script setup>
import { router } from '@inertiajs/vue3';
import { computed, ref } from 'vue';
import Layout from '../components/Layout.vue';
import TaskCard from '../components/TaskCard.vue';
import TaskForm from '../components/TaskForm.vue';
import { droppedTask, groupByStatus } from '../lib/tasks.mjs';

const props = defineProps({ tasks: Array, today: String });
const columns = [
  { status: 'pending', label: 'Pending' },
  { status: 'working', label: 'Working' },
  { status: 'done', label: 'Done' },
];
const grouped = computed(() => groupByStatus(props.tasks));
const editing = ref(null);
const creating = ref(false);
const dragOver = ref(null);

function onDrop(event, status) {
  dragOver.value = null;
  const task = droppedTask(props.tasks, event.dataTransfer.getData('text/plain'), status);
  if (!task) return;
  router.post(`/tasks/${task.id}/move`, { status }, { preserveScroll: true });
}
</script>

<template>
  <Layout>
    <div class="mb-4 flex items-center justify-between">
      <h1 class="text-xl font-semibold">Board</h1>
      <button class="rounded-full bg-neutral-900 px-4 py-2 text-sm font-medium text-white dark:bg-neutral-100 dark:text-neutral-900"
        @click="creating = true">+ New task</button>
    </div>
    <div class="flex snap-x snap-mandatory gap-4 overflow-x-auto pb-2 md:grid md:grid-cols-3 md:overflow-visible">
      <section
        v-for="col in columns" :key="col.status"
        class="w-[85vw] shrink-0 snap-center rounded-3xl bg-neutral-200/60 p-3 dark:bg-neutral-900/60 md:w-auto"
        :class="{ 'ring-2 ring-neutral-400': dragOver === col.status }"
        @dragover.prevent="dragOver = col.status"
        @dragleave="dragOver = null"
        @drop.prevent="onDrop($event, col.status)"
      >
        <h2 class="mb-3 px-1 text-sm font-semibold uppercase tracking-wide text-neutral-500">
          {{ col.label }} · {{ grouped[col.status].length }}
        </h2>
        <div class="space-y-3">
          <TaskCard v-for="task in grouped[col.status]" :key="task.id" :task="task" @edit="editing = $event" />
          <p v-if="!grouped[col.status].length" class="px-1 py-4 text-center text-sm text-neutral-400">No tasks</p>
        </div>
      </section>
    </div>
    <TaskForm v-if="creating" :today="today" @close="creating = false" />
    <TaskForm v-if="editing" :task="editing" :today="today" @close="editing = null" />
  </Layout>
</template>
