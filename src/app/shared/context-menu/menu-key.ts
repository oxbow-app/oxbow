/** ⇧F10 or the ContextMenu key: the keyboard way to open the context menu of the focused element. */
export function isMenuKey(event: KeyboardEvent): boolean {
  return (event.key === 'F10' && event.shiftKey) || event.key === 'ContextMenu';
}

/** Where a keyboard-opened menu appears: the bottom-left corner of `element`, in window coordinates. */
export function menuAnchor(element: Element): { x: number; y: number } {
  const box = element.getBoundingClientRect();
  return { x: box.left, y: box.bottom };
}
