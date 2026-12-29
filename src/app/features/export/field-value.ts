/** The value of the `<select>` or `<input>` an event came from, or null for any other target. */
export function fieldValue(event: Event): string | null {
  const target = event.target;
  return target instanceof HTMLSelectElement || target instanceof HTMLInputElement
    ? target.value
    : null;
}
