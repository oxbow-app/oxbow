import { Component, computed, input } from '@angular/core';

/**
 * The statements a server administration change will run, shown before it is applied. Passwords arrive already
 * hidden. While the form is incomplete there is nothing to show, and `hint` says so.
 */
@Component({
  selector: 'app-sql-preview',
  template: `
    <span class="label" [id]="labelId">SQL</span>
    @if (error(); as error) {
      <p class="hint" role="alert">{{ error }}</p>
    } @else if (script(); as script) {
      <pre class="statements" tabindex="0" [attr.aria-labelledby]="labelId">{{ script }}</pre>
    } @else {
      <p class="hint">{{ loading() ? 'Building the SQL…' : hint() }}</p>
    }
  `,
  styleUrl: './sql-preview.component.css',
})
export class SqlPreviewComponent {
  /** The statements, or undefined while there are none to show. */
  readonly statements = input<readonly string[] | undefined>(undefined);
  readonly loading = input(false);
  /** Why the SQL can't be built, from the backend. */
  readonly error = input<string | null>(null);
  /** What to fill in before there is SQL to show. */
  readonly hint = input('Fill in the form to see the SQL.');

  private readonly labelId = `sql-preview-${crypto.randomUUID()}`;
  private readonly script = computed(() => {
    const statements = this.statements();
    return statements && statements.length > 0 ? `${statements.join(';\n')};` : null;
  });
}
