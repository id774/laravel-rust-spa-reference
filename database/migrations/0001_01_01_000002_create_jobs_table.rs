// 0001_01_01_000002_create_jobs_table.rs: Framework migration for the queue tables.
//
// Description:
// Creates the framework-owned jobs, failed_jobs, job_batches, and
// job_batch_jobs tables that the database queue uses.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

laravel::queue::tables!();
