import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig(({ command }) => ({
  // Built files are served from /build; without this, lazily loaded page
  // chunks are preloaded from the wrong path and 404.
  base: command === 'build' ? '/build/' : '/',
  plugins: [vue(), tailwindcss()],
  publicDir: false,
  build: {
    outDir: 'public/build',
    manifest: true,
    emptyOutDir: true,
    rollupOptions: {
      input: 'resources/js/app.ts',
    },
  },
}));
