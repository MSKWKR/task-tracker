<script setup>
import { useForm } from '@inertiajs/vue3';
import Layout from '../../components/Layout.vue';

const form = useForm({ current_password: '', new_password: '', new_password_confirmation: '' });
function submit() {
  form.post('/password', { onFinish: () => form.reset() });
}
</script>

<template>
  <Layout>
    <form class="mx-auto w-full max-w-sm rounded-3xl bg-white p-6 shadow-sm ring-1 ring-neutral-200 dark:bg-neutral-900 dark:ring-neutral-800"
      @submit.prevent="submit">
      <h1 class="mb-1 text-xl font-semibold">Change password</h1>
      <p class="mb-5 text-sm text-neutral-500">
        At least 12 characters. Other sessions are signed out.
      </p>
      <label class="mb-3 block text-sm">
        Current password
        <input v-model="form.current_password" type="password" autocomplete="current-password" required
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.current_password" class="text-red-600">{{ form.errors.current_password }}</span>
      </label>
      <label class="mb-3 block text-sm">
        New password
        <input v-model="form.new_password" type="password" autocomplete="new-password" required minlength="12"
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.new_password" class="text-red-600">{{ form.errors.new_password }}</span>
      </label>
      <label class="mb-5 block text-sm">
        Confirm new password
        <input v-model="form.new_password_confirmation" type="password" autocomplete="new-password" required
          class="mt-1 w-full rounded-xl border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-800" />
        <span v-if="form.errors.new_password_confirmation" class="text-red-600">{{ form.errors.new_password_confirmation }}</span>
      </label>
      <button type="submit" :disabled="form.processing"
        class="w-full rounded-full bg-neutral-900 py-2.5 font-medium text-white disabled:opacity-50 dark:bg-neutral-100 dark:text-neutral-900">
        Change password
      </button>
    </form>
  </Layout>
</template>
