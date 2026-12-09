// resources/js/pages/Admin/Audit.tsx: Audit log page.
//
// Description:
// Shows the audit entries visible to an administrator, newest first, with an
// optional request filter and pagination. Change details are shown as text.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Link, router } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';

import { SubmitButton } from '../../components/Fields';
import { Layout } from '../../components/Layout';
import { Pagination } from '../../components/Pagination';
import { formatTime, listUrl } from '../../format';
import type { AuditEntry, PageInfo } from '../../types';

interface Props {
  entries: AuditEntry[];
  pagination: PageInfo;
  requestId: string | null;
}

export default function Audit({ entries, pagination, requestId }: Props) {
  const [filter, setFilter] = useState(requestId ?? '');
  const [processing, setProcessing] = useState(false);

  function apply(event: FormEvent) {
    event.preventDefault();
    router.visit(listUrl('/admin/audit', { requestId: filter.trim() }), {
      onStart: () => setProcessing(true),
      onFinish: () => setProcessing(false),
    });
  }

  return (
    <Layout title="Audit log">
      <form role="search" onSubmit={apply} className="mb-4 flex flex-wrap items-end gap-3">
        <div>
          <label htmlFor="requestId" className="block font-medium">
            Request ID
          </label>
          <input
            id="requestId"
            name="requestId"
            inputMode="numeric"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            className="rounded border border-slate-500 px-2 py-1"
          />
        </div>
        <SubmitButton processing={processing} variant="secondary">
          Filter
        </SubmitButton>
      </form>
      {entries.length === 0 ? (
        <p>No audit entries match this filter.</p>
      ) : (
        <table className="w-full border-collapse text-left text-sm">
          <thead>
            <tr className="border-b border-slate-400">
              <th scope="col" className="py-2 pr-2">
                Time
              </th>
              <th scope="col" className="py-2 pr-2">
                Request
              </th>
              <th scope="col" className="py-2 pr-2">
                Actor
              </th>
              <th scope="col" className="py-2 pr-2">
                Operation
              </th>
              <th scope="col" className="py-2 pr-2">
                Transition
              </th>
              <th scope="col" className="py-2 pr-2">
                Revision
              </th>
              <th scope="col" className="py-2">
                Changes
              </th>
            </tr>
          </thead>
          <tbody>
            {entries.map((entry) => (
              <tr key={entry.id} className="border-b border-slate-200 align-top">
                <td className="py-2 pr-2">{formatTime(entry.occurredAt)}</td>
                <td className="py-2 pr-2">
                  <Link href={`/requests/${entry.requestId}`} className="text-blue-800 underline">
                    {entry.requestId}
                  </Link>
                </td>
                <td className="py-2 pr-2">{entry.actor.name}</td>
                <td className="py-2 pr-2">{entry.operation}</td>
                <td className="py-2 pr-2">
                  {entry.fromStatus ?? '—'} → {entry.toStatus ?? '—'}
                </td>
                <td className="py-2 pr-2">{entry.revision}</td>
                <td className="py-2">
                  <pre className="whitespace-pre-wrap break-all">
                    {JSON.stringify(entry.changes, null, 2)}
                  </pre>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <Pagination path="/admin/audit" pagination={pagination} params={{ requestId }} />
    </Layout>
  );
}
