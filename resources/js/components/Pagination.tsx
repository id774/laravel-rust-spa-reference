// resources/js/components/Pagination.tsx: Pagination control for list pages.
//
// Description:
// Renders previous and next links and the current position, keeping the list
// filters in every page URL.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Link } from '@inertiajs/react';

import { listUrl } from '../format';
import type { PageInfo } from '../types';

interface Props {
  path: string;
  pagination: PageInfo;
  params: Record<string, string | null | undefined>;
}

export function Pagination({ path, pagination, params }: Props) {
  const { page, lastPage, total } = pagination;
  return (
    <nav aria-label="Pagination" className="mt-4 flex items-center gap-4 text-sm">
      {page > 1 ? (
        <Link
          href={listUrl(path, { ...params, page: page - 1 })}
          className="text-blue-800 underline"
        >
          Previous page
        </Link>
      ) : (
        <span className="text-slate-600">Previous page</span>
      )}
      <span>
        Page {page} of {lastPage} ({total} total)
      </span>
      {page < lastPage ? (
        <Link
          href={listUrl(path, { ...params, page: page + 1 })}
          className="text-blue-800 underline"
        >
          Next page
        </Link>
      ) : (
        <span className="text-slate-600">Next page</span>
      )}
    </nav>
  );
}
