/** What an import saved (Rust `ImportOutcome`). */
export type ImportOutcome = {
  imported: number;
  /** Imported connections whose password the source kept where Oxbow can't read it. */
  withoutPassword: number;
};
