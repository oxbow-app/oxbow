/** How far a running restore is (Rust `backup::RestoreProgress`): bytes of the file read, and statements run. */
export type RestoreProgress = { bytesRead: number; bytesTotal: number; statements: number };

/** What a finished restore ran (Rust `backup::commands::RestoreSummary`). */
export type RestoreSummary = { database: string; statements: number };
