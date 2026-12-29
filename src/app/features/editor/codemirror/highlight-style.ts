import { HighlightStyle } from '@codemirror/language';
import { tags } from '@lezer/highlight';

/** SQL token colors, all from the syntax tokens so both themes follow live. */
export const sqlHighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: 'var(--syntax-keyword)' },
  { tag: [tags.standard(tags.name), tags.function(tags.variableName)], color: 'var(--syntax-function)' },
  { tag: [tags.typeName, tags.standard(tags.typeName)], color: 'var(--syntax-type)' },
  { tag: [tags.string, tags.special(tags.string)], color: 'var(--syntax-string)' },
  { tag: [tags.number, tags.bool], color: 'var(--syntax-number)' },
  { tag: tags.null, color: 'var(--syntax-null)', fontStyle: 'italic' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--syntax-comment)', fontStyle: 'italic' },
  { tag: [tags.operator, tags.punctuation], color: 'var(--syntax-operator)' },
]);
