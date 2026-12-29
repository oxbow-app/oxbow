/** How a pending schema change touches a table, column, key or index: new, changed or about to be dropped. */
export type ChangeMark = 'added' | 'edited' | 'dropped';
