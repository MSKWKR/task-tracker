<script setup>
import Layout from '../components/Layout.vue';
import TaskCard from '../components/TaskCard.vue';
import TaskForm from '../components/TaskForm.vue';
import { ref } from 'vue';

defineProps({ tasks: Array, today: String });
const editing = ref(null);
</script>

<template>
  <Layout>
    <h1 class="mb-4 text-xl font-semibold">Next deadlines</h1>
    <div class="mx-auto max-w-xl space-y-3">
      <TaskCard v-for="task in tasks" :key="task.id" :task="task" @edit="editing = $event" />
      <p v-if="!tasks.length" class="py-8 text-center text-neutral-400">Nothing open. 🎉</p>
    </div>
    <TaskForm v-if="editing" :task="editing" :today="today" @close="editing = null" />
  </Layout>
</template>
