import type { Config } from '@react-router/dev/config';

export default {
  // Stage 2: the TypeScript server renders the app shell/auth/library on the
  // server (hybrid SSR) and serves the client bundle from build/client. The
  // production entry is src/server/server.ts (built to build/server.mjs).
  appDirectory: 'src',
  ssr: true,
} satisfies Config;
