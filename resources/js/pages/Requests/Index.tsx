// resources/js/pages/Requests/Index.tsx: Request list page.
//
// Description:
// Lists the requests readable by the caller with a title search, a state
// filter, and pagination. The search and filter values are kept in the URL.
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
import { RequestTable } from '../../components/RequestTable';
import { listUrl } from '../../format';
import { STATUSES, type PageInfo, type RequestFilters, type RequestSummary } from '../../types';

interface Props {
  requests: RequestSummary[];
  pagination: PageInfo;
  filters: RequestFilters;
  canCreate: boolean;
}

export default function Index({ requests, pagination, filters, canCreate }: Props) {
  const [q, setQ] = useState(filters.q);
  const [status, setStatus] = useState(filters.status ?? '');
  const [processing, setProcessing] = useState(false);

  function search(event: FormEvent) {
    event.preventDefault();
    router.visit(
      listUrl('/requests', { q: q.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, ''), status }),
      {
        onStart: () => setProcessing(true),
        onFinish: () => setProcessing(false),
      },
    );
  }

  return (
    <Layout title="Requests">
      {canCreate && (
        <p className="mb-4">
          <Link href="/requests/create" className="text-blue-800 underline">
            Create a new request
          </Link>
        </p>
      )}
      <form role="search" onSubmit={search} className="mb-4 flex flex-wrap items-end gap-3">
        <div>
          <label htmlFor="q" className="block font-medium">
            Title contains
          </label>
          <textarea
            id="q"
            name="q"
            rows={2}
            value={q}
            onChange={(event) => setQ(event.target.value)}
            className="rounded border border-slate-500 px-2 py-1"
          />
        </div>
        <div>
          <label htmlFor="status" className="block font-medium">
            State
          </label>
          <select
            id="status"
            name="status"
            value={status}
            onChange={(event) => setStatus(event.target.value)}
            className="rounded border border-slate-500 px-2 py-1"
          >
            <option value="">All states</option>
            {STATUSES.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
        </div>
        <SubmitButton processing={processing} variant="secondary">
          Search
        </SubmitButton>
      </form>
      <RequestTable requests={requests} empty="No requests match these filters." />
      <Pagination
        path="/requests"
        pagination={pagination}
        params={{ q: filters.q, status: filters.status }}
      />
    </Layout>
  );
}
