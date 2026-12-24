<script setup>
import { router } from '@inertiajs/vue3';
import Layout from '../components/Layout.vue';

defineProps({ tasks: Array });
function restore(task) { router.post(`/tasks/${task.id}/restore`, {}, { preserveScroll: true }); }
function remove(task) {
  if (confirm(`Permanently delete "${task.title}"?`)) {
    router.delete(`/tasks/${task.id}`, { preserveScroll: true });
  }
}
</script>

<template>
  <Layout>
    <h1 class="mb-4 text-xl font-semibold">Archive</h1>
    <div class="mx-auto max-w-xl space-y-3">
      <article v-for="task in tasks" :key="task.id"
        class="rounded-2xl bg-white p-3 shadow-sm ring-1 ring-neutral-200 dark:bg-neutral-900 dark:ring-neutral-800">
        <div class="flex items-start justify-between gap-2">
          <h3 class="min-w-0 font-medium wrap-anywhere">{{ task.title }}</h3>
          <span class="shrink-0 text-xs text-neutral-500">{{ task.deadline }}</span>
        </div>
        <p v-if="task.notes" class="mt-1 whitespace-pre-wrap wrap-anywhere text-sm text-neutral-500">{{ task.notes }}</p>
        <div class="mt-3 flex gap-2 text-xs">
          <button class="rounded-full px-3 py-1 ring-1 ring-neutral-300 dark:ring-neutral-700" @click="restore(task)">Restore</button>
          <button class="rounded-full px-3 py-1 text-red-600 hover:underline" @click="remove(task)">Delete</button>
        </div>
      </article>
      <p v-if="!tasks.length" class="py-8 text-center text-neutral-400">
        Nothing archived yet. Done tasks move here after 7 days.
      </p>
    </div>
  </Layout>
</template>
