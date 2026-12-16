import { copyFile, readFile, writeFile } from 'node:fs/promises';

const output = new URL('./public/playground/', import.meta.url);
const entries = await Promise.all(['insights', 'signup', 'tickets', 'showcase'].map(async name => {
  const file = new URL(`../examples/${name}.oui`, import.meta.url);
  return [name, (await readFile(file, 'utf8')).trimEnd()];
}));
await writeFile(new URL('examples.js', output), `export default ${JSON.stringify(Object.fromEntries(entries))};\n`);
for (const file of ['index.html', 'preview.html', 'app.js', 'style.css']) {
  await copyFile(new URL(`../playground/ui/${file}`, import.meta.url), new URL(file, output));
}
