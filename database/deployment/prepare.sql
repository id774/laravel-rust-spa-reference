-- prepare.sql: Prepare the database roles for deployment.
--
-- Description:
-- Creates separate login roles for migrations and application execution in the
-- dedicated application database. Run once as the bootstrap administrator before
-- the initial migration. Set the login passwords separately using psql.
--
-- Usage:
-- psql -X -v ON_ERROR_STOP=1 -f database/deployment/prepare.sql
--
-- Requirements:
-- PostgreSQL 17 and an administrative connection to the dedicated database.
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
CREATE ROLE reference_migrator LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
    NOREPLICATION NOBYPASSRLS NOINHERIT;
CREATE ROLE reference_runtime LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
    NOREPLICATION NOBYPASSRLS NOINHERIT;
SELECT format('REVOKE CONNECT, TEMPORARY ON DATABASE %I FROM PUBLIC',
              current_database())
\gexec
SELECT format('GRANT CONNECT ON DATABASE %I TO reference_migrator, reference_runtime',
              current_database())
\gexec
REVOKE ALL ON SCHEMA public FROM PUBLIC;
ALTER SCHEMA public OWNER TO reference_migrator;
GRANT USAGE ON SCHEMA public TO reference_runtime;
COMMIT;
