import { type RouteConfig, index, layout, route } from '@react-router/dev/routes';

export default [
  // API + health endpoints (server resource routes; see src/server/api/index.ts
  // for the feature-module extension contract).
  route('api/*', 'routes/api.ts'),
  route('health', 'routes/api.ts', { id: 'routes/health' }),
  route('login', 'routes/login.tsx'),
  layout('routes/protected.tsx', [
    index('routes/home.tsx'),
    route('library', 'routes/library.tsx'),
    route('reader', 'routes/reader.tsx'),
    route('reader/:id', 'routes/reader-id.tsx'),
    route('chats', 'routes/chats.tsx'),
    route('settings', 'routes/settings.tsx'),
  ]),
  route('*', 'routes/fallback.tsx'),
] satisfies RouteConfig;
