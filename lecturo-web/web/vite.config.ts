import { reactRouter } from '@react-router/dev/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [reactRouter()],
  server: {
    port: 5173,
    // No /api proxy: since stage 2 the API is a React Router resource route
    // (src/routes/api.ts) handled in-process by src/server/api. In production
    // the Node entry (src/server/server.ts) answers /api directly.
  },
});
