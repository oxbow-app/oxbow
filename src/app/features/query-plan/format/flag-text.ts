import { PlanFlag } from '@query-plan/ipc/query-plan';
import { formatPlanCount } from './format-plan-count';

/** What a flag on a step says, as one short line under the step. */
export function flagText(flag: PlanFlag): string {
  switch (flag.kind) {
    case 'mostExpensive':
      return 'Most expensive step';
    case 'misestimate': {
      const direction = flag.underestimated ? 'more' : 'fewer';
      return `${formatPlanCount(flag.factor)}× ${direction} rows than estimated`;
    }
    case 'fullScan':
      return `Reads all ${formatPlanCount(flag.tableRows)} rows of the table`;
    case 'spillsToDisk':
      return 'Didn’t fit in memory and went to disk';
  }
}
