# Policy: implementation and maintenance rules

This document defines the repository-wide implementation and maintenance rules
for `laravel-rust-spa-reference`.

The policy is intentionally organized in three layers.

- Section 0 states the governing principle that constrains every later rule.
- Section 1 states general policy that remains meaningful independently of this
  repository's product, domain, language, framework, cloud, and layout.
- Section 2 specializes those principles for `laravel-rust-spa-reference`.

Sections 0 and 1 are repository-independent policy principles. They are not a
template whose wording overrides repository-specific requirements. Section 2
contains the rules that follow from this repository's actual purpose,
requirements, architecture, operating model, compatibility commitments, and
release model.

This document stands on its own. It is the whole implementation policy of this
repository, and no rule here is completed by a document kept somewhere else. A
subject it does not cover is a gap in this document, to be filled here rather
than looked up elsewhere.

Where a rule is common across repositories, the rule is stated here. Where a
rule exists because of this repository, that specialization is stated in
Section 2.

## 0. Governing Principle

**Simplicity is robustness.**

This is the governing principle for every rule below. It does not authorize
dropping required behavior, compatibility, security, safety, documentation, or
validation. It requires satisfying those requirements with no more complexity
than the actual problem justifies.

Complexity is itself a source of failure, compatibility risk, operational risk,
security risk, and maintenance cost. Do not add a branch, state variable,
helper, abstraction, dependency, network boundary, retry, fallback, validation,
configuration state, or framework unless the specification requires it or it
addresses a realistic failure mode with meaningful consequence.

Do not re-check a condition already guaranteed by a preceding successful
operation or an established invariant. Do not create a layer merely to resemble
a possible future architecture.

When two designs satisfy the same requirements, choose the one with less
control flow, less state, fewer dependencies, fewer side effects, fewer moving
parts, and fewer operational assumptions. Simplicity is judged by the number of
necessary concepts and behaviors, not by line count alone.

**Write in natural English.**

All English text must follow standard English grammar, usage, and idiom.
Write clear, natural sentences that readers can understand without relying
on conventions or shorthand specific to programmers. Use technical terms
where necessary, but avoid unnatural phrasing, unnecessary metaphors,
personification, and excessive abbreviation.

Do not use semicolons in prose. Use separate sentences or restructure the
sentence instead. Semicolons are permitted only when required by programming
language syntax, machine-readable formats, or other unavoidable requirements,
such as preserving a verbatim quotation. Stylistic preference alone does not
justify their use.

This principle applies to all English text, including source code comments,
docstrings, help text, diagnostic messages, log messages, documentation,
commit messages, pull request titles and descriptions, and version histories.

## 1. General Policy

### 1.1 Purpose and Scope

This section defines implementation and maintenance rules that remain meaningful
independently of a particular product, domain, language, platform, release
model, or repository layout.

The rules apply when the stated scope of a change reaches the behavior or
structure they govern. They do not, by themselves, authorize revisiting
unrelated existing content.

A repository's concrete purpose, architecture, compatibility commitments,
domain contracts, runtime topology, release model, and other repository-specific
requirements belong in its repository-specific policy or another authoritative
document.

### 1.2 Decision Priorities and Maintainer Judgment

Where more than one choice satisfies the stated purpose, judge the alternatives
in this order:

1. Preserve the stated scope and the intended, valid observable behavior that
   the change was not asked to alter.
2. Preserve security, safety, and privacy: do not destroy, overwrite, expose,
   publish, or broaden access to anything the change was not asked to touch.
3. Preserve the applicable specification and source-of-truth boundaries.
4. Prefer the simpler implementation with fewer dependencies, moving parts,
   side effects, states, and operational assumptions.

Where the applicable specifications and local documentation leave more than one
valid choice, an explicit maintainer decision settles that choice. A generic
best practice, a convention from another repository, a newer technique, or an
automated tool's preference does not override that decision.

### 1.3 Wording Strength

Use `must`, `always`, and `never` only for invariants that admit no reasonable
exception. Express preferences and situational decisions with `prefer`,
`should`, or other qualified wording.

Do not apply a rule literally where doing so would defeat the repository's
stated purpose, intended behavior, compatibility, safety, or approved change
scope.

Where the applicable specifications and policy leave a legitimate choice
open, an explicit maintainer decision governs that choice. General
conventions do not override it.

