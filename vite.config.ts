// vite.config.ts: Vite Plus build, test, lint, and format configuration.
//
// Description:
// Builds the Inertia React entry point and page chunks into public/build with
// a manifest for the Laravel Rust Vite integration, and configures the frontend
// tests, linter, and formatter used by npm run test and npm run check.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite-plus';

export default defineConfig({
  plugins: [inertia({ ssr: false }), react(), tailwindcss()],
  base: '/build/',
  publicDir: false,
  build: {
    outDir: 'public/build',
    emptyOutDir: true,
    manifest: true,
    rolldownOptions: {
      input: ['resources/js/app.tsx'],
    },
  },
  test: {
    environment: 'jsdom',
    include: ['resources/js/**/*.test.tsx', 'resources/js/**/*.test.ts'],
  },
  lint: {
    ignorePatterns: ['public/build/**', 'target/**'],
  },
  fmt: {
    singleQuote: true,
    printWidth: 100,
    ignorePatterns: [
      'public/build/**',
      'target/**',
      'doc/**',
      '*.md',
      'Cargo.toml',
      'resources/views/**',
    ],
  },
});
