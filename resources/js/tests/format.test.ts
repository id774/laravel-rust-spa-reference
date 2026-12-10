// resources/js/tests/format.test.ts: Tests for the presentation helpers.
//
// Description:
// Checks timestamp and size formatting and that list URLs keep the search and
// filter values while omitting empty values and the first page.
//
// Test:
// npm run test
//
// Requirements:
// Node.js 24.23.0 and npm 11.21.3. Install the locked dependencies with npm ci.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { describe, expect, it } from 'vite-plus/test';

import { formatSize, formatTime, listUrl } from '../format';

describe('listUrl', () => {
  it('keeps filters and omits empty values', () => {
    expect(listUrl('/requests', { q: 'a&b', status: 'DRAFT', page: 2 })).toBe(
      '/requests?q=a%26b&status=DRAFT&page=2',
    );
    expect(listUrl('/requests', { q: '', status: null, page: 1 })).toBe('/requests');
    expect(listUrl('/admin/audit', { requestId: '42', page: 3 })).toBe(
      '/admin/audit?requestId=42&page=3',
    );
  });
});

describe('formatting', () => {
  it('formats UTC timestamps and sizes', () => {
    expect(formatTime('2026-12-09T10:20:30Z')).toBe('2026-12-09 10:20 UTC');
    expect(formatTime(null)).toBe('—');
    expect(formatSize(512)).toBe('512 B');
    expect(formatSize(2048)).toBe('2.0 KiB');
    expect(formatSize(10 * 1024 * 1024)).toBe('10.0 MiB');
  });
});
