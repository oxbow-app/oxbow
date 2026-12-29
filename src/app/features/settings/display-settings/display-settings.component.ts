import { Component, computed, inject } from '@angular/core';
import { Appearance } from '@shared/appearance/appearance';
import { AppearanceService } from '@shared/appearance/appearance.service';
import { DarkTheme } from '@shared/appearance/dark-theme';
import { LightTheme } from '@shared/appearance/light-theme';
import {
  CODE_FONT_SIZES,
  DEFAULT_EDITOR_FONT_SIZE,
  DEFAULT_GRID_FONT_SIZE,
} from '@shared/display/code-font-sizes';
import { CODE_FONTS } from '@shared/display/code-fonts';
import { CodeFontService } from '@shared/display/code-font.service';
import { installedFonts } from '@shared/display/installed-fonts';
import { ZOOM_LEVELS } from '@shared/display/zoom-levels';
import { ZoomService } from '@shared/display/zoom.service';
import { ButtonComponent } from '@shared/button/button.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { platformName } from '@shared/platform/platform-name';
import { formatShortcut } from '@shared/platform/format-shortcut';
import { PLATFORM } from '@shared/platform/platform.token';

const APPEARANCES: readonly Segment<Appearance>[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
];

/** The themes of each mode, the default first. */
const LIGHT_THEMES: readonly { value: LightTheme; label: string }[] = [
  { value: 'mist', label: 'Mist' },
  { value: 'paper', label: 'Paper' },
];
const DARK_THEMES: readonly { value: DarkTheme; label: string }[] = [
  { value: 'graphite', label: 'Graphite' },
  { value: 'slate', label: 'Slate' },
];

/** Zoom levels as Settings shows them: "100%". */
const ZOOM_OPTIONS = ZOOM_LEVELS.map((level) => ({
  value: level,
  label: `${Math.round(level * 100)}%`,
}));

/**
 * How Oxbow looks, in Settings › General: the Appearance block (light or dark, the theme of each, and the zoom of the whole interface)
 * and the Code block (the font and text sizes of the SQL editor and the results grid).
 */
@Component({
  selector: 'app-display-settings',
  imports: [ButtonComponent, PopupButtonComponent, SegmentedControlComponent],
  templateUrl: './display-settings.component.html',
  styleUrls: ['../settings-blocks.css', './display-settings.component.css'],
})
export class DisplaySettingsComponent {
  private readonly zoomService = inject(ZoomService);
  private readonly codeFont = inject(CodeFontService);
  private readonly platform = inject(PLATFORM);
  private readonly appearance = inject(AppearanceService);
  private readonly appearances = APPEARANCES;
  private readonly lightThemes = LIGHT_THEMES;
  private readonly darkThemes = DARK_THEMES;
  /** Where System takes the appearance from: the system's name, or the desktop's settings on Linux. */
  private readonly systemSettings =
    this.platform === 'linux' ? 'your desktop settings' : platformName(this.platform);

  private readonly zoomOptions = ZOOM_OPTIONS;
  private readonly sizes = CODE_FONT_SIZES;
  private readonly defaultEditorSize = DEFAULT_EDITOR_FONT_SIZE;
  private readonly defaultGridSize = DEFAULT_GRID_FONT_SIZE;
  private readonly zoom = this.zoomService.zoom;
  private readonly family = this.codeFont.family;
  private readonly editorSize = this.codeFont.editorSize;
  private readonly gridSize = this.codeFont.gridSize;
  private readonly codeIsDefault = this.codeFont.isDefault;
  /** The zoom shortcuts, as this system writes them. */
  private readonly zoomKeys = {
    in: formatShortcut('Mod+=', this.platform),
    out: formatShortcut('Mod+-', this.platform),
    actual: formatShortcut('Mod+0', this.platform),
  };

  /** The fonts this system has, measured once; the chosen one stays listed even when it was removed. */
  private readonly installed = installedFonts(CODE_FONTS);
  private readonly fonts = computed(() => {
    const chosen = this.family();
    return chosen === null || this.installed.includes(chosen)
      ? this.installed
      : [...this.installed, chosen];
  });

  private setAppearance(appearance: Appearance): void {
    this.appearance.set(appearance);
  }

  private setLightTheme(event: Event): void {
    const value = (event.target as HTMLSelectElement).value;
    const theme = LIGHT_THEMES.find((option) => option.value === value);
    if (theme) {
      this.appearance.setLightTheme(theme.value);
    }
  }

  private setDarkTheme(event: Event): void {
    const value = (event.target as HTMLSelectElement).value;
    const theme = DARK_THEMES.find((option) => option.value === value);
    if (theme) {
      this.appearance.setDarkTheme(theme.value);
    }
  }

  private setZoom(event: Event): void {
    this.zoomService.set(Number((event.target as HTMLSelectElement).value));
  }

  private setFamily(event: Event): void {
    const family = (event.target as HTMLSelectElement).value;
    this.codeFont.setFamily(family === '' ? null : family);
  }

  private setEditorSize(event: Event): void {
    this.codeFont.setEditorSize(Number((event.target as HTMLSelectElement).value));
  }

  private setGridSize(event: Event): void {
    this.codeFont.setGridSize(Number((event.target as HTMLSelectElement).value));
  }

  private restoreCodeDefaults(): void {
    this.codeFont.restoreDefaults();
  }
}
