import { JsonStep } from '@row-edits/value-viewers/json-tree/models/json-node';

const IDENTIFIER = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

/**
 * A JSONPath to a node, as the steps from the root: `$.items[0].name`, with a bracketed, quoted key when it
 * is not a plain identifier (`$["first name"]`).
 */
export function jsonPath(steps: readonly JsonStep[]): string {
  return steps.reduce<string>((path, step) => {
    if (typeof step === 'number') {
      return `${path}[${step}]`;
    }
    return IDENTIFIER.test(step) ? `${path}.${step}` : `${path}[${JSON.stringify(step)}]`;
  }, '$');
}
