import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createParser } from '@openuidev/lang-core';
import { runePrompt } from './generate.mjs';

const library = JSON.parse(execFileSync('cargo', ['run', '--locked', '--quiet', '--example', 'spec'], {
  cwd: new URL('..', import.meta.url), encoding: 'utf8',
}));

test('the actual server prompt preserves native signatures and capabilities', () => {
  const prompt = runePrompt(library);
  assert.equal(library.root, 'Stack');
  for (const { signature } of Object.values(library.components)) {
    assert.ok(prompt.includes(signature), signature);
  }
  for (const name of ['Input', 'Select']) {
    assert.match(library.components[name].signature, /\$binding<string>/);
  }
  assert.doesNotMatch(prompt, /automatically send their label|## Mutation|## Query/);
  assert.match(prompt, /Buttons without an action are disabled/);
  assert.doesNotMatch(prompt, /button to "(submit|button)"/);
  assert.match(prompt, /primary variant for a form submit button and secondary for cancel/);
  const { properties } = library.schema.$defs.Button;
  assert.ok(['primary', 'secondary'].every(v => properties.variant.enum.includes(v)));
  assert.deepEqual(properties.type.enum, ['normal', 'destructive']);
  const connected = runePrompt(library, { tools: [{ name: 'load_orders', description: 'Read orders', inputSchema: {}, outputSchema: {} }] });
  assert.match(connected, /load_orders/);
  assert.match(connected, /@Run\(/);
});

test('the upstream parser accepts each native example with the exported property order', () => {
  const parser = createParser(library.schema, library.root);
  for (const name of ['signup', 'insights']) {
    const source = readFileSync(new URL(`../examples/${name}.oui`, import.meta.url), 'utf8');
    const { root, meta } = parser.parse(source);
    assert.deepEqual(meta.errors, []);
    assert.deepEqual(meta.unresolved, []);
    assert.ok(root);
  }
});
