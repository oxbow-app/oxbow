import { ExplainRefusal } from '@core/ipc/errors/explain-refusal';

/** What to tell the user for each reason a plan was not asked for. A `Record`, so a new reason needs copy. */
export const EXPLAIN_REFUSALS: Readonly<Record<ExplainRefusal, string>> = {
  notOneStatement: 'Explain works on one statement. Put the cursor in the statement to explain.',
  alreadyExplained:
    'This statement already starts with EXPLAIN. Remove it and use Explain, or run the statement as it is.',
  analyzeNeedsRead:
    'Explain Analyze runs the statement, so it only works on statements that read. Nothing was run.',
  analyzeUnsupported: 'This database doesn’t report run times, so Explain Analyze isn’t available.',
};
