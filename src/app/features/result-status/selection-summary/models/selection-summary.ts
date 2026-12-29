/**
 * What the status bar says about a multi-cell selection. `count` is the selected values that are not NULL;
 * the numeric figures are there only when every one of them is a number.
 */
export type SelectionSummary = {
  count: number;
  numbers: SelectionNumbers | null;
};

/** Sum, average, minimum and maximum of the selected numbers, as text ready to show. */
export type SelectionNumbers = {
  sum: string;
  avg: string;
  min: string;
  max: string;
};
