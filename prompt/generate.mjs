import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { generateSystemPrompt } from '@openuidev/lang-core';

const examples = ['signup', 'insights'].map(name => {
  const program = readFileSync(new URL(`../examples/${name}.oui`, import.meta.url), 'utf8');
  return `\`\`\`openui-lang\n${program.trimEnd()}\n\`\`\``;
});

/** Pass only trusted tool descriptors also authorized in the native session. */
export function runePrompt(library, { tools = [], editMode = false } = {}) {
  const prompt = generateSystemPrompt({
    library,
    promptOptions: {
      examples,
      bindings: true,
      builtinFunctions: true,
      editMode,
      tools,
      toolCalls: tools.length > 0,
      additionalRules: [
        'Use only the listed components. TextContent displays plain text.',
        'Give each form a unique name and each field a unique name in its form.',
        'Use the primary variant for a form submit button and secondary for cancel. Give both explicit actions. Omit type unless the action is destructive.',
      ],
    },
  });
  // lang-core 1.3 describes the React button default even for custom libraries.
  return prompt.replace(
    'Buttons without an action automatically send their label to the assistant (equivalent to @ToAssistant(label)).',
    'Always provide an explicit action. Buttons without an action are disabled.',
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  console.log(runePrompt(JSON.parse(readFileSync(0, 'utf8'))));
}
