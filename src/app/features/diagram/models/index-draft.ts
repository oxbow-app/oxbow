/** The Add Index form: the indexed columns, in the order they were picked, and whether the index is unique. */
export type IndexDraft = {
  columns: string[];
  unique: boolean;
};