Where a lower-level wording and a higher-level policy purpose conflict, follow
the higher-level purpose and correct the lower-level wording.

This is not a formal MUST/SHOULD/MAY taxonomy.

### 1.4 Change Discipline and Observable Behavior

A change touches only what its stated purpose requires. Unrelated refactoring,
reformatting, modernization, cleanup, renaming, dependency work, feature work,
or documentation rewriting does not ride along with it, even when it would be a
reasonable change on its own.

Documentation work, policy work, review, diagnostics, cleanup, or another
task whose stated scope does not include an implementation change must not
expand into one merely because an improvement opportunity is discovered.

Before changing established behavior, weigh the probability and impact of the
failure being prevented against the added complexity, new failure modes,
compatibility risk, operational cost, maintenance cost, and rollback cost.

A safety-motivated change is not automatically justified by Safety having
priority over Efficiency. Added complexity can itself create new failure
modes, compatibility risk, operational risk, and maintenance cost. Evaluate
the proposed change as a whole.

Behavior that has operated reliably over time is evidence and has value of
its own. Do not refactor established infrastructure merely because another
design appears cleaner, more modern, or more defensive.

An implementation change is made only when that change has been explicitly
chosen as part of the work being performed. Before deployment, validate it in
the supported and representative environments affected by the change. A
successful check in one convenient environment is not sufficient evidence for
a change whose compatibility risk extends to other supported environments.

When the task does not require a behavior change, preserve the intended and
valid existing observable behavior of the affected content. That includes, as
applicable, control flow, processing order, continuation after failure, side
effects, output, exit status, options, defaults, configuration semantics,
persistent state, API behavior, file layout, generated results, and deployment
behavior.

A clear defect is not protected merely because current code exhibits it.
Correct it when correcting that defect is part of the stated purpose. Finding a
defect while doing unrelated work does not by itself add its correction to the
current scope.

When an authorized implementation change alters behavior or an interface that
the repository documents, update the directly affected documentation or
specification in the same coherent change. That requirement does not authorize
unrelated documentation cleanup.

The implementation is the primary evidence of what currently happens. It is
not, by itself, proof that the current behavior is the intended specification.

When implementation and documentation disagree, compare the implementation,
documented interface, component header, history, existing design, and
maintenance intent. If the implementation contains a regression, do not adopt
that regression as the specification merely because it is present in the
current code.

Changing documentation does not silently change executable behavior. If a
document and implementation disagree, determine which side is wrong from the
applicable source of truth and change only the side included in the approved
purpose.

### 1.5 Repository-Wide and Local Rules

Repository-wide policy is the floor. A rule that applies only to one component,
language, platform, tool, directory, generated project, or other narrower scope
is kept with that scope when doing so makes the rule easier to find and less
likely to be misapplied.

A local rule may narrow what is permitted in its scope. It does not relax a
repository-wide security, privacy, attribution, licensing, safety, or
change-discipline rule.

Do not impose one implementation style mechanically across different languages,
platforms, components, or tools. Apply the native convention and the local
contract unless doing so conflicts with a repository-wide invariant.

### 1.6 Dependencies and Optional Capabilities

Minimize dependencies when doing so does not compromise the stated purpose or
make the implementation unreasonable. Dependency reduction is a design
preference in service of simplicity, not an end in itself.

A dependency or capability is required only on an execution path that actually
needs it. Do not make an optional capability a repository-wide prerequisite
merely because one component can use it.

Detect an optional capability where its result affects behavior. Its absence
must select behavior already allowed by the applicable contract: use an
established alternative, skip an optional operation, or refuse the affected
operation. Do not invent a fallback merely to keep processing.

Do not add a check whose only purpose is to reconfirm a state already guaranteed
by an established invariant or by a preceding successful operation. Add a
separate check only when the condition can vary independently and its result
changes safe behavior, reporting, fallback, or another observable choice.

Do not add two libraries that serve the same responsibility unless a concrete
requirement needs both.

### 1.7 Environment Differences

When the question is whether a capability exists or is usable, detect that
capability rather than using an operating-system, distribution, runtime,
terminal, or environment name as a proxy.

Use an environment identity only when the identity itself determines the fact
that varies, such as a platform-specific path, file format, API, system call, or
other genuinely environment-specific contract.

