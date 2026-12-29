// Builds the oxbow-mcp bridge in release mode for the target `tauri build` is building, and copies it to
// src-tauri/target/mcp-bridge/, the fixed path the bundles take it from (`bundle.macOS.files` in tauri.conf.json,
// `bundle.resources` in tauri.windows.conf.json, `bundle.linux.appimage.files` in tauri.linux.conf.json). Run by
// `beforeBuildCommand`, from the project root.
//
// Tauri passes the target in TAURI_ENV_TARGET_TRIPLE. Only a target other than this machine's goes to Cargo as
// `--target`: Cargo then writes under target/<triple>/, and passing the host's own triple would build every
// dependency a second time, apart from the app's.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const targetDir = join('src-tauri', 'target');
const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (.+)$/m)[1];
const target = process.env.TAURI_ENV_TARGET_TRIPLE ?? host;
const crossTarget = target === host ? [] : ['--target', target];
const fileName = target.includes('windows') ? 'oxbow-mcp.exe' : 'oxbow-mcp';
const bundled = join(targetDir, 'mcp-bridge');

// The bridge is built from the app's own package, so its build script runs first, and tauri-build stops
// there when a bundle resource is missing: an empty file stands in until the bridge is copied over it.
mkdirSync(bundled, { recursive: true });
if (!existsSync(join(bundled, fileName))) {
  writeFileSync(join(bundled, fileName), '');
}

execFileSync(
  'cargo',
  [
    'build',
    '--release',
    '--manifest-path',
    join('src-tauri', 'Cargo.toml'),
    '--bin',
    'oxbow-mcp',
    ...crossTarget,
  ],
  { stdio: 'inherit' },
);

const built = join(targetDir, ...(crossTarget.length ? [target] : []), 'release', fileName);
copyFileSync(built, join(bundled, fileName));
console.log(`oxbow-mcp for ${target} -> ${join(bundled, fileName)}`);
