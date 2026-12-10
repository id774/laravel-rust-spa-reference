// resources/js/pages/Approvals/Index.tsx: Approval queue page.
//
// Description:
// Lists submitted requests that the approver may approve or reject, ordered
// from the earliest submission, with title search and pagination.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { router } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';

import { SubmitButton } from '../../components/Fields';
import { Layout } from '../../components/Layout';
import { Pagination } from '../../components/Pagination';
import { RequestTable } from '../../components/RequestTable';
import { listUrl } from '../../format';
import type { PageInfo, RequestFilters, RequestSummary } from '../../types';

interface Props {
  requests: RequestSummary[];
  pagination: PageInfo;
  filters: RequestFilters;
}

export default function Index({ requests, pagination, filters }: Props) {
  const [q, setQ] = useState(filters.q);
  const [processing, setProcessing] = useState(false);

  function search(event: FormEvent) {
    event.preventDefault();
    router.visit(
      listUrl('/approvals', { q: q.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '') }),
      {
        onStart: () => setProcessing(true),
        onFinish: () => setProcessing(false),
      },
    );
  }

  return (
    <Layout title="Approval queue">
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
        <SubmitButton processing={processing} variant="secondary">
          Search
        </SubmitButton>
      </form>
      <RequestTable requests={requests} empty="No submitted requests are waiting for a decision." />
      <Pagination path="/approvals" pagination={pagination} params={{ q: filters.q }} />
    </Layout>
  );
}
