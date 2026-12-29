/**
 * A native menu item the frontend handles (Rust `menu::ACTIONS`): the payload of the `menu-action` event.
 * `quit` also comes from the window's close button.
 */
export type MenuAction =
  | 'newTab'
  | 'openAnything'
  | 'openFile'
  | 'save'
  | 'saveAs'
  | 'closeTab'
  | 'run'
  | 'runAll'
  | 'explain'
  | 'stop'
  | 'transpose'
  | 'toggleStructure'
  | 'openAgentActivity'
  | 'searchData'
  | 'backUp'
  | 'restore'
  | 'openProcesses'
  | 'openUsers'
  | 'disconnect'
  | 'actualSize'
  | 'zoomIn'
  | 'zoomOut'
  | 'quit'
  | 'checkForUpdates'
  | 'openKeyboardShortcuts';
