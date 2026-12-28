import { defineConfig } from 'vitest/config';

// Integration suites share TEST_DATABASE_URL (the documents suite truncates
// users), so run files one at a time against a real database instead of
// racing through parallel workers.
const hasTestDatabase = Boolean(process.env.TEST_DATABASE_URL);

export default defineConfig({
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    restoreMocks: true,
    ...(hasTestDatabase ? { fileParallelism: false } : {}),
  },
});
