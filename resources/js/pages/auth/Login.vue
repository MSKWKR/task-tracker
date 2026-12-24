<script setup>
import { useForm } from '@inertiajs/vue3';

const form = useForm({ email: '', password: '', remember: false });
function submit() { form.post('/login'); }
</script>

<template>
  <div class="flex min-h-screen items-center justify-center bg-neutral-100 p-4 text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100">
    <form class="w-full max-w-sm rounded-3xl bg-white p-6 shadow-sm ring-1 ring-neutral-200 dark:bg-neutral-900 dark:ring-neutral-800"
      @submit.prevent="submit">
      <h1 class="mb-1 text-xl font-semibold">Task Tracker</h1>
      <p class="mb-5 text-sm text-neutral-500">Sign in to continue.</p>
      <label class="mb-3 block text-sm">
        Email
        <input v-model="form.email" type="email" autocomplete="username" required
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.email" class="text-red-600">{{ form.errors.email }}</span>
      </label>
      <label class="mb-3 block text-sm">
        Password
        <input v-model="form.password" type="password" autocomplete="current-password" required
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.password" class="text-red-600">{{ form.errors.password }}</span>
      </label>
      <label class="mb-5 flex items-center gap-2 text-sm">
        <input v-model="form.remember" type="checkbox" /> Remember me
      </label>
      <button type="submit" :disabled="form.processing"
        class="w-full rounded-full bg-neutral-900 py-2.5 font-medium text-white disabled:opacity-50 dark:bg-neutral-100 dark:text-neutral-900">
        Sign in
      </button>
    </form>
  </div>
</template>
