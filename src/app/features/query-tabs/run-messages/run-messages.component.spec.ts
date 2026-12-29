import { TestBed } from '@angular/core/testing';
import { RunMessage } from '@query-tabs/models/run-message';
import { RunMessagesComponent } from './run-messages.component';

describe('RunMessagesComponent', () => {
  function render(messages: RunMessage[]): HTMLElement {
    const fixture = TestBed.createComponent(RunMessagesComponent);
    fixture.componentRef.setInput('messages', messages);
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  it('lists server messages under their statement with a level per severity', () => {
    const element = render([
      {
        id: 1,
        kind: 'succeeded',
        label: '1. DO',
        text: 'Done',
        elapsedMs: 3,
        serverMessages: [
          { severity: 'NOTICE', message: 'hi 1', detail: null, hint: null, code: '00000' },
          { severity: 'WARNING', message: 'w', detail: 'why', hint: 'try this', code: '01000' },
        ],
      },
    ]);

    const lines = Array.from(element.querySelectorAll('.server'));
    expect(lines.map((line) => line.getAttribute('data-level'))).toEqual(['muted', 'warning']);
    expect(lines[0].textContent).toContain('hi 1');
    expect(lines[1].textContent).toContain('Detail: why');
    expect(lines[1].textContent).toContain('Hint: try this');
  });

  it('shows no server list for a statement without messages', () => {
    const element = render([
      {
        id: 1,
        kind: 'succeeded',
        label: '1. SELECT',
        text: '1 row',
        elapsedMs: 1,
        serverMessages: [],
      },
    ]);

    expect(element.querySelector('.server-messages')).toBeNull();
  });
});