Keep one logical capability decision in one place. Do not answer the same
environment question independently in several locations when one established
decision can be reused.

### 1.8 Failure, Continuation, and Reporting

Treat these as separate decisions:

- whether an operation succeeded
- whether later work may continue and
- whether anything should be reported.

A missing required dependency or input, invalid state, failed invariant, or
another condition that makes correct completion impossible or would make
continuation invalid, inconsistent, destructive, or unsafe stops the affected
logical operation.

Do not turn a required failure into a warning merely to keep processing.

Independent later work may continue only when the applicable contract permits
it and the remaining result can still be coherent and valid.

A normal no-op, guard, intentionally inapplicable path, or supported absence is
not a warning merely because no work was performed and may be silent.

Do not add output merely to narrate ordinary control-flow choices. Report a
condition when a user or operator can act on the information, when diagnosis
requires it, or when an established interface requires it.

Do not hide an actual failure merely to keep logs quiet.

### 1.9 Security and Privacy

#### 1.9.1 Secrets

No API key, password, access token, refresh token, session credential, private
key, client secret, signing material, or equivalent secret, whether live,
expired, or of unknown status, is committed to the repository.

Examples and fixtures use invented values or clearly marked placeholders.

#### 1.9.2 Private Information

No private infrastructure information, customer information, non-public
organizational information, personal information not intended for publication,
or private production payload is committed to a public repository.

Where source, documentation, configuration, fixtures, or examples need such a
value, they use an invented value or an obvious placeholder.

#### 1.9.3 Existing Content

Where a secret or private information described above is found in existing
content, preservation of historical content does not justify keeping it.

Removal of an exposed secret from the current tree does not by itself revoke or
rotate that secret. Credential response follows the relevant provider or
operational process.

### 1.10 Safety and Side Effects

Code, tooling, or automation whose purpose is inherently destructive is not
prohibited merely because it is destructive. It must, however, act only on the
scope deliberately supplied to it or established by its contract rather than
broadening the target on its own.

Where destructive behavior is intentional, make that behavior and its affected
scope evident before execution through the applicable interface or
documentation.

Do not add a side effect that the stated purpose does not require. A safer- or
more defensive-looking implementation is not an improvement if it silently
widens the files, state, network resources, credentials, or external systems the
change can affect.

### 1.11 Privilege

Use only the privilege required by the work being performed.

Do not run an entire program, installer, build, test, or operation with elevated
privilege merely because one step requires it when elevated scope can be
confined to that step.

Do not add privilege acquisition, a broader execution identity, or wider access
as a defensive convenience.

Where elevated privilege or an alternate execution identity is part of intended
behavior, make that requirement and its affected scope explicit rather than
leaving it to be discovered during execution.

### 1.12 Naming, Comments, and Language

A new directory, file, identifier, endpoint, setting, or other named thing takes
a name that identifies it accurately and stably in the way it is ordinarily
referred to.

Name a thing by what it is, not by one incidental representation, interface, or
container it happens to use.

An existing public or stable path is not renamed only to bring it into line with
a later convention. Uniformity alone does not justify breaking references.

Comments and identifiers are written in English except where non-English text
is required by the product, protocol, localization, fixture, test data, or
text-processing behavior.

A comment preserves a reason, constraint, non-obvious intent, or decision that
a later change could otherwise undo. Do not use comments merely to restate code
whose operation is already evident.

Write English explanatory prose in clear, natural sentences. Do not replace a
sentence with a label and a colon, a status prefix such as `Implement:` or
`Incompatible:`, a symbol, or an unexplained abbreviation.

Apply this to English prose in comments, docstrings, documentation, version
histories, release notes, commit messages, and pull request descriptions.

This rule does not alter the established forms of headings, list labels,
tables, code, configuration syntax, machine-readable fields, literal
interface strings, or non-English content required by the repository's
purpose.

Wrap ordinary prose at approximately 80 columns where practical. Preserve
the logical structure of paragraphs, lists, and other document elements.
Do not break URLs, code, tables, identifiers, or other elements whose
structure requires a longer line.

Shared boilerplate must retain its common wording, line breaks, blank lines,
and formatting. Do not reformat it independently in individual repositories.
Its established common form takes precedence over the ordinary line-wrapping
guideline.

Do not rewrite historical entries or unrelated text merely to align their
style.

### 1.13 Documentation

#### 1.13.1 Repository README

