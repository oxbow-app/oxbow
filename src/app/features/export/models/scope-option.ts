/** One entry of the Export menu's Rows popup. */
export type ScopeOption = {
  value: ExportScope;
  label: string;
  /** Unavailable options are shown disabled, so the user sees what exists. */
  available: boolean;
};

/**
 * Which rows an export takes: the page on screen, every row loaded into the backend's buffer (editor results
 * only), the grid's selection, or the query run again straight into a file (every row, no cap).
 */
export type ExportScope = 'page' | 'all' | 'selection' | 'rerun';
