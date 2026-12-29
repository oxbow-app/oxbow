import { EditSession } from '@row-edits/models/edit-session';
import { imageTypeOf } from '@row-edits/value-viewers/bytes/image-type-of';
import { ValueView } from '@row-edits/value-viewers/models/value-view';
import { Segment } from '@shared/segmented-control/models/segment';

const JSON_VIEWS: readonly Segment<ValueView>[] = [
  { value: 'tree', label: 'Tree' },
  { value: 'text', label: 'Text' },
];
const BYTES_VIEWS: readonly Segment<ValueView>[] = [
  { value: 'hex', label: 'Hex' },
  { value: 'text', label: 'Text' },
];
const IMAGE_VIEWS: readonly Segment<ValueView>[] = [
  { value: 'image', label: 'Image' },
  ...BYTES_VIEWS,
];

/**
 * The ways the cell editor can show a value, first the one it opens with: a JSON value as a tree, bytes as
 * an image (PNG, JPEG, GIF or WebP) or a hex dump, and always the text field that edits it. Empty when the
 * text field is the only one (other types, NULL, a column default).
 */
export function valueViewsFor(session: EditSession): readonly Segment<ValueView>[] {
  const value = session.value;
  if (value === undefined || value.type === 'null') {
    return [];
  }
  if (session.type === 'json') {
    return JSON_VIEWS;
  }
  if (value.type !== 'bytes') {
    return [];
  }
  return imageTypeOf(value.value) === null ? BYTES_VIEWS : IMAGE_VIEWS;
}
