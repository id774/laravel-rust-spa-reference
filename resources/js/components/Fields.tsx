// resources/js/components/Fields.tsx: Labelled form controls with validation messages.
//
// Description:
// Provides text input, text area, field error, and submit button components
// with accessible names and associated error descriptions.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import type { ReactNode } from 'react';

export function FieldError({ id, message }: { id: string; message: string | undefined }) {
  if (message === undefined) {
    return null;
  }
  return (
    <p id={id} className="mt-1 text-sm text-red-800">
      Error: {message}
    </p>
  );
}

interface FieldProps {
  name: string;
  label: string;
  value: string;
  error: string | undefined;
  onChange: (value: string) => void;
}

export function TextField({
  name,
  label,
  value,
  error,
  onChange,
  type = 'text',
  autoComplete,
  maxLength,
}: FieldProps & { type?: string; autoComplete?: string; maxLength?: number }) {
  const errorId = `${name}-error`;
  return (
    <div className="mb-4">
      <label htmlFor={name} className="mb-1 block font-medium">
        {label}
      </label>
      <input
        id={name}
        name={name}
        type={type}
        value={value}
        autoComplete={autoComplete}
        maxLength={maxLength}
        aria-invalid={error !== undefined}
        aria-describedby={error !== undefined ? errorId : undefined}
        onChange={(event) => onChange(event.target.value)}
        className="w-full rounded border border-slate-500 px-2 py-1"
      />
      <FieldError id={errorId} message={error} />
    </div>
  );
}

export function TextAreaField({
  name,
  label,
  value,
  error,
  onChange,
  maxLength,
  rows = 6,
}: FieldProps & { maxLength?: number; rows?: number }) {
  const errorId = `${name}-error`;
  return (
    <div className="mb-4">
      <label htmlFor={name} className="mb-1 block font-medium">
        {label}
      </label>
      <textarea
        id={name}
        name={name}
        value={value}
        rows={rows}
        maxLength={maxLength}
        aria-invalid={error !== undefined}
        aria-describedby={error !== undefined ? errorId : undefined}
        onChange={(event) => onChange(event.target.value)}
        className="w-full rounded border border-slate-500 px-2 py-1"
      />
      <FieldError id={errorId} message={error} />
    </div>
  );
}

export function SubmitButton({
  processing,
  children,
  variant = 'primary',
}: {
  processing: boolean;
  children: ReactNode;
  variant?: 'primary' | 'secondary' | 'danger';
}) {
  const colors = {
    primary: 'bg-blue-800 text-white',
    secondary: 'border border-slate-600 bg-white text-slate-900',
    danger: 'bg-red-800 text-white',
  }[variant];
  return (
    <button
      type="submit"
      disabled={processing}
      aria-busy={processing}
      className={`rounded px-3 py-1 disabled:opacity-60 ${colors}`}
    >
      {children}
    </button>
  );
}
