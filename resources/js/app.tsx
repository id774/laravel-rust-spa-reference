// resources/js/app.tsx: Inertia client entry point.
//
// Description:
// Starts the Inertia React application, resolves page components under
// resources/js/pages, and loads the shared stylesheet.
//
// Build / Run:
// npm run build
// The Laravel Rust web server serves the built frontend assets.
//
// Requirements:
// Node.js 24.23.0 and npm 11.21.3. Install the locked dependencies with npm ci.
// The running Laravel Rust application is required for the browser workflow.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { createInertiaApp } from '@inertiajs/react';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '../css/app.css';

const pages = import.meta.glob<{ default: React.ComponentType }>('./pages/**/*.tsx');

void createInertiaApp({
  resolve: async (name) => {
    const page = pages[`./pages/${name}.tsx`];
    if (page === undefined) {
      throw new Error(`Unknown page: ${name}`);
    }
    return (await page()).default;
  },
  setup({ el, App, props }) {
    if (el === null) {
      return;
    }
    createRoot(el).render(
      <StrictMode>
        <App {...props} />
      </StrictMode>,
    );
  },
  progress: { color: '#1d4ed8' },
});
