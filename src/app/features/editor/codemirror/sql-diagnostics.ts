import { Diagnostic, linter } from '@codemirror/lint';
import type { Extension } from '@codemirror/state';
import { SqlDiagnostic } from '@editor/ipc/script-check';
import { describeProblem } from '@editor/diagnostics/describe-problem';

/** How long typing must pause before the script is checked again. */
const CHECK_DELAY_MS = 500;

/**
 * Underlines the errors `diagnose` finds once typing pauses, with the message on hover. A result for a text
 * that changed meanwhile is dropped by the linter itself.
 */
export function sqlDiagnostics(diagnose: (script: string) => Promise<SqlDiagnostic[]>): Extension {
  return linter(
    async (view) => {
      const length = view.state.doc.length;
      let found: SqlDiagnostic[];
      try {
        found = await diagnose(view.state.doc.toString());
      } catch {
        // A check that fails marks nothing: running the script still reports any real error.
        return [];
      }
      return found.map((diagnostic) => toDiagnostic(diagnostic, length));
    },
    { delay: CHECK_DELAY_MS },
  );
}

function toDiagnostic({ span, problem }: SqlDiagnostic, length: number): Diagnostic {
  const from = Math.min(Math.max(span.start, 0), length);
  return {
    from,
    to: Math.min(Math.max(span.end, from), length),
    severity: 'error',
    message: describeProblem(problem),
  };
}
