/** Per table tab: the view it shows, and how many times its structure was asked to reload. */
export type TableViewState = {
  view: TableView;
  /** Bumped by Refresh; the structure resource depends on it. */
  revision: number;
};

/** What a table tab shows: its rows in the grid, or its structure. */
export type TableView = 'data' | 'structure';
