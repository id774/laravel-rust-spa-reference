# User guide

How to use the running request and approval application, by role. To start the
local demo, see [`GETTING_STARTED.md`](GETTING_STARTED.md).

The application records a request with a title, description, attachments, and
its current lifecycle state. Each request follows this workflow:

```text
DRAFT -> SUBMITTED -> APPROVED
                   \-> REJECTED
```

Approval and rejection are terminal decisions. A submitted or decided request
is not an editable draft.

## 1. Roles, sign in, and sign out

| Role | Read access | Actions |
| --- | --- | --- |
| Requester | Own requests, including drafts | Create, edit, attach, remove attachments, and submit own drafts. |
| Approver | Submitted and decided requests | Review and decide eligible submitted requests owned by another account. |
| Administrator | All requests and the audit log | Inspect records and download readable attachments. |

An account has one stored role. The navigation and actions correspond to the
signed-in account. Account provisioning is an operator task, rather than a
browser registration or administration feature.

Open the application URL and enter your email address and password on the
**Sign in** page. In the local demo, use one of the fixed sample accounts
listed in the getting-started guide. In deployment, use the credentials
provided by the operator. Successful sign-in opens **Requests**.

The header shows your name and role. Select **Sign out** before switching
accounts or leaving a shared device. An inactive session expires after 120
minutes. If the session expires, sign in again and inspect the current record
before repeating an operation.

Invalid credentials produce a generic error. Repeated failures can cause a
temporary rate limit. Wait for the indicated retry period before trying again.
The limiter is shared across application processes for the same normalized
email and client address. It replenishes one attempt every twelve seconds up
to five, rather than granting a new full quota at a fixed minute boundary.

## 2. Requester guide

### 2.1 My requests

Select **My requests** to view requests belonging to your account. The page
is titled **Requests**. Use **Title contains** and **State**, then **Search**,
to narrow the list. Select a request to view its details. The list shows the
current state, owner, and update information. Lists use pages of up to 20
records. The newest updates appear first.

### 2.2 Create a request

Select **New request** in the header, or **Create a new request** on the list.
Enter a nonempty title and description and select **Create draft**. The title
accepts up to 120 characters and the description up to 4,000 characters after
trimming surrounding whitespace. The new request opens in `DRAFT` with
revision 1. Creation is saved before the detail page displays success.

### 2.3 Edit a draft

Open your draft and select **Edit draft**. Change the title or description,
then select **Save draft**. The revision advances when the update succeeds.
Your attachments remain associated with the request. Other accounts' requests
and submitted or decided requests cannot be edited by the Requester.

### 2.4 Submit for approval

Review the title, description, and any attachments, then select
**Submit for approval**. The state changes to `SUBMITTED`. The request is no
longer editable and attachment changes are no longer available. A durable
notification intent is created for each required Approver as part of the
submission transaction. Mail is sent asynchronously.

You can return to the detail page to inspect the current state and the final
decision. If rejected, the stored rejection reason appears with the decision.
No reopening or resubmission of a terminal request is provided.

## 3. Attachments

You can add or remove attachments only while a draft belongs to your account.
To add one, open the detail page, select a file under **Add an attachment**,
and select **Upload**. Repeat the operation for additional files.

| Property | Accepted value |
| --- | --- |
| Formats | PDF, PNG, or JPEG |
| Extensions | `.pdf`, `.png`, `.jpg`, `.jpeg`, case-insensitive |
| File size | 1 byte through 10 MiB |
| File name | Up to 255 Unicode characters, without control characters or path separators |

The application checks the file signature as well as the selected format.
These checks identify the file format rather than scan for malware. Select
only files that are appropriate to share with the authorized request readers.
The complete multipart upload request is limited to 12 MiB.

The attachment list shows the name, media type, size, and added time. Select
the file name to download it. Downloads are available only to users allowed
to read the parent request. The server sends the file as a download rather
than exposing a public storage URL.

Select **Remove** next to an attachment on an editable draft to remove it.
The record becomes inaccessible after the removal commits, and physical
cleanup can finish later. Attachment additions and removals advance the
request revision and create audit records.

