#!/usr/bin/env node
// Writes the notices Settings > General shows under Third-Party Licenses
// (src/app/features/settings/third-party-licenses/third-party-licenses.txt): every Rust crate the app and
// oxbow-mcp ship (normal dependencies, on every platform) and every npm package in the production bundle. Run it before a release, after `npx ng build`, whose 3rdpartylicenses.txt lists the npm side:
//
//   npx ng build && node scripts/third-party-licenses.mjs
//
// Identical license texts are written once, followed by the crates that use them, so the file stays readable.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const npmNotices = join(root, 'dist/oxbow/3rdpartylicenses.txt');
const output = join(
  root,
  'src/app/features/settings/third-party-licenses/third-party-licenses.txt',
);
const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense)/i;
const RULE = '-'.repeat(80);

/** The crates reachable from the app's package through normal (shipped) dependencies, sorted by name. */
function shippedCrates() {
  const metadata = JSON.parse(
    execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], {
      cwd: join(root, 'src-tauri'),
      maxBuffer: 256 * 1024 * 1024,
    }).toString(),
  );
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const rootId = metadata.resolve.root;
  const seen = new Set();
  const pending = [rootId];
  while (pending.length > 0) {
    const id = pending.pop();
    if (seen.has(id)) {
      continue;
    }
    seen.add(id);
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((kind) => kind.kind === null)) {
        pending.push(dep.pkg);
      }
    }
  }
  seen.delete(rootId);
  return [...seen]
    .map((id) => packages.get(id))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

/** The license files a crate ships next to its manifest, joined; empty when it has none. */
function licenseText(crate) {
  const folder = dirname(crate.manifest_path);
  return readdirSync(folder)
    .filter((name) => LICENSE_FILE.test(name))
    .sort()
    .map((name) => readFileSync(join(folder, name), 'utf8').trim())
    .join('\n\n');
}

function rustSection() {
  const byText = new Map();
  const withoutText = [];
  for (const crate of shippedCrates()) {
    const label = `${crate.name} ${crate.version} (${crate.license ?? 'no license field'})`;
    const text = licenseText(crate);
    if (text === '') {
      withoutText.push(label);
      continue;
    }
    // Spacing differs between copies of the same license; the text is compared without it.
    const key = text.replace(/\s+/g, ' ');
    const entry = byText.get(key) ?? { text, crates: [] };
    entry.crates.push(label);
    byText.set(key, entry);
  }
  const blocks = [...byText.values()].map(
    ({ text, crates }) => `${RULE}\nUsed by: ${crates.join(', ')}\n\n${text}\n`,
  );
  if (withoutText.length > 0) {
    blocks.push(
      `${RULE}\nThese crates ship no license file; their license is the one named, whose standard text ` +
        `applies:\n\n${withoutText.join('\n')}\n`,
    );
  }
  return blocks.join('\n');
}

/**
 * Angular's notices, one block per package sorted by name. Angular lists them in the order the bundle loads them,
 * which changes with the app's code, so sorting keeps the file the same while the dependencies are.
 */
function npmSection() {
  const blocks = readFileSync(npmNotices, 'utf8')
    .split(RULE)
    .map((block) => block.trim())
    .filter((block) => block !== '');
  const name = (block) => block.split('\n', 1)[0];
  return blocks
    .sort((a, b) => name(a).localeCompare(name(b)))
    .map((block) => `${RULE}\n${block}\n`)
    .join('\n');
}

if (!existsSync(npmNotices)) {
  console.error('Run `npx ng build` first: it writes dist/oxbow/3rdpartylicenses.txt.');
  process.exit(1);
}

const notices = [
  'Oxbow uses the open source software below. Each part is listed with its license.',
  '',
  'RUST CRATES',
  '',
  rustSection(),
  '',
  'JAVASCRIPT PACKAGES',
  '',
  npmSection(),
  '',
].join('\n');
writeFileSync(output, notices);
console.log(`Wrote ${output} (${Math.round(notices.length / 1024)} KB).`);
