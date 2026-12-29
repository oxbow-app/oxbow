import { ConnectionGroup } from './connection-group';

/** One top-level item of the connection list (Rust `connections::LayoutEntry`). */
export type LayoutEntry = { kind: 'connection' | 'group'; id: string };

/**
 * How the connection list is arranged (Rust `connections::ConnectionLayout`): the top-level items in order, and
 * the groups. `order` is empty in files saved before the list had a free order, and it can miss items or name
 * ones that no longer exist; `normalizeLayout` makes it whole.
 */
export type ConnectionLayout = { order: LayoutEntry[]; groups: ConnectionGroup[] };
