// resources/js/components/FeedbackBanner.tsx: Operation feedback banner.
//
// Description:
// Shows success, conflict, or error feedback with a text label indicating its
// type, and provides a link to the latest detail page that the user is
// authorized to view after a conflict.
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

import type { Feedback } from '../types';

const STYLES: Record<Feedback['kind'], { label: string; className: string }> = {
  success: { label: 'Success', className: 'border-green-700 bg-green-50' },
  conflict: { label: 'Conflict', className: 'border-amber-700 bg-amber-50' },
  error: { label: 'Error', className: 'border-red-700 bg-red-50' },
};

export function FeedbackBanner({ feedback }: { feedback: Feedback }) {
  const style = STYLES[feedback.kind];
  return (
    <div
      role={feedback.kind === 'success' ? 'status' : 'alert'}
      className={`mb-4 rounded border-l-4 p-3 ${style.className}`}
    >
      <strong>{style.label}: </strong>
      <span>{feedback.message}</span>
      {feedback.reloadUrl !== null && feedback.reloadUrl.startsWith('/') && (
        <>
          {' '}
          <Link href={feedback.reloadUrl} className="text-blue-800 underline">
            Load the latest version
          </Link>
        </>
      )}
    </div>
  );
}
