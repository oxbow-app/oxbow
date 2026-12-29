import { EditPreview } from '@row-edits/ipc/edit-preview';

/** The rendered statements as one script, one statement per line, each ending in `;`. */
export function previewText(previews: readonly EditPreview[]): string {
  return previews.map((preview) => `${preview.rendered};`).join('\n');
}
