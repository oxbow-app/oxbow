import {
  Completion,
  CompletionContext as EditorCompletionContext,
  CompletionResult,
  CompletionSource,
} from '@codemirror/autocomplete';
import { syntaxTree } from '@codemirror/language';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { TableReference } from '@editor/models/table-reference';
import { CompletionContext, completionContextAt } from './completion-context';
import { parseTableReferences } from './parse-table-references';
import { statementSpanAt } from './statement-span-at';
import { formatIdentifier, needsQuotes, quoteCharacter, quoteIdentifier } from './quote-identifier';
import { findName, ResolvedTable, resolveReference, resolveTable } from './resolve-table';

/** The text before the cursor that is read to find the word and its qualifier; names are short. */
const LOOK_BEHIND = 400;
/** Tables of the statement whose columns an unqualified word offers; more than this is noise. */
const MAX_TABLES_FOR_COLUMNS = 6;
const SKIPPED_NODES = new Set(['String', 'LineComment', 'BlockComment']);

export type CompletionCatalog = {
  engine: EngineKind;
  names: SqlSchemaNames | undefined;
  loadColumns: SqlColumnLoader | undefined;
};

/**
 * The editor's table and column completion, next to the dialect's keyword completion. After `alias.` or
 * `table.` it lists that table's columns (loaded on demand); after `schema.` that schema's tables; on a bare
 * word the default schema's tables, the schema names and the columns of the tables the statement uses.
 * Names that need quotes in the engine are inserted quoted.
 */
export function createCompletionSource(catalog: CompletionCatalog): CompletionSource {
  return async (editorContext) => {
    const names = catalog.names;
    if (!names || isInsideStringOrComment(editorContext)) {
      return null;
    }
    const before = editorContext.state.doc.sliceString(
      Math.max(0, editorContext.pos - LOOK_BEHIND),
      editorContext.pos,
    );
    const context = completionContextAt(catalog.engine, before);
    if (context.qualifier.length === 0 && context.typed === '' && !editorContext.explicit) {
      return null;
    }
    const from = editorContext.pos - context.typed.length;
    const options =
      context.qualifier.length > 0
        ? await qualifiedOptions(catalog, names, context, editorContext)
        : await bareOptions(catalog, names, context, editorContext);
    if (options.length === 0) {
      return null;
    }
    return {
      from,
      to: closingQuoteEnd(catalog.engine, context, editorContext),
      options,
      validFor: context.quoted ? /^[^"`]*$/ : /^[\p{L}\p{N}_$]*$/u,
    } satisfies CompletionResult;
  };
}

/** Just past the closing quote that auto-closing brackets added after an opening one, so accepting replaces it. */
function closingQuoteEnd(
  engine: EngineKind,
  context: CompletionContext,
  editorContext: EditorCompletionContext,
): number {
  const { pos, state } = editorContext;
  const closes = context.quoted && state.doc.sliceString(pos, pos + 1) === quoteCharacter(engine);
  return closes ? pos + 1 : pos;
}

export function isInsideStringOrComment(editorContext: EditorCompletionContext): boolean {
  const node = syntaxTree(editorContext.state).resolveInner(editorContext.pos, -1);
  return SKIPPED_NODES.has(node.name);
}

/** What follows `a.`, `a.b.` or `"a".`. */
async function qualifiedOptions(
  catalog: CompletionCatalog,
  names: SqlSchemaNames,
  context: CompletionContext,
  editorContext: EditorCompletionContext,
): Promise<Completion[]> {
  const { engine } = catalog;
  const [first, second] = context.qualifier;
  if (context.qualifier.length === 2) {
    const table = resolveTable(names, first, second);
    return table ? columnOptions(catalog, table, context) : [];
  }
  const references = statementReferences(catalog, editorContext);
  const aliased = references.find(
    (reference) => reference.alias?.toLowerCase() === first.toLowerCase(),
  );
  const target = aliased ? resolveReference(names, aliased) : resolveTable(names, undefined, first);
  if (target) {
    return columnOptions(catalog, target, context);
  }
  const schema = findName(Object.keys(names.schemas), first);
  if (schema === undefined) {
    return [];
  }
  return names.schemas[schema].map((table) => nameOption(engine, table, 'class', context, 'table'));
}

/** What a word with no dot offers. */
async function bareOptions(
  catalog: CompletionCatalog,
  names: SqlSchemaNames,
  context: CompletionContext,
  editorContext: EditorCompletionContext,
): Promise<Completion[]> {
  const { engine } = catalog;
  const defaults =
    names.defaultSchema === undefined ? [] : (names.schemas[names.defaultSchema] ?? []);
  const tables = defaults.map((table) => nameOption(engine, table, 'class', context, 'table'));
  const schemas = Object.keys(names.schemas)
    .filter((schema) => schema !== names.defaultSchema)
    .map((schema) => nameOption(engine, schema, 'namespace', context, 'schema'));
  const used = statementReferences(catalog, editorContext)
    .flatMap((reference) => resolveReference(names, reference) ?? [])
    .slice(0, MAX_TABLES_FOR_COLUMNS);
  const columns =
    context.typed === ''
      ? []
      : (await Promise.all(used.map((table) => columnOptions(catalog, table, context)))).flat();
  return [...columns, ...tables, ...schemas];
}

function statementReferences(
  catalog: CompletionCatalog,
  editorContext: EditorCompletionContext,
): TableReference[] {
  const { state, pos } = editorContext;
  const span = statementSpanAt(state, pos);
  return parseTableReferences(
    catalog.engine,
    state.doc.sliceString(span.from, span.to),
    pos - span.from,
  );
}

/** The table's columns as completions; none when they cannot be loaded. */
async function columnOptions(
  catalog: CompletionCatalog,
  table: ResolvedTable,
  context: CompletionContext,
): Promise<Completion[]> {
  if (!catalog.loadColumns) {
    return [];
  }
  let columns: readonly ColumnMeta[];
  try {
    columns = await catalog.loadColumns(table.schema, table.table);
  } catch {
    return [];
  }
  return columns.map((column) => ({
    ...nameOption(catalog.engine, column.name, 'property', context, column.typeName),
    boost: column.isPrimaryKey ? 1 : 0,
  }));
}

/**
 * One completion for a catalog name. Typing an opening quote makes the label the quoted form so the typed text
 * still matches; otherwise the label is the plain name and only the inserted text is quoted, when it must be.
 */
function nameOption(
  engine: EngineKind,
  name: string,
  type: string,
  context: CompletionContext,
  detail: string,
): Completion {
  if (context.quoted) {
    const quoted = quoteIdentifier(engine, name);
    return { label: quoted, type, detail };
  }
  return needsQuotes(engine, name)
    ? { label: name, apply: formatIdentifier(engine, name), type, detail }
    : { label: name, type, detail };
}
