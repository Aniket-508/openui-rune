import { readFileSync, writeFileSync } from 'node:fs';

// Sampo bumps Cargo.toml, Cargo.lock and CHANGELOG.md. This keeps the Git tag
// pinned in the starter and install docs on the same release.
const read = path => readFileSync(path, 'utf8');
const version = read('Cargo.toml').match(/^name = "openui-rune"\r?\nversion = "([^"]+)"/m)?.[1];
if (!version) throw new Error('Cannot read the openui-rune version from Cargo.toml');
const tag = `v${version}`;
const write = process.argv.includes('--write');

for (const path of ['starter/Cargo.toml', 'README.md', 'docs/content/index.mdx', 'docs/content/quickstart.md', 'docs/content/custom-components.md']) {
  const before = read(path);
  const pattern = /(openui-rune --tag |openui-rune", tag = "|openui-rune\/tree\/)v\d+\.\d+\.\d+(?:-[\w.]+)?/g;
  if (!pattern.test(before)) throw new Error(`Missing release reference in ${path}`);
  const after = before.replace(pattern, (_, prefix) => prefix + tag);
  if (before === after) continue;
  if (!write) throw new Error(`${path} is not on ${tag}. Run node scripts/version.mjs --write.`);
  writeFileSync(path, after);
}

if (!new RegExp(`^## ${version.replaceAll('.', '\\.')}\\b`, 'm').test(read('CHANGELOG.md'))) {
  throw new Error(`CHANGELOG.md has no entry for ${version}`);
}
