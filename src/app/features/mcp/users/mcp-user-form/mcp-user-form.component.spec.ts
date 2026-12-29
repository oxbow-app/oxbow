import { ComponentFixture, TestBed } from '@angular/core/testing';
import { McpUserFormComponent } from './mcp-user-form.component';

describe('McpUserFormComponent', () => {
  let fixture: ComponentFixture<McpUserFormComponent>;
  let cancelled: number;

  const el = (): HTMLElement => fixture.nativeElement;
  const button = (label: string): HTMLButtonElement =>
    [...el().querySelectorAll('button')].find((each) => each.textContent?.trim() === label)!;

  beforeEach(async () => {
    cancelled = 0;
    fixture = TestBed.createComponent(McpUserFormComponent);
    fixture.componentRef.setInput('connectionId', 'c1');
    fixture.componentRef.setInput('connectionName', 'Shop');
    fixture.componentInstance.cancelled.subscribe(() => cancelled++);
    fixture.autoDetectChanges();
    await fixture.whenStable();
  });

  it('does not blur the empty user field when Cancel is pressed, so no message flashes', async () => {
    const user = el().querySelector<HTMLInputElement>('input')!;
    document.body.append(el());
    user.focus();

    const press = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    button('Cancel').dispatchEvent(press);
    // A real browser moves the focus on an unprevented mousedown; mimic that here.
    if (!press.defaultPrevented) user.blur();
    button('Cancel').click();
    await fixture.whenStable();

    expect(press.defaultPrevented).toBe(true);
    expect(cancelled).toBe(1);
    expect(el().textContent).not.toContain('Enter the database user agents log in as.');
    el().remove();
  });
});
