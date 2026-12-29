/** How a parameter's text is sent: as text, as a number, or as SQL `NULL` (the text is then ignored). */
export type ParameterType = 'text' | 'number' | 'null';

/** The value given to one query parameter (`:name`, or `?` by its position), as typed in the panel. */
export type ParameterEntry = {
  name: string;
  type: ParameterType;
  value: string;
};

/** The model of the Parameters panel. */
export type ParametersDraft = {
  entries: ParameterEntry[];
};
