import path from 'node:path';
import { includeIgnoreFile } from '@eslint/compat';
import oxlint from 'eslint-plugin-oxlint';
import svelte from 'eslint-plugin-svelte';
import { defineConfig } from 'eslint/config';
import ts from 'typescript-eslint';
import svelteConfig from './svelte.config.js';

// ESLint only checks .svelte templates. JS and TS are linted by oxlint
// (.oxlintrc.json), and formatting is done by oxfmt (.oxfmtrc.json).
// buildFromOxlintConfigFile turns off every ESLint rule that oxlint covers,
// so the two configs cannot disagree.
const gitignorePath = path.resolve(import.meta.dirname, '.gitignore');

export default defineConfig(
	includeIgnoreFile(gitignorePath),
	svelte.configs.recommended,
	{
		files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
		languageOptions: {
			parserOptions: {
				projectService: true,
				extraFileExtensions: ['.svelte'],
				parser: ts.parser,
				svelteConfig
			}
		}
	},
	...oxlint.buildFromOxlintConfigFile('.oxlintrc.json')
);
