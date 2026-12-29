import { Cell } from '@core/ipc/common/cell';
import { ExactNumber } from '@result-status/selection-summary/exact-number';
import { SelectionNumbers } from '@result-status/selection-summary/models/selection-summary';

/**
 * Sum, average, minimum and maximum of non-NULL values, or `null` unless every one is a number. Integers and
 * decimals add up exactly; once a floating-point value is among them, the figures are floating point too,
 * as the database's own `SUM` would be. `NaN` and infinities leave nothing to add up.
 */
export function selectionNumbers(values: readonly Cell[]): SelectionNumbers | null {
  if (values.length === 0) {
    return null;
  }
  if (values.some((value) => value.type === 'float')) {
    return floatNumbers(values);
  }
  return exactNumbers(values);
}

function exactNumbers(values: readonly Cell[]): SelectionNumbers | null {
  const numbers: ExactNumber[] = [];
  for (const value of values) {
    if (value.type !== 'int' && value.type !== 'decimal') {
      return null;
    }
    const number = ExactNumber.parse(String(value.value));
    if (number === null) {
      return null;
    }
    numbers.push(number);
  }
  const sum = numbers.reduce((total, number) => total.plus(number), ExactNumber.ZERO);
  const min = numbers.reduce((low, number) => (number.compare(low) < 0 ? number : low));
  const max = numbers.reduce((high, number) => (number.compare(high) > 0 ? number : high));
  return {
    sum: sum.toString(),
    avg: sum.dividedBy(numbers.length).toString(),
    min: min.toString(),
    max: max.toString(),
  };
}

function floatNumbers(values: readonly Cell[]): SelectionNumbers | null {
  const numbers: number[] = [];
  for (const value of values) {
    if (value.type !== 'int' && value.type !== 'decimal' && value.type !== 'float') {
      return null;
    }
    const number = Number(value.value);
    if (!Number.isFinite(number)) {
      return null;
    }
    numbers.push(number);
  }
  const sum = numbers.reduce((total, number) => total + number, 0);
  return {
    sum: String(sum),
    avg: String(sum / numbers.length),
    min: String(Math.min(...numbers)),
    max: String(Math.max(...numbers)),
  };
}