The root README is the repository entry point. It describes the repository's
purpose, the shortest supported path to use it, its high-level structure, and
the authoritative documents a user, contributor, or operator needs to find.

It does not duplicate detailed specifications whose source of truth is
elsewhere.

#### 1.13.2 Local Documentation

Behavior, interfaces, constraints, setup, or operating information that applies
only to one component, directory, tool, or other local scope is documented at
the narrowest stable location where a reader working in that scope will find it.

#### 1.13.3 Local Constraints

A local constraint may narrow what is permitted within its scope, but it does
not relax a repository-wide rule. Keep a local constraint with the scope that
owns it rather than duplicating it throughout unrelated documentation.

#### 1.13.4 Single Source of Truth

A concrete specification has exactly one authoritative home appropriate to the
responsibility that owns it. Other documents may link to or summarize that
specification for navigation, but they do not create a competing normative
copy.

Policy states implementation and maintenance rules. It does not duplicate
product, domain, architecture, protocol, API, or detailed behavioral
specifications whose source of truth belongs elsewhere.

#### 1.13.5 Reproducibility

User-facing instructions describe enough information for the intended reader to
perform the documented operation without repository-specific guesswork.

A quick start, tutorial, deployment guide, or operating procedure is incomplete
if a required repository-specific step exists only in source code, tribal
knowledge, a previous conversation, or an unstated assumption.

### 1.14 Pull Request Scope and History

A pull request presents the change it proposes, not the sequence of corrections
that produced it.

A pull request carries one coherent higher-level purpose, which may require
coordinated changes across several files or responsibilities.

Do not split one approved purpose mechanically by individual finding, file,
or review comment, and do not include unrelated cleanup, formatting, or
feature work.

Represent one coherent change as one commit and amend review corrections
instead of accumulating follow-up commits.

Rewriting the history of a branch under review requires an explicit
instruction from the maintainer. When such a rewrite is authorized, use
`--force-with-lease` and limit the operation to the branch under review.

Check the final branch against its base to remove abandoned intermediate
wording and work. Merge only with explicit maintainer approval.

#### 1.14.1 One Purpose to a Pull Request

- `Purpose` means the higher-level reason the pull request exists, not one
  finding, file, function, review comment, or mechanical edit.
- Several findings may belong to one purpose when they are part of the same
  cross-cutting investigation, maintenance task, defect class, migration,
  repository reorganization, or quality correction.
- Do not split a pull request mechanically by finding or file. Before splitting
  an approved work group, consider semantic coherence, shared files, merge
  conflicts, duplicated validation, branch and pull-request management cost,
  and whether the parts truly need independent review, rollback, or acceptance.
- Changes that serve different purposes are proposed separately, as a rule,
  even when they touch one file.
- An unrelated change noticed in passing is proposed separately.
- Tidying, renaming, reformatting, modernization, or cleanup that the approved
  purpose does not require is a different purpose and does not ride along.
- Work that cannot stand without the change is not a second purpose. Directly
  required documentation and an existing or explicitly approved test that
  proves the changed behavior belong to the change that requires them.
- Where separating parts would be artificial because neither part is correct or
  reviewable without the other, keep them together and state the shared
  purpose.

#### 1.14.2 One Coherent Change to One Commit

A branch contains several commits only when it genuinely contains several
independent changes and the maintainer has explicitly chosen to group those
changes in one branch. The normal rule for this repository family is one
purpose, one pull request, one commit.

#### 1.14.3 Leaving No Trace of the Correction

Read each revision against the base branch, not merely against the previous
revision, so abandoned wording, code, comments, files, and temporary work do not
remain in the final diff.

A correction withdraws what it replaces rather than leaving both versions
standing.

Resolve conflicts with the base branch without introducing an unnecessary merge
commit into the review branch.

### 1.15 Validation and Judging a Change

Validation matches what changed and proves the property the change is meant to
preserve or establish.

- A documentation-only or policy-only change is not held to unrelated runtime
  tests.
- A source change is checked with the language- or project-appropriate syntax,
  build, static, test, or runtime validation that directly exercises what
  changed.
- Do not add a test framework, harness, mock infrastructure, dependency, or
  validation mechanism merely to make a small unrelated change look more
  formal.
- Passing an automated checker is evidence about an implementation. It is not
  permission to violate policy, specification, or scope.
