// resources/js/components/RequestForm.tsx: Draft request form.
//
// Description:
// Edits the title and description of a draft request. The caller supplies the
// submit action so the same form can be used to create and edit a draft.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import type { FormEvent } from 'react';

import { SubmitButton, TextAreaField, TextField } from './Fields';

interface Props {
  data: { title: string; description: string };
  errors: Partial<Record<'title' | 'description' | 'revision', string>>;
  processing: boolean;
  submitLabel: string;
  onChange: (field: 'title' | 'description', value: string) => void;
  onSubmit: () => void;
}

export function RequestForm({ data, errors, processing, submitLabel, onChange, onSubmit }: Props) {
  function submit(event: FormEvent) {
    event.preventDefault();
    onSubmit();
  }

  return (
    <form onSubmit={submit} className="max-w-2xl" noValidate>
      <TextField
        name="title"
        label="Title"
        value={data.title}
        maxLength={120}
        error={errors.title}
        onChange={(value) => onChange('title', value)}
      />
      <TextAreaField
        name="description"
        label="Description"
        value={data.description}
        maxLength={4000}
        error={errors.description}
        onChange={(value) => onChange('description', value)}
      />
      {errors.revision !== undefined && (
        <p className="mb-2 text-sm text-red-800">Error: {errors.revision}</p>
      )}
      <SubmitButton processing={processing}>{submitLabel}</SubmitButton>
    </form>
  );
}
