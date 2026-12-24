# Repository Guidelines

## Project Structure & Module Organization

Qitu (栖图) is an offline image organizer. Keep search, color analysis, and layout algorithms in `src/core/`, library persistence in `src/storage/`, and React components in `src/ui/`. The browser entry point is `src/main.tsx`. Keep interface artwork and styles under `src/`. Build and benchmark scripts live in `scripts/`, with automated checks in `tests/`. Treat `dist/` as generated output.

## Build, Test, and Development Commands

Use Node.js 24 or newer. Run these commands from the repository root.

- `npm ci` installs the locked dependencies.
- `npm start` builds and serves the app on loopback. Restart after editing.
- `npm run build` produces the standalone `dist/Qitu.html`.
- `npm run check` checks TypeScript. Run `npm run lint` to check formatting and `npm run format` to apply Prettier.
- `npm test` runs the Node.js test suite. Use `npm run bench` to measure search performance on synthetic data.

## Coding Style & Naming Conventions

Use strict TypeScript, two spaces, single quotes, and semicolons. Use PascalCase for components and types, camelCase for functions and variables, and descriptive lowercase names for utility modules. Keep user-facing copy in Simplified Chinese. Keep expensive image processing off the UI thread.

## Testing Guidelines

Place regression tests in `tests/*.test.mjs` using `node:test` and strict assertions. No coverage threshold is configured. Exercise duplicate imports, search filters, and reopening a library when changing storage. Use generated fixtures and temporary directories. For UI changes, install Chromium with `npx playwright install chromium` and run `npm run test:browser`.

## Commits & Pull Requests

No Git history was available when this guide was written. Use short imperative subjects such as `Fix duplicate imports after restore`. Describe the behavior change, link related issues, and list verification commands. Include screenshots for UI changes and before-and-after timings for performance changes.

## Privacy & Licensing

Keep originals, thumbnails, and personal libraries out of commits. Preserve offline operation, the AGPL-3.0-only license, and access to the corresponding source from the built app.
