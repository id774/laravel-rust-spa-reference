// resources/js/components/Layout.tsx: Shared page layout with role navigation.
//
// Description:
// Renders the application header, the signed-in identity and role, the
// navigation that corresponds to that role, the sign-out action, and one-time
// operation feedback.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { Link, router, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { Role } from '../types';
import { FeedbackBanner } from './FeedbackBanner';

const ROLE_LABELS: Record<Role, string> = {
  REQUESTER: 'Requester',
  APPROVER: 'Approver',
  ADMINISTRATOR: 'Administrator',
};

interface NavItem {
  href: string;
  label: string;
}

export function navigationFor(role: Role): NavItem[] {
  switch (role) {
    case 'REQUESTER':
      return [
        { href: '/requests', label: 'My requests' },
        { href: '/requests/create', label: 'New request' },
      ];
    case 'APPROVER':
      return [
        { href: '/requests', label: 'Requests' },
        { href: '/approvals', label: 'Approval queue' },
      ];
    case 'ADMINISTRATOR':
      return [
        { href: '/requests', label: 'Requests' },
        { href: '/admin/audit', label: 'Audit log' },
      ];
  }
}

export function Layout({ title, children }: { title: string; children: ReactNode }) {
  const page = usePage();
  const user = page.props.auth.user;
  const feedback = page.flash.feedback;

  return (
    <div className="min-h-screen bg-slate-50 text-slate-900">
      <header className="border-b border-slate-300 bg-white">
        <div className="mx-auto flex max-w-5xl flex-wrap items-center gap-4 px-4 py-3">
          <span className="font-semibold">Request Approval Reference</span>
          {user !== null && (
            <>
              <nav aria-label="Main" className="flex flex-wrap gap-3">
                {navigationFor(user.role).map((item) => (
                  <Link key={item.href} href={item.href} className="text-blue-800 underline">
                    {item.label}
                  </Link>
                ))}
              </nav>
              <div className="ml-auto flex items-center gap-3 text-sm">
                <span>
                  {user.name} <span className="text-slate-700">({ROLE_LABELS[user.role]})</span>
                </span>
                <button
                  type="button"
                  className="rounded border border-slate-500 px-2 py-1"
                  onClick={() => router.post('/logout')}
                >
                  Sign out
                </button>
              </div>
            </>
          )}
        </div>
      </header>
      <main className="mx-auto max-w-5xl px-4 py-6">
        <h1 className="mb-4 text-2xl font-semibold">{title}</h1>
        {feedback !== undefined && <FeedbackBanner feedback={feedback} />}
        {children}
      </main>
    </div>
  );
}