- Review the final diff against the base branch and confirm that every changed
  file and every changed line belongs to the approved purpose.
- Validate documentation consistency whenever code and documentation describe
  the same changed behavior.
- A mandatory validation that was not run is not reported as PASS.
- Do not weaken an assertion, expected result, static rule, or validation scope
  merely to make a change pass.

Before accepting a change, ask whether it is the smallest coherent change that
serves its purpose, whether it alters behavior outside that purpose, whether it
adds an unnecessary dependency or side effect, whether it exposes private
information, and whether directly affected documentation remains correct.

### 1.16 Attribution and Licensing

Content adapted from an external article, answer, documentation example, source
file, dataset, or other third-party material credits its source and respects
the license or redistribution terms that apply to it.

Repository-owned content follows the repository's declared license. Third-party
code, data, documentation, assets, and dependencies retain or satisfy their
applicable licensing and attribution requirements.

The concrete repository license choice, license-text paths, copyright details,
and source-header metadata are repository-specific. They belong in the
repository-specific policy or authoritative license documents rather than in
this reusable General Policy.

## 2. `laravel-rust-spa-reference`-Specific Policy

### 2.1 Product position and sources of truth

The repository provides one integrated Laravel Rust application with an Inertia,
React, and TypeScript browser client. The current reference demonstrates the
fixed request and approval workflow, PostgreSQL, private filesystem storage,
asynchronous email delivery, scheduled work, auditing, local demonstration, and
provider-neutral container deployment. Implement the current scope defined by
the normative documents. Do not introduce a separate REST API, BFF, client
router, distributed workflow platform, or provider-specific deployment merely to
anticipate a possible future extension.

The browser-facing contract and application data contract are maintained in
sections 4 and 6 of `DETAILED_DESIGN.md`. Do not create a parallel OpenAPI
contract or duplicate the authoritative schema in another hand-maintained
specification. Migrations and contract tests realize and verify the design. A
change to a route, input, property, response, error, schema, or consistency rule
requires a deliberate update to the responsible contract when that rule changes.

The authoritative documents have distinct responsibilities:

- [REQUIREMENTS.md](REQUIREMENTS.md) defines required behavior and supported
  scope.
- [BASIC_DESIGN.md](BASIC_DESIGN.md) defines architecture and its invariants.
- [DETAILED_DESIGN.md](DETAILED_DESIGN.md) defines implementation-significant
  behavior, including the browser-facing and data contracts.
- This policy governs implementation and maintenance without changing those
  decisions.

A conflict requires an explicit correction to the responsible specification.
Do not resolve a specification conflict by silently changing behavior or tests.

### 2.2 Repository structure and source ownership

Follow the source ownership and application structure in the detailed design.
Use the selected Laravel Rust release's supported application structure and keep
the application library named `app`. Place business operations in their owning
application responsibilities. Keep web handling, presentation, model access,
authorization, jobs, scheduling, and configuration identifiable. Reuse a
business operation in process rather than by issuing HTTP requests to the same
application.

Keep specifications and repository-wide documentation under `doc/`. Keep
application source, frontend resources, migrations, tests, scripts, container
definitions, and GitHub Actions definitions in their designated areas. Commit
the dependency lockfiles. Do not retain unrelated framework starter pages or
sample features in the supported application.

### 2.3 Source code and headers

Use normal language and framework conventions. Format Rust using rustfmt and use
Clippy as part of the standard validation. Use strict TypeScript checking and
the selected frontend formatter and linter. Do not use `any` as a standing
escape from type safety. Narrow and validate external data before trusting it.
Do not suppress a compiler, linter, or type error merely to pass a check. Use a
custom abstraction only when it satisfies a concrete responsibility not
adequately expressed by the existing framework.

Repository-authored source files carry a header appropriate to their native
comment syntax. The header starts with the file name and a short description of
its responsibility. Include a `Description` section, followed by the following
repository metadata and, where applicable, a `Version History` section:

```text
Author: id774 (More info: https://id774.net)
Source Code: https://github.com/id774/laravel-rust-spa-reference
License: The GPL version 3, or LGPL version 3 (Dual License).
Contact: idnanashi@gmail.com
```

