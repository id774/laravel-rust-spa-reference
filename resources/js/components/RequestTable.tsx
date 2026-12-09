// resources/js/components/RequestTable.tsx: Request summary table.
//
// Description:
// Lists request summaries with their state, owner, and timestamps, linking
// each title to its detail page.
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

import { formatTime } from '../format';
import type { RequestSummary } from '../types';

export function RequestTable({ requests, empty }: { requests: RequestSummary[]; empty: string }) {
  if (requests.length === 0) {
    return <p>{empty}</p>;
  }
  return (
    <table className="w-full border-collapse text-left text-sm">
      <thead>
        <tr className="border-b border-slate-400">
          <th scope="col" className="py-2 pr-2">
            Title
          </th>
          <th scope="col" className="py-2 pr-2">
            State
          </th>
          <th scope="col" className="py-2 pr-2">
            Owner
          </th>
          <th scope="col" className="py-2 pr-2">
            Submitted
          </th>
          <th scope="col" className="py-2">
            Updated
          </th>
        </tr>
      </thead>
      <tbody>
        {requests.map((request) => (
          <tr key={request.id} className="border-b border-slate-200">
            <td className="py-2 pr-2">
              <Link href={`/requests/${request.id}`} className="text-blue-800 underline">
                {request.title}
              </Link>
            </td>
            <td className="py-2 pr-2">{request.status}</td>
            <td className="py-2 pr-2">{request.owner.name}</td>
            <td className="py-2 pr-2">{formatTime(request.submittedAt)}</td>
            <td className="py-2">{formatTime(request.updatedAt)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
