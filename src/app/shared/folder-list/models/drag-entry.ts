/** What is dragged in a list with folders: a folder (`group`) or one of the items it lists. */
export type DragEntry = { kind: 'item' | 'group'; id: string };
