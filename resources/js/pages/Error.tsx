// resources/js/pages/Error.tsx: Safe error page.
//
// Description:
// Shows the HTTP status, a safe message, and the correlation identifier for
// server failures, with a link back to the request list.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Layout } from '../components/Layout';

interface Props {
  status: number;
  message: string;
  correlationId: string | null;
}

export default function ErrorPage({ status, message, correlationId }: Props) {
  return (
    <Layout title={`Error ${status}`}>
      <div role="alert">
        <p className="mb-2">{message}</p>
        {correlationId !== null && (
          <p className="mb-2 text-sm">
            Correlation ID: <code>{correlationId}</code>
          </p>
        )}
      </div>
      <p>
        <a href="/requests" className="text-blue-800 underline">
          Return to the request list
        </a>
      </p>
    </Layout>
  );
}
