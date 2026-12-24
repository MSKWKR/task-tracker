<script setup>
import { Link, router, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

const page = usePage();
const user = computed(() => page.props.auth?.user);
const status = computed(() => page.props.status);
const current = (path) => (page.url.split('?')[0] === path ? 'page' : undefined);
function logout() { router.post('/logout'); }
</script>

<template>
  <div class="min-h-screen bg-neutral-100 text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100">
    <header class="sticky top-0 z-10 border-b border-neutral-200 bg-white/80 backdrop-blur dark:border-neutral-800 dark:bg-neutral-900/80">
      <div class="mx-auto flex max-w-6xl flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
        <span class="font-semibold">Task Tracker</span>
        <!-- On phones the links take a second row, below the name and log out. -->
        <nav v-if="user" class="order-last flex w-full justify-between gap-3 text-sm sm:order-none sm:w-auto sm:justify-start">
          <Link href="/" class="hover:underline aria-[current=page]:font-semibold" :aria-current="current('/')">Board</Link>
          <Link href="/next" class="hover:underline aria-[current=page]:font-semibold" :aria-current="current('/next')">Next deadlines</Link>
          <Link href="/archive" class="hover:underline aria-[current=page]:font-semibold" :aria-current="current('/archive')">Archive</Link>
          <Link href="/password" class="hover:underline aria-[current=page]:font-semibold" :aria-current="current('/password')">Password</Link>
        </nav>
        <button v-if="user" class="ml-auto text-sm text-neutral-500 hover:underline" @click="logout">
          Log out
        </button>
      </div>
    </header>
    <main class="mx-auto max-w-6xl px-4 py-6">
      <p v-if="status" role="status" class="mb-4 rounded-xl bg-amber-100 px-4 py-2 text-sm text-amber-900 dark:bg-amber-900/40 dark:text-amber-100">{{ status }}</p>
      <slot />
    </main>
  </div>
</template>
