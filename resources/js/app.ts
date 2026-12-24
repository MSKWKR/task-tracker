import { createApp, h } from 'vue';
import { createInertiaApp } from '@inertiajs/vue3';
import '../css/app.css';

const pages = import.meta.glob('./pages/**/*.vue');

createInertiaApp({
  // The bar's rules live in app.css: the CSP blocks injected <style> tags.
  progress: { includeCSS: false },
  resolve: async (name) => {
    const loader = pages[`./pages/${name}.vue`];
    if (!loader) throw new Error(`Unknown page: ${name}`);
    const mod: any = await loader();
    return mod.default;
  },
  setup({ el, App, props, plugin }) {
    createApp({ render: () => h(App, props) })
      .use(plugin)
      .mount(el);
  },
});