A runnable script, application entry point, Dockerfile, runnable test entry
point, or other file whose invocation is part of its interface also documents
the applicable `Usage`, `Build / Run`, or `Test` and practical `Requirements`.
Supporting modules keep concise descriptions and may refer to the responsible
entry point or guide rather than duplicate setup instructions.

Repository-authored source, tests, scripts, Dockerfiles, and migrations with
comment support carry source-file version history. Plain declarative
configuration such as Compose, CI workflows, tool settings, and example
environment files carries the header where native comment syntax permits it but
does not carry source-file version history. Generated files, lockfiles,
third-party files, and formats without appropriate comment support do not
receive invented headers. A required leading directive, including a shebang,
remains first. Do not rewrite an already applied migration solely to normalize
its header. Migration immutability takes precedence.

The initial source-file version is `v1.0` with the calendar date of its initial
introduction and the entry `Initial release.`. This describes the initial
version of that file, not the release of the entire repository. Use the existing
header history format below, replacing `YYYY-MM-DD` with the actual date:

```text
v1.0 YYYY-MM-DD
     Initial release.
```

A source-file version changes when that file has an independently meaningful
behavior or specification change. A header-only, comment-only, or
formatting-only correction does not mechanically increase it. Use a two-level
`major.minor` number with minor digits from 0 to 9. Incrementing past 9 rolls
over to the next major version and minor 0. A major increase for another reason
is a maintainer decision. Describe incompatible changes explicitly in the
history. Do not create more than one version for the same file on the same
calendar date. Consolidate subsequent changes on that date into the existing
entry, preserving its final meaning. Source-file history and repository release
history have separate scopes.

### 2.4 Frontend and browser interaction

Use React and TypeScript with the selected Inertia integration. The server owns
routes, page data, authentication, and business mutations. Use Inertia
navigation and forms for application pages and ordinary authorized HTTP
downloads for attachments. Keep shared presentation components reusable without
moving business rules or permission decisions into generic components.

Preserve semantic HTML, accessible names, keyboard operation, visible focus, and
sufficient contrast. Do not use color alone to communicate required information.
Render untrusted text as text. Match the specified page data, feedback, and
state-dependent controls. Hiding a control or disabling a pending form never
replaces server-side authorization or concurrency protection.

### 2.5 Backend, access, and configuration

Use Laravel Rust's documented routing, middleware, validation, authentication,
authorization, persistence, storage, queue, mail, scheduling, and test
mechanisms at the selected release. Do not assume that Laravel PHP interfaces
exist in Rust. Use supported database access when the specified PostgreSQL
operation requires it. Keep business operations independent of presentation and
infrastructure configuration. Resolve deployment settings through typed
configuration rather than unrelated environment reads throughout business
modules.

The server enforces role, ownership, state, and revision constraints at the
applicable boundary. Collection and individual-record access must agree. Session
renewal, invalidation, CSRF protection, credential handling, and mode isolation
follow the detailed design. Do not relax these guarantees to simplify the demo
or a test.

### 2.6 Persistence, transactions, and migrations

PostgreSQL is the supported database for all runnable modes and for tests whose
guarantees depend on relational semantics. Use the specified schema,
constraints, transaction-bound operations, lock ordering, revision protocol, and
audit and outbox atomicity. Do not issue independently committed writes for
changes belonging to one business operation. Do not report success before the
relevant commit succeeds. Keep external mail and file effects outside database
atomicity and preserve their specified recovery behavior.

Commit migrations for application and required framework tables. Preserve
previously applied migrations. Use new forward migrations for later schema
changes. Initialization and migration of an existing database must preserve
ordinary business data. Destructive refresh is not a normal startup operation.
Do not substitute SQLite or mocked persistence for PostgreSQL concurrency,
migration, constraint, or rollback verification.

### 2.7 Attachments, outbox, and scheduling

Keep attachment data private and authorize metadata access before opening an
object. Follow the detailed design's input limits, storage-key rules,
publication and deletion sequence, and cleanup eligibility. Do not serve private
files through a public directory or delete a referenced or actively uploaded
object during recovery.

The transactional outbox is the authority for required notification work and
delivery state. Framework jobs carry stable intent identities. Preserve the
defined claim, dispatch, lease, retry, recovery, cancellation, and
duplicate-suppression rules. Do not add an independent automatic retry loop or
substitute a queue acknowledgement for durable delivery state. The scheduler
invokes the specified commands and rechecks eligibility under the specified
consistency boundaries. Demo capture and the configured SMTP adapter use the
same native mail abstraction and do not change business semantics.

