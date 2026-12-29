import { ColumnDef, SchemaChange } from '@diagram/ipc/schema-change';
import { DiagramTable, SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { ForeignKey, StructureColumn } from '@structure/ipc/table-structure';
import { defaultConstraintName } from '@diagram/changes/default-constraint-name';
import { foreignKeyId } from '@diagram/changes/foreign-key-id';
import { ChangeMark } from '@diagram/models/change-mark';
import { PendingView } from '@diagram/models/pending-view';

/**
 * `diagram` as it will be once `changes` are applied, in order, with what each change touched marked. A table,
 * column, key or index that a change adds and a later one drops is gone, as if never added; one that existed is
 * kept and marked `dropped`. A table any change touches is marked `edited`, unless it is new.
 */
export function applyPendingChanges(
  diagram: SchemaDiagram,
  changes: readonly SchemaChange[],
): PendingView {
  const view = new PendingViewBuilder(diagram);
  for (const change of changes) {
    view.apply(change);
  }
  return view.build();
}

/** The view being built; every change replaces the objects it touches, so `diagram` itself is never changed. */
class PendingViewBuilder {
  private tables: DiagramTable[];
  private foreignKeys: ForeignKey[];
  private readonly tableMarks = new Map<string, ChangeMark>();
  private readonly columnMarks = new Map<string, Map<string, ChangeMark>>();
  private readonly foreignKeyMarks = new Map<string, ChangeMark>();
  private readonly indexMarks = new Map<string, Map<string, ChangeMark>>();
  private readonly originalNames = new Map<string, string>();

  constructor(private readonly diagram: SchemaDiagram) {
    this.tables = diagram.tables;
    this.foreignKeys = diagram.foreignKeys;
  }

  build(): PendingView {
    return {
      diagram: { ...this.diagram, tables: this.tables, foreignKeys: this.foreignKeys },
      tables: this.tableMarks,
      columns: this.columnMarks,
      foreignKeys: this.foreignKeyMarks,
      indexes: this.indexMarks,
      originalNames: this.originalNames,
    };
  }

  apply(change: SchemaChange): void {
    switch (change.kind) {
      case 'createTable':
        return this.createTable(change.table, change.columns, change.primaryKey);
      case 'renameTable':
        return this.renameTable(change.table, change.newName);
      case 'dropTable':
        return this.dropTable(change.table);
      case 'setTableComment':
        return this.setTableComment(change.table, change.comment);
      case 'addColumn':
        return this.addColumn(change.table, change.column);
      case 'renameColumn':
        return this.renameColumn(change.table, change.column, change.newName);
      case 'dropColumn':
        return this.dropColumn(change.table, change.column);
      case 'alterColumn':
        return this.alterColumn(change.table, change.after);
      case 'addForeignKey':
        return this.addForeignKey({
          name: change.name ?? defaultConstraintName(change.table, change.columns, 'fkey'),
          schema: this.diagram.schema,
          table: change.table,
          columns: change.columns,
          referencedSchema: this.diagram.schema,
          referencedTable: change.referencedTable,
          referencedColumns: change.referencedColumns,
          onUpdate: change.onUpdate,
          onDelete: change.onDelete,
        });
      case 'dropForeignKey':
        return this.dropForeignKey(change.table, change.name);
      case 'createIndex':
        return this.createIndex(
          change.table,
          change.name ??
            defaultConstraintName(change.table, change.columns, change.unique ? 'key' : 'idx'),
          change.columns,
          change.unique,
        );
      case 'dropIndex':
        return this.dropIndex(change.table, change.name);
    }
  }

  private createTable(name: string, columns: readonly ColumnDef[], primaryKey: string[]): void {
    this.tables = [
      ...this.tables,
      {
        name,
        kind: 'table',
        comment: null,
        columns: columns.map((column) => structureColumn(column, primaryKey.includes(column.name))),
        primaryKey: primaryKey.length > 0 ? { name: `${name}_pkey`, columns: primaryKey } : null,
        indexes: [],
      },
    ];
    this.tableMarks.set(name, 'added');
  }

  private renameTable(name: string, newName: string): void {
    const schema = this.diagram.schema;
    this.tables = this.tables.map((table) =>
      table.name === name ? { ...table, name: newName } : table,
    );
    this.foreignKeys = this.foreignKeys.map((key) => {
      const renamed = key.table === name ? { ...key, table: newName } : key;
      return renamed.referencedSchema === schema && renamed.referencedTable === name
        ? { ...renamed, referencedTable: newName }
        : renamed;
    });
    for (const [id, mark] of [...this.foreignKeyMarks]) {
      const [table, key] = id.split('\u0000');
      if (table === name) {
        this.foreignKeyMarks.delete(id);
        this.foreignKeyMarks.set(foreignKeyId(newName, key), mark);
      }
    }
    renameKey(this.columnMarks, name, newName);
    renameKey(this.indexMarks, name, newName);
    renameKey(this.tableMarks, name, newName);
    this.touch(newName);
    const original = this.originalNames.get(name) ?? name;
    this.originalNames.delete(name);
    if (original !== newName) {
      this.originalNames.set(newName, original);
    }
  }

  private dropTable(name: string): void {
    const schema = this.diagram.schema;
    const touches = (key: ForeignKey): boolean =>
      key.table === name || (key.referencedSchema === schema && key.referencedTable === name);
    for (const key of this.foreignKeys.filter(touches)) {
      this.dropForeignKey(key.table, key.name);
    }
    this.columnMarks.delete(name);
    this.indexMarks.delete(name);
    if (this.tableMarks.get(name) === 'added') {
      this.tables = this.tables.filter((table) => table.name !== name);
      this.tableMarks.delete(name);
      return;
    }
    this.tableMarks.set(name, 'dropped');
  }

  private setTableComment(table: string, comment: string | null): void {
    this.updateTable(table, (current) => ({ ...current, comment: comment || null }));
    this.touch(table);
  }

  private addColumn(table: string, column: ColumnDef): void {
    this.updateTable(table, (current) => ({
      ...current,
      columns: [...current.columns, structureColumn(column, false)],
    }));
    marksOf(this.columnMarks, table).set(column.name, 'added');
    this.touch(table);
  }

  private renameColumn(table: string, column: string, newName: string): void {
    const schema = this.diagram.schema;
    const rename = (names: string[]): string[] =>
      names.map((name) => (name === column ? newName : name));
    this.updateTable(table, (current) => ({
      ...current,
      columns: current.columns.map((candidate) =>
        candidate.name === column ? { ...candidate, name: newName } : candidate,
      ),
      primaryKey: current.primaryKey && {
        ...current.primaryKey,
        columns: rename(current.primaryKey.columns),
      },
      indexes: current.indexes.map((index) => ({ ...index, columns: rename(index.columns) })),
    }));
    this.foreignKeys = this.foreignKeys.map((key) => {
      const own = key.table === table ? { ...key, columns: rename(key.columns) } : key;
      return own.referencedSchema === schema && own.referencedTable === table
        ? { ...own, referencedColumns: rename(own.referencedColumns) }
        : own;
    });
    const marks = marksOf(this.columnMarks, table);
    renameKey(marks, column, newName);
    if (!marks.has(newName)) {
      marks.set(newName, 'edited');
    }
    this.touch(table);
  }

  private dropColumn(table: string, column: string): void {
    const marks = marksOf(this.columnMarks, table);
    this.touch(table);
    if (marks.get(column) === 'added') {
      this.updateTable(table, (current) => ({
        ...current,
        columns: current.columns.filter((candidate) => candidate.name !== column),
      }));
      marks.delete(column);
      return;
    }
    marks.set(column, 'dropped');
  }

  private alterColumn(table: string, after: ColumnDef): void {
    this.updateTable(table, (current) => ({
      ...current,
      columns: current.columns.map((column) =>
        column.name === after.name
          ? {
              ...column,
              dataType: after.dataType,
              nullable: after.nullable,
              default: after.default,
              comment: after.comment || null,
            }
          : column,
      ),
    }));
    const marks = marksOf(this.columnMarks, table);
    if (!marks.has(after.name)) {
      marks.set(after.name, 'edited');
    }
    this.touch(table);
  }

  private addForeignKey(key: ForeignKey): void {
    this.foreignKeys = [...this.foreignKeys, key];
    this.foreignKeyMarks.set(foreignKeyId(key.table, key.name), 'added');
    this.touch(key.table);
  }

  private dropForeignKey(table: string, name: string): void {
    const id = foreignKeyId(table, name);
    this.touch(table);
    if (this.foreignKeyMarks.get(id) === 'added') {
      this.foreignKeys = this.foreignKeys.filter((key) => key.table !== table || key.name !== name);
      this.foreignKeyMarks.delete(id);
      return;
    }
    this.foreignKeyMarks.set(id, 'dropped');
  }

  private createIndex(table: string, name: string, columns: string[], unique: boolean): void {
    this.updateTable(table, (current) => ({
      ...current,
      indexes: [
        ...current.indexes,
        { name, columns, unique, primary: false, method: '', predicate: null },
      ],
    }));
    marksOf(this.indexMarks, table).set(name, 'added');
    this.touch(table);
  }

  private dropIndex(table: string, name: string): void {
    const marks = marksOf(this.indexMarks, table);
    this.touch(table);
    if (marks.get(name) === 'added') {
      this.updateTable(table, (current) => ({
        ...current,
        indexes: current.indexes.filter((index) => index.name !== name),
      }));
      marks.delete(name);
      return;
    }
    marks.set(name, 'dropped');
  }

  private updateTable(name: string, update: (table: DiagramTable) => DiagramTable): void {
    this.tables = this.tables.map((table) => (table.name === name ? update(table) : table));
  }

  /** Marks `table` edited, unless a change already marked it (new or dropped). */
  private touch(table: string): void {
    if (!this.tableMarks.has(table)) {
      this.tableMarks.set(table, 'edited');
    }
  }
}

function structureColumn(column: ColumnDef, isPrimaryKey: boolean): StructureColumn {
  return {
    name: column.name,
    dataType: column.dataType,
    nullable: column.nullable,
    default: column.default,
    comment: column.comment,
    identity: column.autoIncrement ? 'autoIncrement' : null,
    generated: null,
    onUpdate: column.onUpdate,
    collation: column.collation,
    isPrimaryKey,
  };
}

/** The marks of one table's columns or indexes, created empty the first time. */
function marksOf(
  byTable: Map<string, Map<string, ChangeMark>>,
  table: string,
): Map<string, ChangeMark> {
  const existing = byTable.get(table);
  if (existing !== undefined) {
    return existing;
  }
  const marks = new Map<string, ChangeMark>();
  byTable.set(table, marks);
  return marks;
}

/** Moves the entry under `from` to `to`, if there is one. */
function renameKey<T>(map: Map<string, T>, from: string, to: string): void {
  const value = map.get(from);
  if (value === undefined) {
    return;
  }
  map.delete(from);
  map.set(to, value);
}
