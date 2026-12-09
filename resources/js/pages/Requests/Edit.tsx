// resources/js/pages/Requests/Edit.tsx: Draft editing page.
//
// Description:
// Lets the owner edit a draft request. The revision loaded with the page is
// sent with the change so that a stale edit is reported as a conflict.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Link, useForm } from '@inertiajs/react';

import { Layout } from '../../components/Layout';
import { RequestForm } from '../../components/RequestForm';
import type { RequestDetail } from '../../types';

export default function Edit({ request }: { request: RequestDetail }) {
  const form = useForm({ title: request.title, description: request.description });

  function save() {
    form.transform((data) => ({ ...data, revision: request.revision }));
    form.patch(`/requests/${request.id}`);
  }

  return (
    <Layout title="Edit draft">
      <p className="mb-4">
        <Link href={`/requests/${request.id}`} className="text-blue-800 underline">
          Back to the request
        </Link>
      </p>
      <RequestForm
        data={form.data}
        errors={form.errors}
        processing={form.processing}
        submitLabel="Save draft"
        onChange={(field, value) => form.setData(field, value)}
        onSubmit={save}
      />
    </Layout>
  );
}
