import { ChangeProposal } from '@table-tabs/ipc/change-proposal';

const KINDS: readonly unknown[] = ['update', 'insert', 'delete'];

/** Whether an `mcp-change-proposal` payload has the shape of a `ChangeProposal`. */
export function isChangeProposal(payload: unknown): payload is ChangeProposal {
  if (typeof payload !== 'object' || payload === null) {
    return false;
  }
  const proposal = payload as Record<string, unknown>;
  const table = proposal['table'] as Record<string, unknown> | null | undefined;
  const changes = proposal['changes'];
  return (
    typeof proposal['id'] === 'string' &&
    typeof proposal['connectionId'] === 'string' &&
    typeof proposal['connectionName'] === 'string' &&
    typeof table === 'object' &&
    table !== null &&
    typeof table['table'] === 'string' &&
    Array.isArray(changes) &&
    changes.every(
      (change: unknown) =>
        typeof change === 'object' &&
        change !== null &&
        KINDS.includes((change as Record<string, unknown>)['kind']),
    )
  );
}
