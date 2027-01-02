import path from 'node:path';
import { includeIgnoreFile } from '@eslint/compat';
import oxlint from 'eslint-plugin-oxlint';
import svelte from 'eslint-plugin-svelte';
import { defineConfig } from 'eslint/config';
import ts from 'typescript-eslint';
import svelteConfig from './svelte.config.js';

// ESLint checks .svelte files: template rules from eslint-plugin-svelte, plus
// TypeScript rules for <script> blocks, which oxlint does not read.
// JS and TS files are linted by oxlint (.oxlintrc.json), and formatting is done
// by oxfmt (.oxfmtrc.json).
const gitignorePath = path.resolve(import.meta.dirname, '.gitignore');
const svelteFiles = ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'];

export default defineConfig(
	includeIgnoreFile(gitignorePath),
	svelte.configs.recommended,
	{
		files: svelteFiles,
		languageOptions: {
			parserOptions: {
				projectService: true,
				extraFileExtensions: ['.svelte'],
				parser: ts.parser,
				svelteConfig
			}
		}
	},
	// Turns off ESLint rules that oxlint covers for JS and TS files. It keeps
	// no-unused-vars on for .svelte files, since oxlint does not read them.
	...oxlint.buildFromOxlintConfigFile('.oxlintrc.json'),
	// Later entries win, so these re-enable the TypeScript rules for .svelte
	// <script> blocks after the oxlint block above.
	// Only the rules are taken from the preset. Its parser would replace the Svelte parser.
	{
		files: svelteFiles,
		plugins: { '@typescript-eslint': ts.plugin },
		rules: Object.assign(
			{},
			...ts.configs.recommended.map((config) =>
				Object.fromEntries(
					Object.entries(config.rules ?? {}).filter(([name]) =>
						name.startsWith('@typescript-eslint/')
					)
				)
			)
		)
	}
);
