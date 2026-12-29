import { defineConfig } from 'vite';

export default defineConfig({
  base: './',
  build: {
    // One script and one stylesheet, so the export can inline them.
    modulePreload: false,
    cssCodeSplit: false,
    assetsInlineLimit: 100_000,
    chunkSizeWarningLimit: 2000,
    target: 'es2022',
  },
});
