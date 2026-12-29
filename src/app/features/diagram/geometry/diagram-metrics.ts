/**
 * The card geometry in diagram units. The edges are routed from these numbers, so the cards' CSS takes the
 * same values through `[style]` bindings instead of tokens.
 */
export const DIAGRAM_METRICS = {
  /** A card's width; longer names are cut with an ellipsis. */
  width: 240,
  /** The card's title row. */
  header: 30,
  /** One column row. */
  row: 24,
  /** Space under the last row. */
  padding: 4,
  /** Gap the automatic layout keeps between cards. */
  gap: 48,
} as const;
