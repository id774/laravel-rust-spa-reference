// resources/js/tests/pages.test.tsx: Tests for the reference pages and shared components.
//
// Description:
// Renders pages with a minimal stand-in for the Inertia React adapter and
// checks role navigation, text-only rendering of untrusted values, the
// state-dependent controls, conflict feedback, and disabling submission
// controls while a submission is pending.
//
// Test:
// npm run test
//
// Requirements:
// Node.js 24.23.0 and npm 11.21.3. Install the locked dependencies with npm ci.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { createElement, useState, type ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import type { Actions, Feedback, Identity, RequestDetail } from '../types';

interface PageState {
  user: Identity | null;
  feedback: Feedback | undefined;
}

const state: PageState = { user: null, feedback: undefined };
const posts: { url: string; data: unknown }[] = [];
let finishPending: (() => void) | null = null;

vi.mock('@inertiajs/react', () => ({
  Link: ({
    href,
    children,
    className,
  }: {
    href: string;
    children: ReactNode;
    className?: string;
  }) => createElement('a', { href, className }, children),
  usePage: () => ({
    props: { auth: { user: state.user } },
    flash: state.feedback === undefined ? {} : { feedback: state.feedback },
  }),
  router: { post: vi.fn(), delete: vi.fn(), visit: vi.fn() },
  useForm: <T extends Record<string, unknown>>(initial: T) => {
    const [data, setDataState] = useState(initial);
    const [processing, setProcessing] = useState(false);
    let transform = (value: T): unknown => value;
    return {
      data,
      errors: {},
      processing,
      setData: (key: keyof T, value: unknown) => setDataState({ ...data, [key]: value }),
      transform: (callback: (value: T) => unknown) => {
        transform = callback;
      },
      reset: vi.fn(),
      post: (url: string) => {
        posts.push({ url, data: transform(data) });
        setProcessing(true);
        finishPending = () => setProcessing(false);
      },
      patch: (url: string) => posts.push({ url, data: transform(data) }),
    };
  },
}));

const { router } = await import('@inertiajs/react');
const { default: Show } = await import('../pages/Requests/Show');
const { default: Create } = await import('../pages/Requests/Create');
const { default: Edit } = await import('../pages/Requests/Edit');
const { default: RequestIndex } = await import('../pages/Requests/Index');
const { default: ApprovalIndex } = await import('../pages/Approvals/Index');
const { default: ErrorPage } = await import('../pages/Error');
const { navigationFor } = await import('../components/Layout');

const owner = { id: '1', name: 'Requester One' };

function detail(overrides: Partial<RequestDetail> = {}): RequestDetail {
  return {
    id: '7',
    title: '<b>Laptop</b>',
    status: 'DRAFT',
    owner,
    revision: '3',
    createdAt: '2026-12-09T10:00:00Z',
    updatedAt: '2026-12-09T10:05:00Z',
    submittedAt: null,
    decidedAt: null,
    description: '<script>alert(1)</script>\nSecond line',
    decision: null,
    attachments: [
      {
        id: '11',
        name: '<img src=x>.pdf',
        mediaType: 'application/pdf',
        size: 2048,
        createdAt: '2026-12-09T10:01:00Z',
        downloadUrl: '/requests/7/attachments/11',
      },
    ],
    ...overrides,
  };
}

const none: Actions = {
  edit: false,
  submit: false,
  addAttachment: false,
  removeAttachment: false,
  approve: false,
  reject: false,
};

beforeEach(() => {
  state.user = {
    id: '1',
    name: 'Requester One',
    email: 'requester@example.test',
    role: 'REQUESTER',
  };
  state.feedback = undefined;
  posts.length = 0;
  finishPending = null;
});

afterEach(cleanup);

describe('navigation', () => {
  it('shows only the navigation links available to each role', () => {
    expect(navigationFor('REQUESTER').map((item) => item.href)).toEqual([
      '/requests',
      '/requests/create',
    ]);
    expect(navigationFor('APPROVER').map((item) => item.href)).toEqual(['/requests', '/approvals']);
    expect(navigationFor('ADMINISTRATOR').map((item) => item.href)).toEqual([
      '/requests',
      '/admin/audit',
    ]);
  });

  it('shows the current role', () => {
    render(<Show request={detail()} actions={none} />);
    expect(screen.getByText('(Requester)')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'New request' })).toBeTruthy();
    expect(screen.queryByRole('link', { name: 'Audit log' })).toBeNull();
  });
});

