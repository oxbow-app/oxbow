/** `showModal()` where the engine has it (WKWebView), the `open` attribute where it does not (jsdom). */
export function showModal(dialog: HTMLDialogElement): void {
  if (dialog.open) {
    return;
  }
  if (typeof dialog.showModal === 'function') {
    dialog.showModal();
    return;
  }
  dialog.setAttribute('open', '');
}
