<script setup>
import { router } from '@inertiajs/vue3';
import { ref } from 'vue';

const props = defineProps({ task: { type: Object, required: true } });
const emit = defineEmits(['edit']);
const statuses = ['pending', 'working', 'done'];
const dragging = ref(false);

function move(status) {
  if (status === props.task.status) return;
  router.post(`/tasks/${props.task.id}/move`, { status }, { preserveScroll: true });
}
function remove() {
  if (confirm(`Delete "${props.task.title}"?`)) {
    router.delete(`/tasks/${props.task.id}`, { preserveScroll: true });
  }
}
function onDragStart(event) {
  dragging.value = true;
  event.dataTransfer.setData('text/plain', String(props.task.id));
  event.dataTransfer.effectAllowed = 'move';
}
</script>

<template>
  <article
    draggable="true"
    class="rounded-2xl bg-white p-3 shadow-sm ring-1 ring-neutral-200 dark:bg-neutral-900 dark:ring-neutral-800"
    :class="{ 'opacity-50': dragging }"
    @dragstart="onDragStart"
    @dragend="dragging = false"
  >
    <div class="flex items-start justify-between gap-2">
      <h3 class="min-w-0 font-medium leading-snug wrap-anywhere">{{ task.title }}</h3>
      <span
        class="shrink-0 rounded-full px-2 py-0.5 text-xs"
        :class="task.overdue
          ? 'bg-red-100 font-semibold text-red-700 dark:bg-red-900/40 dark:text-red-300'
          : 'bg-neutral-100 text-neutral-600 dark:bg-neutral-800 dark:text-neutral-300'"
      >{{ task.overdue ? 'Overdue · ' : '' }}{{ task.deadline }}</span>
    </div>
    <p v-if="task.notes" class="mt-1 whitespace-pre-wrap wrap-anywhere text-sm text-neutral-500">{{ task.notes }}</p>
    <div class="mt-3 flex flex-wrap gap-1 text-xs">
      <button
        v-for="s in statuses" :key="s"
        class="rounded-full px-2 py-1 ring-1 ring-neutral-300 dark:ring-neutral-700"
        :class="s === task.status ? 'bg-neutral-900 text-white dark:bg-neutral-100 dark:text-neutral-900' : ''"
        :aria-pressed="s === task.status"
        @click="move(s)"
      >{{ s }}</button>
      <span class="ml-auto flex">
        <button class="rounded-full px-2 py-1 text-neutral-500 hover:underline" @click="emit('edit', task)">Edit</button>
        <button class="rounded-full px-2 py-1 text-red-600 hover:underline" @click="remove">Delete</button>
      </span>
    </div>
  </article>
</template>