### 2.8 Logging, errors, and runtime modes

Keep operational logs distinct from persistent business audit history. Follow
the prescribed correlation, error, and feedback contracts. Do not log
credentials, tokens, private payloads, or attachment content. A delivery failure
does not undo an already committed business transition. An uncertain commit
result does not establish success or rollback.

The local demo is the first runnable path and uses the same business logic,
authentication, authorization, contracts, and PostgreSQL model as deployment.
Preserve explicit mode selection, loopback-only access, sample account
isolation, local mail capture, and persistent data. Deployment requires explicit
non-demo account provisioning, secure configuration, external secrets, and the
specified SMTP and HTTPS behavior. It must not fall back to demo accounts or
transports. Reset removes only the documented demo state. Do not require cloud
credentials or a separate frontend runtime server in the supported composition.

Public demonstration account values are non-secret sample data explicitly
specified for the local demonstration. Do not provision or accept those values
in a non-demo deployment.

### 2.9 Dependencies and package management

Use the technology baseline in section 2 of `DETAILED_DESIGN.md`. Commit
`Cargo.lock` and `package-lock.json`. Install frontend dependencies with
`npm ci` and use Cargo's `--locked` mode in ordinary reproducible verification
and builds. Pin the selected Rust toolchain. Record the actual resolved frontend
versions, Node.js and PostgreSQL versions, and reproducible build and runtime
image selections as required by the design. Do not change a selected version or
introduce an unrelated framework, provider SDK, or dependency without an
approved purpose. Treat lockfile changes as part of the dependency change that
owns them.

Prefer stable, maintained releases. The selected pre-1.0 Laravel Rust release
is part of the supported scope. Other prerelease or nightly dependencies
require a concrete reason tied to an approved capability. Do not change the
specified database, delivery guarantees, or security behavior to accommodate
an execution environment.

### 2.10 Framework capability verification before implementation

The implementation-readiness review must resolve the capability gate in section
12.1 of the detailed design before initial implementation. Check the selected
version's documentation and source against each required mechanism. Where source
and documentation leave a required behavior unresolved, use a minimal isolated
executable check with the selected versions and relevant infrastructure. Keep
experimental source, downloaded dependencies, generated artifacts, and
disposable data outside the repository. Record the exact versions, capability,
evidence, actual observed result, and any unresolved issue. Do not commit
experimental scaffolding or promote a proposed workaround to a requirement.

The review must cover Inertia page and mutation behavior, PostgreSQL
transactions and row locks, migrations, database sessions and cache, password
verification and session renewal, CSRF and rate limiting, private storage,
database queue behavior, custom mail transport and its SMTP adapter integration,
the scheduler, and testing facilities. A missing mechanism or unresolved
required behavior must be corrected in the responsible design before
implementation begins. Documentation of a mechanism alone does not establish
successful application integration. The initial implementation must still pass
the actual integration and acceptance tests in the detailed design.

### 2.11 Tests and continuous integration

Use the test boundaries and required observations in the detailed design. Unit
tests isolate pure business behavior where applicable. Integration tests
exercise real PostgreSQL for relational guarantees and actual database queue
behavior for notification recovery. Use disposable private storage, local mail
capture, and a controlled local SMTP test endpoint. Verify TLS certificate
handling and transport success and failure without live mail credentials. Use
controlled time for retries and reminders. Do not introduce a production failure
switch to support a test.

Use frontend tests for the representative page, form, navigation, feedback, and
permission-sensitive presentation. Contract verification compares actual routes,
status and redirect behavior, properties, and data semantics with the
authoritative design. The acceptance exercise uses the actual three-role local
demo and checks persistence across restart. A mocked response is not a
replacement for a required real integration or acceptance check.

