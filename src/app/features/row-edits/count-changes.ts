/** "1 change", "3 changes". */
export function countChanges(count: number): string {
  return `${count.toLocaleString('en-US')} ${count === 1 ? 'change' : 'changes'}`;
}
