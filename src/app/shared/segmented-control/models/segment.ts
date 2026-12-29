/** One option of a `SegmentedControl`. */
export type Segment<T extends string> = {
  value: T;
  label: string;
  /** This option alone can't be picked now; its tooltip says why. */
  disabled?: boolean;
  title?: string;
};