GitHub Actions provides credential-free continuous integration, not automatic
production deployment. The normal pipeline verifies dependency installation from
committed lockfiles, Rust formatting, Clippy, compilation and tests, frontend
formatting and lint, TypeScript checking, frontend tests, contract behavior,
migrations, production asset and Rust release builds, and container build
validation. Use `cargo fmt --all -- --check`,
`cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, and
`cargo build --locked --release` with the required test environment. Use the
selected starter's frontend checking and build mechanisms. Provide documented
npm scripts `types:check`, `check`, `test`, and `build` for type checking,
formatting and lint verification, frontend tests, and asset building
respectively. Use `npm run` with each script in the ordinary validation path.
The test runner and private test layout may follow the selected stack, provided
the required observations are covered. Document the exact PostgreSQL, SMTP test
endpoint, and other integration prerequisites and commands. A failure in a
required check fails CI. Do not weaken or bypass checks to land a change.

A change to the local startup, persistence, or deployment path is validated
against its actual supported operation. Do not claim that a build alone verifies
the documented workflow or recovery behavior.

### 2.12 Documentation and user experience

The final README describes the completed implementation and presents the local
demonstration first. It includes the established `Primary Branch` and `License`
sections and identifies `master` as the primary branch. Complete
`doc/GETTING_STARTED.md`, `doc/USER_GUIDE.md`, `doc/DEVELOPMENT.md`,
`doc/CONFIGURATION.md`, `doc/DEPLOYMENT.md`, and `doc/OPERATIONS.md` once the
relevant implementation is stable. These documents respectively describe first
use, role workflows, contributor validation, runtime configuration,
provider-neutral container deployment, and operations and troubleshooting. Keep
commands, configuration, user-visible behavior, and actual implementation
synchronized. Link to authoritative specifications rather than duplicate their
normative content. Document the actual supported versions and known limitations.

Write repository-authored documentation, source comments, diagnostics, commit
messages, and pull request descriptions in English, except where a concrete
product, protocol, localization, or fixture requirement needs another language.
Keep temporary development status, internal work instructions, generation
conditions, and private execution information out of public documentation.

### 2.13 Generated output and local artifacts

Regenerate a tracked generated file through its owning generator. Do not
manually patch generated output in place of its source. Commit lockfiles and
other explicitly owned reproducibility inputs. Keep build output, caches,
temporary capability checks, local keys, test artifacts, demo data, and private
storage contents out of version control. A cleanup procedure affects only its
documented local scope.

The licensing terms are defined by [LICENSE.md](LICENSE.md),
[COPYING](COPYING), and [COPYING.LESSER](COPYING.LESSER). Apply the dual license
without redefining it. Third-party material retains its applicable license,
copyright, notice, and attribution obligations. Confirm redistribution rights
before adding third-party material. Public accessibility alone does not
establish permission to redistribute it.

### 2.14 Versioning and release state

The repository-level release history is maintained in `doc/VERSIONS` once the
maintainer establishes the initial release baseline after release-quality
review. Do not create the file or assign the initial repository version merely
because a specification, policy, or implementation task is complete. The initial
release entry contains only `Initial release.` with its approved version and
actual release date. Do not reconstruct development chronology into that entry.

Repository version history records coherent changes since the last released
state rather than individual commits or intermediate corrections. Do not create
more than one repository version on the same `YYYY-MM-DD`. Integrate independent
changes released on the same date into that date's single entry. When an
unreleased entry exists, correct the final release-level description instead of
mechanically appending development history. Source-file version history, private
package versions, and repository release versions have separate scopes. Do not
mechanically synchronize their numbers.

Recording a repository version does not create or authorize a Git tag or GitHub
Release. These are separate maintainer decisions. A normal documentation,
implementation, design, or maintenance change does not create a release
automatically.

### 2.15 Change integration and maintenance

Use the current `master` as the normal base for a work branch. Apply the
one-purpose, one-commit, one-pull-request rule in section 1.14. An automated
agent must not directly update `master`, merge a pull request, enable
auto-merge, or alter another branch without explicit authorization. Review the
complete diff and actual validation evidence before treating a change as
complete. Keep supported behavior, specifications, tests, documentation, and
runtime definitions mutually consistent. The reference remains a maintained
application within its documented boundaries, not a claim of universal framework
support.

A pull request explains the background, purpose, actual changes, scope,
exclusions, impact, and validation in natural English. Use the headings
Background, Purpose, Changes, Scope, Out of Scope, Impact, and Validation in
that order. The Validation table has the columns ID, Check, Result, Expected,
and Observed (exit code). Record actual observations and distinguish them from
expected results. Do not reproduce complete changed documents, source code, or
replacement text in place of an explanation. Quote only the minimum needed for
review. Do not add internal work instructions, session URLs, credentials, or
private execution data to public metadata.
