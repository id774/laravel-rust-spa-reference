-- grants.sql: Grant application data access after deployment migrations.
--
-- Description:
-- Grants the runtime role the data access required by the application and its
-- native framework mechanisms. Run after migrations in the dedicated database.
-- Repeating these grants does not modify business records.
--
-- Usage:
-- psql -X -v ON_ERROR_STOP=1 -f database/deployment/grants.sql
--
-- Requirements:
-- PostgreSQL 17, prepared roles, current migrations, and an administrative
-- connection to the dedicated application database.
--
-- Author: id774 (More info: https://id774.net)
-- Source Code: https://github.com/id774/laravel-rust-spa-reference
-- License: The GPL version 3, or LGPL version 3 (Dual License).
-- Contact: idnanashi@gmail.com
--
-- Version History:
-- v1.0 2026-12-09
--      Initial release.

\set ON_ERROR_STOP on
BEGIN;
GRANT SELECT ON public.migrations TO reference_runtime;
GRANT SELECT, INSERT ON public.users TO reference_runtime;
GRANT UPDATE (password, updated_at) ON public.users TO reference_runtime;
GRANT SELECT, INSERT, UPDATE ON public.requests TO reference_runtime;
GRANT SELECT, INSERT, DELETE ON public.attachments TO reference_runtime;
GRANT UPDATE (id) ON public.attachments TO reference_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.file_objects TO reference_runtime;
GRANT SELECT, INSERT ON public.audit_records TO reference_runtime;
GRANT SELECT, INSERT, UPDATE ON public.notification_intents TO reference_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE
    ON public.sessions, public.cache, public.cache_locks, public.jobs,
       public.failed_jobs, public.job_batches, public.job_batch_jobs
    TO reference_runtime;
SELECT DISTINCT format('GRANT USAGE ON SEQUENCE %s TO reference_runtime',
                       pg_get_serial_sequence(
                           format('%I.%I', table_schema, table_name), column_name))
FROM information_schema.columns
WHERE table_schema = 'public'
  AND table_name IN ('users', 'requests', 'attachments', 'file_objects',
                     'audit_records', 'notification_intents', 'sessions',
                     'cache', 'cache_locks', 'jobs', 'failed_jobs', 'job_batches',
                     'job_batch_jobs')
  AND pg_get_serial_sequence(format('%I.%I', table_schema, table_name),
                            column_name) IS NOT NULL
\gexec
COMMIT;
