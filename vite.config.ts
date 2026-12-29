import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));

// Tauri dev expects the frontend on http://localhost:1420 (see tauri.conf.json).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_'],
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      // Never watch the Rust side: src-tauri/target contains locked build
      // artifacts (build_script_build.exe) on Windows, and chokidar dies
      // with EBUSY watching them, killing the dev server mid-compile.
      ignored: ['**/src-tauri/**', '**/dist/**'],
    },
  },
  build: {
    rollupOptions: {
      input: {
        main: resolve(root, 'index.html'),
        mini: resolve(root, 'mini.html'),
      },
    },
  },
});
