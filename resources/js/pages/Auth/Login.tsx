// resources/js/pages/Auth/Login.tsx: Sign-in page.
//
// Description:
// Collects the email address and password and submits them to the sign-in
// action. The password is cleared after every attempt.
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
import type { FormEvent } from 'react';

import { SubmitButton, TextField } from '../../components/Fields';
import { Layout } from '../../components/Layout';

export default function Login() {
  const form = useForm({ email: '', password: '' });

  function submit(event: FormEvent) {
    event.preventDefault();
    form.post('/login', { onFinish: () => form.reset('password') });
  }

  return (
    <Layout title="Sign in">
      <form onSubmit={submit} className="max-w-md" noValidate>
        <TextField
          name="email"
          label="Email address"
          type="email"
          autoComplete="username"
          value={form.data.email}
          error={form.errors.email}
          onChange={(value) => form.setData('email', value)}
        />
        <TextField
          name="password"
          label="Password"
          type="password"
          autoComplete="current-password"
          value={form.data.password}
          error={form.errors.password}
          onChange={(value) => form.setData('password', value)}
        />
        <SubmitButton processing={form.processing}>Sign in</SubmitButton>
      </form>
    </Layout>
  );
}
