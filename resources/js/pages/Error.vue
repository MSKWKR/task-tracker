<script setup>
import { Link } from '@inertiajs/vue3';
defineProps({ error: Object });
</script>

<template>
  <div class="flex min-h-screen items-center justify-center bg-neutral-100 p-4 text-center text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100">
    <div>
      <p class="text-5xl font-semibold">{{ error?.status ?? 'Error' }}</p>
      <p class="mt-2 text-neutral-500">{{ error?.message ?? 'Something went wrong.' }}</p>
      <Link href="/" class="mt-4 inline-block rounded-full bg-neutral-900 px-4 py-2 text-sm font-medium text-white dark:bg-neutral-100 dark:text-neutral-900">
        Back to board
      </Link>
    </div>
  </div>
</template>
