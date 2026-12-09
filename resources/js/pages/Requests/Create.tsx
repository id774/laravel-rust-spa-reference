// resources/js/pages/Requests/Create.tsx: Draft creation page.
//
// Description:
// Lets a requester create a draft request with a title and description.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { useForm } from '@inertiajs/react';

import { Layout } from '../../components/Layout';
import { RequestForm } from '../../components/RequestForm';

export default function Create() {
  const form = useForm({ title: '', description: '' });

  return (
    <Layout title="New request">
      <RequestForm
        data={form.data}
        errors={form.errors}
        processing={form.processing}
        submitLabel="Create draft"
        onChange={(field, value) => form.setData(field, value)}
        onSubmit={() => form.post('/requests')}
      />
    </Layout>
  );
}
