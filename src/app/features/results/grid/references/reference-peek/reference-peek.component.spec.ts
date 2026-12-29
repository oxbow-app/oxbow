import { ComponentFixture, TestBed } from '@angular/core/testing';
import { KeyRow } from '@core/ipc/common/key-row';
import { RowsRequest } from '@results/grid/references/models/row-references';
import { ReferencePeekComponent } from './reference-peek.component';

const REQUEST: RowsRequest = {
  table: { schema: 'public', table: 'customers' },
  key: [['id', { type: 'int', value: 9 }]],
};

const CUSTOMER: KeyRow = {
  columns: [
    { name: 'name', typeName: 'text', nullable: true, isPrimaryKey: false },
    { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
  ],
  values: [
    { type: 'text', value: 'Ada' },
    { type: 'int', value: 9 },
  ],
  ambiguous: false,
};

describe('ReferencePeekComponent', () => {
  let fixture: ComponentFixture<ReferencePeekComponent>;

  async function show(load: () => Promise<KeyRow>): Promise<HTMLElement> {
    fixture = TestBed.createComponent(ReferencePeekComponent);
    fixture.componentRef.setInput('anchor', '--peek');
    fixture.componentRef.setInput('request', REQUEST);
    fixture.componentRef.setInput('load', load);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  const texts = (host: HTMLElement, selector: string) =>
    [...host.querySelectorAll(selector)].map((element) => element.textContent?.trim());

  it('lists the referenced row, the key column first', async () => {
    const host = await show(() => Promise.resolve(CUSTOMER));

    expect(texts(host, '.column')).toEqual(['id', 'name']);
    expect(texts(host, 'dd')).toEqual(['9', 'Ada']);
    expect(host.querySelector('.name')?.textContent).toBe('customers');
  });

  it('says when no row has the key', async () => {
    const host = await show(() => Promise.resolve({ ...CUSTOMER, values: null }));

    expect(host.querySelector('.note')?.textContent).toContain('No row in customers has this key');
  });

  it('says when several rows have the key', async () => {
    const host = await show(() => Promise.resolve({ ...CUSTOMER, ambiguous: true }));

    expect(host.querySelector('.note')?.textContent).toContain('Several rows have this key');
  });

  it('shows why the row could not be read', async () => {
    const host = await show(() => Promise.reject({ kind: 'transport', message: 'gone' }));

    expect(host.querySelector('ox-error-message')).not.toBeNull();
  });

  it('asks to open the table filtered by the key', async () => {
    const host = await show(() => Promise.resolve(CUSTOMER));
    const opened: RowsRequest[] = [];
    fixture.componentInstance.open.subscribe((request) => opened.push(request));

    host.querySelector<HTMLButtonElement>('button[aria-label="Open in Tab"]')?.click();

    expect(opened).toEqual([REQUEST]);
  });
});
