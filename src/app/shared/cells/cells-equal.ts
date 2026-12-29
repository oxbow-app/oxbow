import { Cell } from '@core/ipc/common/cell';

/** Whether two values are the same, comparing an `int` that arrived as a string with one that is a number. */
export function cellsEqual(a: Cell, b: Cell): boolean {
  if (a.type !== b.type) {
    return false;
  }
  if (a.type === 'null') {
    return true;
  }
  if (a.type === 'array' && b.type === 'array') {
    return (
      a.value.length === b.value.length && a.value.every((item, i) => cellsEqual(item, b.value[i]))
    );
  }
  if (a.type === 'other' && b.type === 'other') {
    return a.value.typeName === b.value.typeName && a.value.text === b.value.text;
  }
  return 'value' in b && String(a.value) === String(b.value);
}
