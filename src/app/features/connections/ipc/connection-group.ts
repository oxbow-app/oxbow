/**
 * A named folder of saved connections (Rust `connections::ConnectionGroup`). `connectionIds` is also the order
 * of its connections; an id that names no saved connection is ignored.
 */
export type ConnectionGroup = {
  id: string;
  name: string;
  /** Whether the user folded it, remembered across launches. */
  collapsed: boolean;
  connectionIds: string[];
};