describe('request detail', () => {
  it('renders untrusted values as text', () => {
    const { container } = render(<Show request={detail()} actions={none} />);
    expect(container.querySelector('script')).toBeNull();
    expect(container.querySelector('main img')).toBeNull();
    expect(container.querySelector('main b')).toBeNull();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('<b>Laptop</b>');
    expect(screen.getByText(/<script>alert\(1\)<\/script>/)).toBeTruthy();
    const download = screen.getByRole('link', { name: '<img src=x>.pdf' });
    expect(download.getAttribute('href')).toBe('/requests/7/attachments/11');
  });

  it('offers only the actions reported by the server', () => {
    render(<Show request={detail()} actions={{ ...none, edit: true, submit: true }} />);
    expect(screen.getByRole('link', { name: 'Edit draft' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Submit for approval' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Approve' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Reject' })).toBeNull();
    expect(screen.queryByLabelText(/Add an attachment/)).toBeNull();
    expect(screen.queryByRole('button', { name: /Remove/ })).toBeNull();
  });

  it('shows decision controls to an approver', () => {
    state.user = { id: '2', name: 'Approver', email: 'approver@example.test', role: 'APPROVER' };
    render(
      <Show
        request={detail({ status: 'SUBMITTED' })}
        actions={{ ...none, approve: true, reject: true }}
      />,
    );
    expect(screen.getByRole('button', { name: 'Approve' })).toBeTruthy();
    expect(screen.getByLabelText('Rejection reason')).toBeTruthy();
  });

  it('sends the loaded revision and disables a pending submission', () => {
    render(<Show request={detail()} actions={{ ...none, submit: true }} />);
    const button = screen.getByRole('button', { name: 'Submit for approval' });
    fireEvent.click(button);
    expect(posts).toEqual([{ url: '/requests/7/submit', data: { revision: '3' } }]);
    expect((button as HTMLButtonElement).disabled).toBe(true);
    act(() => finishPending?.());
    expect((button as HTMLButtonElement).disabled).toBe(false);
  });

  it('shows a decision with its reason as text', () => {
    render(
      <Show
        request={detail({
          status: 'REJECTED',
          decision: {
            actor: { id: '2', name: 'Approver' },
            decidedAt: '2026-12-09T11:00:00Z',
            reason: '<i>Budget</i>',
          },
        })}
        actions={none}
      />,
    );
    expect(screen.getByText('Reason: <i>Budget</i>')).toBeTruthy();
  });

  it('shows conflict feedback with the latest detail link', () => {
    state.feedback = {
      kind: 'conflict',
      message: 'The request changed.',
      reloadUrl: '/requests/7',
    };
    render(<Show request={detail()} actions={none} />);
    expect(screen.getByRole('alert').textContent).toContain('Conflict: The request changed.');
    expect(screen.getByRole('link', { name: 'Load the latest version' }).getAttribute('href')).toBe(
      '/requests/7',
    );
  });

  it('preserves the original filename in an attachment upload', () => {
    const names = ['report"2026".pdf', 'report%222026%22.pdf'];
    const sent: unknown[] = [];
    for (const name of names) {
      cleanup();
      posts.length = 0;
      render(<Show request={detail()} actions={{ ...none, addAttachment: true }} />);
      const file = new File(['%PDF-1.7'], name, { type: 'application/pdf' });
      fireEvent.change(screen.getByLabelText(/Add an attachment/), { target: { files: [file] } });
      fireEvent.submit(screen.getByRole('button', { name: 'Upload' }));
      expect(posts).toHaveLength(1);
      const post = posts[0] as { url: string; data: Record<string, unknown> };
      expect(post.url).toBe('/requests/7/attachments');
      expect(post.data.revision).toBe('3');
      expect(post.data.file).toBe(file);
      expect(post.data.originalName).toBe(name);
      sent.push(post.data.originalName);
    }
    expect(sent).toStrictEqual(names);
    expect(sent[0]).not.toBe(sent[1]);
  });
});

describe('text input limits', () => {
  // U+1F600 is one Unicode scalar value and two UTF-16 code units.
  const text = (count: number) => ` ${'\u{1F600}'.repeat(count)} `;
  const pagination = { page: 1, perPage: 20, total: 0, lastPage: 1 };

  function enter(label: string, value: string) {
    const control = screen.getByLabelText(label) as HTMLInputElement | HTMLTextAreaElement;
    expect(control.hasAttribute('maxlength')).toBe(false);
    fireEvent.change(control, { target: { value } });
    expect(control.value).toBe(value);
  }

  it('accepts server-valid Unicode text without a native length limit', () => {
    render(<Create />);
    enter('Title', text(120));
    enter('Description', text(4000));
    fireEvent.click(screen.getByRole('button', { name: 'Create draft' }));
    expect(posts).toEqual([
      { url: '/requests', data: { title: text(120), description: text(4000) } },
    ]);
    cleanup();

    render(<Edit request={detail()} />);
    enter('Title', text(120));
    enter('Description', text(4000));
    fireEvent.click(screen.getByRole('button', { name: 'Save draft' }));
    expect(posts[1]).toEqual({
      url: '/requests/7',
      data: { title: text(120), description: text(4000), revision: '3' },
    });
    cleanup();

    state.user = { id: '2', name: 'Approver', email: 'approver@example.test', role: 'APPROVER' };
    render(<Show request={detail({ status: 'SUBMITTED' })} actions={{ ...none, reject: true }} />);
    enter('Rejection reason', text(1000));
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(posts[2]).toEqual({
      url: '/requests/7/reject',
      data: { reason: text(1000), revision: '3' },
    });
    cleanup();

    const query = new URLSearchParams({ q: text(120).trim() }).toString();
    render(
      <RequestIndex
        requests={[]}
        pagination={pagination}
        filters={{ q: '', status: null }}
        canCreate={false}
      />,
    );
    enter('Title contains', text(120));
    fireEvent.submit(screen.getByRole('search'));
    expect(vi.mocked(router.visit).mock.lastCall?.[0]).toBe(`/requests?${query}`);
    cleanup();

    render(
      <ApprovalIndex requests={[]} pagination={pagination} filters={{ q: '', status: null }} />,
    );
    enter('Title contains', text(120));
    fireEvent.submit(screen.getByRole('search'));
    expect(vi.mocked(router.visit).mock.lastCall?.[0]).toBe(`/approvals?${query}`);
  });

  it('preserves line feeds and tabs in titles and title filters', () => {
    const title = 'Alpha\nBeta\tGamma';
    render(<Create />);
    expect(screen.getByLabelText('Title').tagName).toBe('TEXTAREA');
    enter('Title', title);
    enter('Description', 'Description');
    fireEvent.click(screen.getByRole('button', { name: 'Create draft' }));
    expect(posts).toStrictEqual([
      { url: '/requests', data: { title, description: 'Description' } },
    ]);
    cleanup();

    render(<Edit request={detail()} />);
    expect(screen.getByLabelText('Title').tagName).toBe('TEXTAREA');
    enter('Title', title);
    fireEvent.click(screen.getByRole('button', { name: 'Save draft' }));
    expect(posts[1]).toStrictEqual({
      url: '/requests/7',
      data: { title, description: detail().description, revision: '3' },
    });
    cleanup();

    const lists: [string, () => ReactNode][] = [
      [
        '/requests',
        () => (
          <RequestIndex
            requests={[]}
            pagination={pagination}
            filters={{ q: '', status: null }}
            canCreate={false}
          />
        ),
      ],
      [
        '/approvals',
        () => (
          <ApprovalIndex requests={[]} pagination={pagination} filters={{ q: '', status: null }} />
        ),
      ],
    ];
    for (const [path, page] of lists) {
      const searches: [string, string][] = [
        [title, title],
        [`  ${title} \t`, title],
        ['\u{FEFF}Alpha', '\u{FEFF}Alpha'],
        ['\u{0085}Alpha\u{0085}', 'Alpha'],
      ];
      for (const [value, expected] of searches) {
        render(page());
        expect(screen.getByLabelText('Title contains').tagName).toBe('TEXTAREA');
        enter('Title contains', value);
        fireEvent.submit(screen.getByRole('search'));
        const url = String(vi.mocked(router.visit).mock.lastCall?.[0]);
        const [base, search = ''] = url.split('?');
        expect(base).toBe(path);
        expect(new URLSearchParams(search).get('q')).toBe(expected);
        cleanup();
      }

      // A search of whitespace alone omits the title filter.
      render(page());
      enter('Title contains', ' \t\n ');
      fireEvent.submit(screen.getByRole('search'));
      expect(vi.mocked(router.visit).mock.lastCall?.[0]).toBe(path);
      cleanup();
    }
  });
});

describe('draft editing', () => {
  it('keeps_the_edit_revision_when_page_properties_refresh', () => {
    const original = detail({
      revision: '3',
      title: 'Original title',
      description: 'Original description',
    });
    const refreshed = detail({
      revision: '4',
      title: 'Remote title',
      description: 'Remote description',
    });
    const title = () => screen.getByLabelText('Title') as HTMLTextAreaElement;
    const description = () => screen.getByLabelText('Description') as HTMLTextAreaElement;
    const save = () => fireEvent.click(screen.getByRole('button', { name: 'Save draft' }));

    const { rerender } = render(<Edit request={original} />);
    fireEvent.change(title(), { target: { value: 'Local title' } });
    fireEvent.change(description(), { target: { value: '' } });
    save();
    expect(posts[0]).toStrictEqual({
      url: '/requests/7',
      data: { title: 'Local title', description: '', revision: '3' },
    });

    // New page properties after a validation redirect keep the form state.
    rerender(<Edit request={refreshed} />);
    expect(title().value).toBe('Local title');
    expect(description().value).toBe('');
    fireEvent.change(description(), { target: { value: 'Corrected description' } });
    save();
    expect(posts[1]).toStrictEqual({
      url: '/requests/7',
      data: { title: 'Local title', description: 'Corrected description', revision: '3' },
    });
    cleanup();

    // A freshly opened edit page starts from the latest request.
    render(<Edit request={refreshed} />);
    expect(title().value).toBe('Remote title');
    fireEvent.change(title(), { target: { value: 'Fresh title' } });
    save();
    expect(posts[2]).toStrictEqual({
      url: '/requests/7',
      data: { title: 'Fresh title', description: 'Remote description', revision: '4' },
    });
  });
});

describe('error page', () => {
  it('shows the status, message, and correlation identifier', () => {
    render(<ErrorPage status={503} message="Storage is unavailable." correlationId="abc-123" />);
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Error 503');
    expect(screen.getByText('Storage is unavailable.')).toBeTruthy();
    expect(screen.getByText('abc-123')).toBeTruthy();
  });
});
