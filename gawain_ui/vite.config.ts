import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  build: {
    // Inline small assets — keeps the WebView bundle self-contained.
    assetsInlineLimit: 65536,
    rollupOptions: {
      output: {
        // Single-file output for embedding in a native plugin host.
        inlineDynamicImports: true,
        manualChunks: undefined,
      },
    },
  },
  server: {
    // Dev server connects to the Rust host's WebSocket on this port.
    port: 5173,
    strictPort: true,
  },
  // Vite needs this to allow SharedArrayBuffer (requires COOP/COEP headers).
  // The Rust WebView host must set these headers; vite dev server sets them too.
  headers: {
    'Cross-Origin-Opener-Policy': 'same-origin',
    'Cross-Origin-Embedder-Policy': 'require-corp',
  },
});
