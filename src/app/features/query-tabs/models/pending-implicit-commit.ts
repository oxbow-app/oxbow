import { StatementBatch } from './statement-batch';

/**
 * A run stopped before a schema change the server would commit the open transaction for (MySQL, MariaDB). Running
 * on starts with that statement, `from`; `label` names it in the Messages tab ("3. CREATE").
 */
export type PendingImplicitCommit = StatementBatch & { label: string };
