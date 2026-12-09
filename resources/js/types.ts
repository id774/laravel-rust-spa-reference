// resources/js/types.ts: Types of the data sent to the browser for the
// reference pages.
//
// Description:
// Declares the camelCase page property types that the server sends, and
// registers the shared properties and flash data with Inertia's type
// configuration. IDs and revisions are decimal strings.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

export type Role = 'REQUESTER' | 'APPROVER' | 'ADMINISTRATOR';
export type Status = 'DRAFT' | 'SUBMITTED' | 'APPROVED' | 'REJECTED';

export const STATUSES: readonly Status[] = ['DRAFT', 'SUBMITTED', 'APPROVED', 'REJECTED'];

export interface Identity {
  id: string;
  name: string;
  email: string;
  role: Role;
}

export interface Actor {
  id: string;
  name: string;
}

export interface RequestSummary {
  id: string;
  title: string;
  status: Status;
  owner: Actor;
  revision: string;
  createdAt: string;
  updatedAt: string;
  submittedAt: string | null;
  decidedAt: string | null;
}

export interface Decision {
  actor: Actor;
  decidedAt: string;
  reason: string | null;
}

export interface Attachment {
  id: string;
  name: string;
  mediaType: string;
  size: number;
  createdAt: string;
  downloadUrl: string;
}

export interface RequestDetail extends RequestSummary {
  description: string;
  decision: Decision | null;
  attachments: Attachment[];
}

export interface Actions {
  edit: boolean;
  submit: boolean;
  addAttachment: boolean;
  removeAttachment: boolean;
  approve: boolean;
  reject: boolean;
}

export interface PageInfo {
  page: number;
  perPage: number;
  total: number;
  lastPage: number;
}

export interface RequestFilters {
  q: string;
  status: Status | null;
}

export interface AuditEntry {
  id: string;
  requestId: string;
  actor: Actor;
  operation: string;
  occurredAt: string;
  revision: string;
  fromStatus: Status | null;
  toStatus: Status | null;
  changes: unknown;
}

export interface Feedback {
  kind: 'success' | 'conflict' | 'error';
  message: string;
  reloadUrl: string | null;
}

declare module '@inertiajs/core' {
  export interface InertiaConfig {
    errorValueType: string;
    flashDataType: {
      feedback?: Feedback;
    };
    sharedPageProps: {
      auth: { user: Identity | null };
    };
  }
}
