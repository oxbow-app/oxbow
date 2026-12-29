import { ShortcutGroup } from '@keyboard-shortcuts/models/shortcut-group';

/**
 * Every shortcut the app documents, in the Keyboard Shortcuts sheet and on the website's docs (which keep a copy:
 * change it here first). The keys themselves are handled where they apply; the spec ties the ones that differ
 * between systems to the functions that decide them.
 */
export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  {
    title: 'Tabs and Windows',
    shortcuts: [
      { action: 'New Query Tab', keys: 'Mod+T' },
      { action: 'Open Anything', keys: 'Mod+P' },
      { action: 'Open a SQL File', keys: 'Mod+O' },
      { action: 'Close Tab', keys: 'Mod+W' },
      { action: 'Move the Focused Tab, Left or Right', keys: 'Ctrl+Shift+←' },
      { action: 'Search the Sidebar', keys: 'Mod+F' },
      { action: 'Search Data in Every Table', keys: 'Mod+Shift+F' },
      { action: 'History', keys: 'Mod+Y', pc: 'Mod+H' },
      { action: 'Agent Activity', keys: 'Alt+Mod+A' },
      { action: 'Settings', keys: 'Mod+,' },
      { action: 'Zoom In', keys: 'Mod+=' },
      { action: 'Zoom Out', keys: 'Mod+-' },
      { action: 'Actual Size', keys: 'Mod+0' },
      { action: 'Keyboard Shortcuts', keys: 'Mod+Shift+H' },
    ],
  },
  {
    title: 'SQL Editor',
    shortcuts: [
      { action: 'Run the Statement Under the Cursor', keys: 'Mod+Enter' },
      { action: 'Run All', keys: 'Mod+Shift+Enter' },
      { action: 'Explain the Statement Under the Cursor', keys: 'Mod+E' },
      { action: 'Stop', keys: 'Mod+.' },
      { action: 'Format SQL', keys: 'Shift+Alt+F' },
      { action: 'Save', keys: 'Mod+S' },
      { action: 'Save As', keys: 'Mod+Shift+S' },
      { action: 'Open the Table Under the Pointer', keys: 'Mod+Click' },
      { action: 'Open Its Structure', keys: 'Alt+Mod+Click' },
    ],
  },
  {
    title: 'Results and Tables',
    shortcuts: [
      { action: 'Extend the Selection, With Any Arrow', keys: 'Shift+↑' },
      { action: 'Jump to the Edge, With Any Arrow', keys: 'Mod+↑' },
      { action: 'Start of the Row', keys: 'Home' },
      { action: 'End of the Row', keys: 'End' },
      { action: 'Start of the Grid', keys: 'Mod+Home' },
      { action: 'End of the Grid', keys: 'Mod+End' },
      { action: 'Move a Screen, Up or Down', keys: 'Page Up' },
      { action: 'Select All', keys: 'Mod+A' },
      { action: 'Select the Row', keys: 'Shift+Space' },
      { action: 'Select the Column', keys: 'Ctrl+Space' },
      { action: 'Find a Column', keys: 'Mod+J' },
      { action: 'Peek at the Referenced Row', keys: 'Mod+I' },
      { action: 'Copy', keys: 'Mod+C' },
      { action: 'Edit the Cell', keys: 'F2' },
      { action: 'Set the Cell to NULL', keys: 'Backspace' },
      { action: 'Mark the Rows for Delete', keys: 'Mod+Backspace' },
      { action: 'Collapse the Selection', keys: 'Esc' },
      { action: 'Transpose', keys: 'Ctrl+Mod+T', pc: 'Mod+Shift+T' },
      { action: 'Apply in the Cell Editor', keys: 'Mod+Enter' },
      { action: 'Focus the Table Filter', keys: 'Mod+L' },
      { action: 'Show or Hide the Table Structure', keys: 'Alt+Mod+S' },
      { action: 'Suggestions in the Table Filter', keys: 'Ctrl+Space' },
    ],
  },
  {
    title: 'Diagram and Connections',
    shortcuts: [
      { action: 'Undo in the Diagram', keys: 'Mod+Z' },
      { action: 'Delete the Selected Connection', keys: 'Mod+Backspace', pc: 'Delete' },
    ],
  },
];
