/** How far each row slides while dragging, in pixels, by item or group id; a missing id stays put. */
export type RowShifts = {
  items: Readonly<Record<string, number>>;
  groups: Readonly<Record<string, number>>;
};

/**
 * The list as it would look after the drop, drawn while dragging: how far each other row slides, and how far the
 * placeholder (the slot the dragged row leaves) slides to become the gap where it lands, and at what level.
 * `hidden` when the row goes into a folded group, whose lit header is then the whole preview.
 */
export type DropPreview = {
  shifts: RowShifts;
  gap: { shift: number; depth: 0 | 1; hidden: boolean };
};
