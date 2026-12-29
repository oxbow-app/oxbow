/**
 * Something the user asked for that would throw away results' unsaved grid edits (running again, closing a
 * result), waiting for them to confirm. `count` is how many results have such edits.
 */
export type DiscardHold = { count: number; proceed: () => void };