If upload validation fails, select the file again after correcting the issue.
If a storage operation fails, inspect the current detail page before trying
again. Do not assume a successful change from a network interruption alone.

## 4. Approver guide

### 4.1 Approval queue

Select **Approval queue** to view submitted requests awaiting your decision.
The queue is ordered by submission time, with the oldest first. Use the title
search to narrow the list. Drafts and terminal requests are absent from the
queue. The **Requests** list also allows review of submitted and decided
requests within your readable collection.

### 4.2 Review and decide

Open a submitted request. Read the title and description, inspect its current
state, and download attachments as needed. Select **Approve** to approve the
request, or enter a nonempty **Rejection reason** and select **Reject**. The
reason accepts up to 1,000 characters after trimming surrounding whitespace.
A completed decision records the actor, decision time, state, and rejection
reason when applicable. The request advances one revision and the decision
is recorded in the audit history.

Once a decision succeeds, the request leaves the approval queue. The Requester
can see the outcome on the detail page and receives an asynchronous decision
notification. The Approver cannot edit another account's request contents or
attachments.

If another Approver has already made a decision, the application presents the
current state with conflict feedback. Inspect that state instead of repeating
the original operation.

## 5. Administrator guide

Select **Requests** to inspect all requests, including drafts and terminal
states. The Administrator has read access rather than workflow or attachment
mutation permissions. Use the filters to locate the appropriate record and
open its detail page.

Select **Audit log** to view the committed business history. Enter a valid
**Request ID** and select **Filter** to restrict the entries to one request.
Clear the field to return to the complete authorized audit list. The table
shows time, request, actor, operation, state transition, revision, and changes.
Select a request ID to open its detail page. Audit entries appear newest
first. The audit history records business changes, not every read or
operational log event. Administrators cannot edit or delete the audit records
through the browser.

## 6. Notifications and reminders

| Event | Recipient | Meaning |
| --- | --- | --- |
| Submission | Required Approver accounts | A request awaits a decision. |
| Approval | Requester | The request was approved. |
| Rejection | Requester | The request was rejected, with the reason. |
| First reminder | Required Approver accounts | The submitted request has reached the reminder waiting period. |

Mail delivery is separate from the successful business change. A temporary
mail failure does not undo a submission or decision. A message contains a
link to the authorized detail page and does not include uploaded files.

In deployment, the default waiting period for a reminder is 24 hours. In the
local demo, it is 60 seconds. The scheduler checks once per minute, and the
worker handles delivery. The delay is therefore not an exact delivery time.
The scheduler records only one first reminder occurrence per request and
recipient. A decision cancels pending reminders. A delivery that has already
started may finish after the decision. A failed reminder remains failed until
an operator explicitly retries it, at which point the application cancels it
if the request is no longer submitted.

For the local demo, use `./scripts/demo.sh deliveries` from the repository
root to inspect captured sample messages. Operators can inspect durable
notification states as described in [`OPERATIONS.md`](OPERATIONS.md).

## 7. Demo tutorial

The full three-role walkthrough in
[`GETTING_STARTED.md`](GETTING_STARTED.md#4-milestone-1-local-demo) covers an
approved request, a rejected request, and a third request left submitted until
a reminder is captured. It also checks read-only access, audit history, and
persistence across stop and restart. Follow that walkthrough using invented
sample data to learn the application without sending real email.

## 8. When something goes wrong

| Situation | What to do |
| --- | --- |
| Field validation error | Correct the indicated field and submit again. Re-enter a password or reselect a file when needed. |
| Sign-in rate limit | Wait for the retry period and try again. |
| Session expired | Sign in again and inspect the current record. |
| Access denied or record not found | Check the signed-in role and the request you intended to open. |
| Conflict feedback | Open or reload the latest authorized detail page. Review the revision and state before choosing another operation. |
| Upload too large | Choose a permitted file within the size limit. |
| Storage or unexpected failure | Inspect the current record and contact the operator with the correlation identifier if one is displayed. |

A conflict or interrupted response is not a confirmation that your original
change succeeded. The application does not automatically replay mutations.
The current persisted request state and revision determine which actions are
available. Do not include passwords, session cookies, or private file contents
in a support report.
