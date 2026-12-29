import { Component, output, resource } from '@angular/core';
import { ButtonComponent } from '@shared/button/button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

/**
 * The notices of the open source software Oxbow ships (`scripts/third-party-licenses.mjs` writes them), from
 * Settings > General. The text is a few megabytes, so it loads as its own chunk when the sheet opens.
 */
@Component({
  selector: 'app-third-party-licenses-sheet',
  imports: [ButtonComponent, SheetComponent],
  templateUrl: './third-party-licenses-sheet.component.html',
  styleUrl: './third-party-licenses-sheet.component.css',
})
export class ThirdPartyLicensesSheetComponent {
  /** Done or Esc: the parent removes the sheet. */
  readonly dismissed = output<void>();

  private readonly notices = resource({
    loader: () => import('./third-party-licenses.txt').then((file) => file.default),
  });
}
