// resources/js/pages/Requests/Show.tsx: Request detail page.
//
// Description:
// Shows a request, its decision, and its attachments, and offers the actions
// that the server reports for the caller. Every operation that changes the
// request sends the revision received when the page was loaded. Untrusted
// content is displayed as plain text.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Link, router, useForm } from '@inertiajs/react';
import { useRef, useState, type FormEvent } from 'react';

import { FieldError, SubmitButton, TextAreaField } from '../../components/Fields';
import { Layout } from '../../components/Layout';
import { formatSize, formatTime } from '../../format';
import type { Actions, Attachment, RequestDetail } from '../../types';

interface Props {
  request: RequestDetail;
  actions: Actions;
}

export default function Show({ request, actions }: Props) {
  return (
    <Layout title={request.title}>
      <dl className="mb-6 grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
        <dt className="font-medium">State</dt>
        <dd>{request.status}</dd>
        <dt className="font-medium">Owner</dt>
        <dd>{request.owner.name}</dd>
        <dt className="font-medium">Created</dt>
        <dd>{formatTime(request.createdAt)}</dd>
        <dt className="font-medium">Updated</dt>
        <dd>{formatTime(request.updatedAt)}</dd>
        <dt className="font-medium">Submitted</dt>
        <dd>{formatTime(request.submittedAt)}</dd>
        <dt className="font-medium">Revision</dt>
        <dd>{request.revision}</dd>
      </dl>

      <section aria-labelledby="description-heading" className="mb-6">
        <h2 id="description-heading" className="mb-2 text-lg font-semibold">
          Description
        </h2>
        <p className="whitespace-pre-wrap break-words">{request.description}</p>
      </section>

      {request.decision !== null && (
        <section aria-labelledby="decision-heading" className="mb-6">
          <h2 id="decision-heading" className="mb-2 text-lg font-semibold">
            Decision
          </h2>
          <p>
            {request.status} by {request.decision.actor.name} at{' '}
            {formatTime(request.decision.decidedAt)}
          </p>
          {request.decision.reason !== null && (
            <p className="mt-1 whitespace-pre-wrap break-words">
              Reason: {request.decision.reason}
            </p>
          )}
        </section>
      )}

      <Attachments request={request} actions={actions} />

      <section aria-labelledby="actions-heading" className="flex flex-wrap gap-4">
        <h2 id="actions-heading" className="sr-only">
          Actions
        </h2>
        {actions.edit && (
          <Link
            href={`/requests/${request.id}/edit`}
            className="rounded border border-slate-600 px-3 py-1"
          >
            Edit draft
          </Link>
        )}
        {actions.submit && (
          <RevisionAction
            url={`/requests/${request.id}/submit`}
            revision={request.revision}
            label="Submit for approval"
          />
        )}
        {actions.approve && (
          <RevisionAction
            url={`/requests/${request.id}/approve`}
            revision={request.revision}
            label="Approve"
          />
        )}
      </section>
      {actions.reject && <RejectForm request={request} />}
    </Layout>
  );
}

function RevisionAction({
  url,
  revision,
  label,
}: {
  url: string;
  revision: string;
  label: string;
}) {
  const form = useForm({ revision });

  function submit(event: FormEvent) {
    event.preventDefault();
    form.transform(() => ({ revision }));
    form.post(url);
  }

  return (
    <form onSubmit={submit}>
      <SubmitButton processing={form.processing}>{label}</SubmitButton>
      <FieldError id={`${label}-revision-error`} message={form.errors.revision} />
    </form>
  );
}

function RejectForm({ request }: { request: RequestDetail }) {
  const form = useForm({ reason: '' });

  function submit(event: FormEvent) {
    event.preventDefault();
    form.transform((data) => ({ ...data, revision: request.revision }));
    form.post(`/requests/${request.id}/reject`);
  }

  return (
    <form onSubmit={submit} className="mt-6 max-w-2xl" noValidate>
      <TextAreaField
        name="reason"
        label="Rejection reason"
        value={form.data.reason}
        error={form.errors.reason}
        onChange={(value) => form.setData('reason', value)}
      />
      <SubmitButton processing={form.processing} variant="danger">
        Reject
      </SubmitButton>
    </form>
  );
}

function Attachments({ request, actions }: Props) {
  return (
    <section aria-labelledby="attachments-heading" className="mb-6">
      <h2 id="attachments-heading" className="mb-2 text-lg font-semibold">
        Attachments
      </h2>
      {request.attachments.length === 0 ? (
        <p>No attachments.</p>
      ) : (
        <ul className="mb-3">
          {request.attachments.map((attachment) => (
            <AttachmentItem
              key={attachment.id}
              attachment={attachment}
              revision={request.revision}
              requestId={request.id}
              removable={actions.removeAttachment}
            />
          ))}
        </ul>
      )}
      {actions.addAttachment && <UploadForm request={request} />}
    </section>
  );
}

function AttachmentItem({
  attachment,
  revision,
  requestId,
  removable,
}: {
  attachment: Attachment;
  revision: string;
  requestId: string;
  removable: boolean;
}) {
  const [processing, setProcessing] = useState(false);

  function remove(event: FormEvent) {
    event.preventDefault();
    router.delete(`/requests/${requestId}/attachments/${attachment.id}`, {
      data: { revision },
      onStart: () => setProcessing(true),
      onFinish: () => setProcessing(false),
    });
  }

  return (
    <li className="mb-1 flex flex-wrap items-center gap-3">
      <a href={attachment.downloadUrl} className="text-blue-800 underline">
        {attachment.name}
      </a>
      <span className="text-sm text-slate-700">
        {attachment.mediaType}, {formatSize(attachment.size)}, added{' '}
        {formatTime(attachment.createdAt)}
      </span>
      {removable && (
        <form onSubmit={remove}>
          <button
            type="submit"
            disabled={processing}
            aria-label={`Remove ${attachment.name}`}
            className="rounded border border-red-800 px-2 py-0.5 text-sm text-red-800 disabled:opacity-60"
          >
            Remove
          </button>
        </form>
      )}
    </li>
  );
}

function UploadForm({ request }: { request: RequestDetail }) {
  const form = useForm<{ file: File | null }>({ file: null });
  const input = useRef<HTMLInputElement>(null);

  function clearFile() {
    form.setData('file', null);
    if (input.current !== null) {
      input.current.value = '';
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    form.transform((data) => ({
      ...data,
      revision: request.revision,
      ...(data.file === null ? {} : { originalName: data.file.name }),
    }));
    form.post(`/requests/${request.id}/attachments`, {
      forceFormData: true,
      onFinish: clearFile,
    });
  }

  return (
    <form onSubmit={submit} className="flex flex-wrap items-end gap-3" noValidate>
      <div>
        <label htmlFor="file" className="block font-medium">
          Add an attachment (PDF, PNG, or JPEG, at most 10 MiB)
        </label>
        <input
          id="file"
          ref={input}
          name="file"
          type="file"
          accept=".pdf,.png,.jpg,.jpeg,application/pdf,image/png,image/jpeg"
          aria-invalid={form.errors.file !== undefined}
          aria-describedby={form.errors.file !== undefined ? 'file-error' : undefined}
          onChange={(event) => form.setData('file', event.target.files?.[0] ?? null)}
        />
        <FieldError id="file-error" message={form.errors.file} />
      </div>
      <SubmitButton processing={form.processing} variant="secondary">
        Upload
      </SubmitButton>
    </form>
  );
}
