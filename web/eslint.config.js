// ESLint, for one rule (0.19, decision 0114): cognitive complexity per function, limit 15 (Sonar's definition and default),
// by eslint-plugin-sonarjs, over the page's TypeScript and its Svelte components' scripts. The gate's fast tier writes its
// findings as JSON (`pnpm complexity`); complexity.txt is their ratchet. At warn: a finding is an answer for the ratchet to
// read, never a failure of its own.
import sonarjs from 'eslint-plugin-sonarjs';
import tseslint from 'typescript-eslint';
import svelteParser from 'svelte-eslint-parser';

const rules = { 'sonarjs/cognitive-complexity': ['warn', 15] };

export default [
  { ignores: ['dist/**', 'node_modules/**'] },
  {
    files: ['src/**/*.ts'],
    languageOptions: { parser: tseslint.parser },
    plugins: { sonarjs },
    rules,
  },
  {
    files: ['src/**/*.svelte'],
    languageOptions: { parser: svelteParser, parserOptions: { parser: tseslint.parser } },
    plugins: { sonarjs },
    rules,
  },
];
