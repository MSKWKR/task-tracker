<script setup>
import { useForm } from '@inertiajs/vue3';
import { onBeforeUnmount, onMounted, ref } from 'vue';

const props = defineProps({
  task: { type: Object, default: null },
  // The server's idea of today, so a new task and the overdue label agree.
  today: { type: String, required: true },
});
const emit = defineEmits(['close']);

const form = useForm({
  title: props.task?.title ?? '',
  deadline: props.task?.deadline ?? props.today,
  notes: props.task?.notes ?? '',
});

const dialog = ref(null);
const openedBy = document.activeElement;
onMounted(() => dialog.value.showModal());
onBeforeUnmount(() => openedBy?.focus?.());

function submit() {
  const opts = { preserveScroll: true, onSuccess: () => emit('close') };
  if (props.task) form.put(`/tasks/${props.task.id}`, opts);
  else form.post('/tasks', opts);
}
</script>

<template>
  <!-- A native modal dialog: focus stays inside and Escape closes it. -->
  <dialog ref="dialog" aria-labelledby="task-form-title"
    class="mx-auto mb-4 mt-auto w-[calc(100%-2rem)] max-w-md rounded-3xl bg-white p-0 text-inherit shadow-xl backdrop:bg-black/40 sm:my-auto dark:bg-neutral-900"
    @cancel.prevent="emit('close')" @mousedown.self="emit('close')">
    <form class="p-5" @submit.prevent="submit">
      <h2 id="task-form-title" class="mb-4 text-lg font-semibold">{{ task ? 'Edit task' : 'New task' }}</h2>
      <label class="mb-3 block text-sm">
        Title
        <input v-model="form.title" maxlength="120" required autofocus
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.title" class="text-red-600">{{ form.errors.title }}</span>
      </label>
      <label class="mb-3 block text-sm">
        Deadline
        <input v-model="form.deadline" type="date" required
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.deadline" class="text-red-600">{{ form.errors.deadline }}</span>
      </label>
      <label class="mb-4 block text-sm">
        Notes <span class="text-neutral-500">(optional)</span>
        <textarea v-model="form.notes" maxlength="2000" rows="4"
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.notes" class="text-red-600">{{ form.errors.notes }}</span>
      </label>
      <div class="flex justify-end gap-2">
        <button type="button" class="rounded-full px-4 py-2 text-sm ring-1 ring-neutral-300 dark:ring-neutral-700" @click="emit('close')">Cancel</button>
        <button type="submit" :disabled="form.processing"
          class="rounded-full bg-neutral-900 px-4 py-2 text-sm font-medium text-white disabled:opacity-50 dark:bg-neutral-100 dark:text-neutral-900">
          Save
        </button>
      </div>
    </form>
  </dialog>
</template>
