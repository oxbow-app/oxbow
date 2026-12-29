import { Extension, StateEffect, StateField } from '@codemirror/state';
import { Decoration, DecorationSet, EditorView, ViewPlugin } from '@codemirror/view';
import { TableLink, TableLinkClick } from '@editor/models/table-link';

/** What the table links need from the editor that builds them. */
export type TableLinkOptions = {
  /** The catalog table named at `position` of `sql`, with the current engine and schema. */
  linkAt(sql: string, position: number): TableLink | undefined;
  /** Whether the platform's command key is held: ⌘ on macOS, Ctrl elsewhere. */
  isCommandKey(event: MouseEvent | KeyboardEvent): boolean;
  open(click: TableLinkClick): void;
};

type Range = { from: number; to: number };

const setLinkRange = StateEffect.define<Range | null>();
const linkMark = Decoration.mark({ class: 'cm-table-link' });

/** The underlined table name; any edit removes it. */
const linkField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(setLinkRange)) {
        const range = effect.value;
        return range === null
          ? Decoration.none
          : Decoration.set([linkMark.range(range.from, range.to)]);
      }
    }
    return transaction.docChanged ? Decoration.none : marks;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/**
 * Table names as links: while the command key is held, the table name under the pointer is underlined, and a
 * click on it opens the table (with ⌥, its structure) instead of placing the cursor.
 */
export function tableLinks(options: TableLinkOptions): Extension {
  const pointerTracker = ViewPlugin.fromClass(
    class {
      private pointer: { x: number; y: number } | null = null;

      constructor(private readonly view: EditorView) {}

      /** Underlines the table under the last pointer position, or nothing when the key is not held. */
      track(held: boolean, pointer: { x: number; y: number } | null = this.pointer): void {
        this.pointer = pointer;
        const position = held && pointer !== null ? this.view.posAtCoords(pointer) : null;
        const link =
          position === null ? undefined : options.linkAt(this.view.state.doc.toString(), position);
        this.show(link === undefined ? null : { from: link.from, to: link.to });
      }

      private show(range: Range | null): void {
        const shown = shownRange(this.view.state.field(linkField));
        if (range?.from === shown?.from && range?.to === shown?.to) {
          return;
        }
        this.view.dispatch({ effects: setLinkRange.of(range) });
      }
    },
    {
      eventHandlers: {
        mousemove(event) {
          this.track(options.isCommandKey(event), { x: event.clientX, y: event.clientY });
        },
        mouseleave() {
          this.track(false, null);
        },
        keydown(event) {
          this.track(options.isCommandKey(event));
        },
        keyup(event) {
          this.track(options.isCommandKey(event));
        },
        mousedown(event, view) {
          if (!options.isCommandKey(event) || event.button !== 0) {
            return false;
          }
          const position = view.posAtCoords({ x: event.clientX, y: event.clientY });
          const link =
            position === null ? undefined : options.linkAt(view.state.doc.toString(), position);
          if (link === undefined) {
            return false;
          }
          event.preventDefault();
          this.track(false, null);
          options.open({ schema: link.schema, table: link.table, structure: event.altKey });
          return true;
        },
      },
    },
  );
  return [linkField, pointerTracker];
}

/** The range a link decoration set underlines; null when it underlines nothing. */
function shownRange(marks: DecorationSet): Range | null {
  let shown: Range | null = null;
  marks.between(0, Number.MAX_SAFE_INTEGER, (from, to) => {
    shown = { from, to };
  });
  return shown;
}
