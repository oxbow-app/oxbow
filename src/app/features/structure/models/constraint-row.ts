/** One row of the Constraints section. */
export type ConstraintRow = {
  kind: 'Primary Key' | 'Unique' | 'Check';
  name: string;
  /** Key columns, or the check condition. */
  definition: string;
};
