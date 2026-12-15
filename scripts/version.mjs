import { readFileSync, writeFileSync } from 'node:fs';

const read = path => readFileSync(path, 'utf8');
const { version } = JSON.parse(read('package.json'));
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`Expected a stable release, got ${version}`);
const write = process.argv.includes('--write');
const tag = `v${version}`;

// Only change the renderer package, not Rune pins, the playground, or the
// component schema version used to restore saved messages.
function sync(path, pattern, next) {
  const before = read(path);
  if (!before.match(pattern)) throw new Error(`Missing release reference in ${path}`);
  const after = before.replace(pattern, (_, prefix) => prefix + next);
  if (before === after) return;
  if (!write) throw new Error(`${path} is not on ${tag}. Run npm run version-packages.`);
  writeFileSync(path, after);
}

for (const path of ['Cargo.toml', 'Cargo.lock']) {
  sync(path, /^(name = "openui-rune"\r?\nversion = ")[^"]+/m, version);
}
for (const path of ['starter/Cargo.toml', 'README.md', 'docs/content/index.mdx', 'docs/content/quickstart.md', 'docs/content/custom-components.md']) {
  sync(path, /(openui-rune --tag |openui-rune", tag = "|openui-rune\/tree\/)v\d+\.\d+\.\d+/g, tag);
}

const [, latest] = read('CHANGELOG.md').split(/^## /m, 2);
const [heading, ...body] = latest?.split(/\r?\n/) ?? [];
const notes = body.join('\n').trim();
if (heading !== version || !notes) throw new Error(`Expected release notes for ${tag}`);
if (process.argv.includes('--notes')) console.log(notes);
