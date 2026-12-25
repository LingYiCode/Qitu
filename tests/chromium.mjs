// SPDX-License-Identifier: AGPL-3.0-only
import { existsSync } from 'node:fs';
import { delimiter, join, resolve } from 'node:path';
import { chromium } from 'playwright';

export function chromiumOptions() {
  const env = { ...process.env };
  const libs = resolve('.qitu-tools/sysroot/usr/lib/x86_64-linux-gnu');
  if (process.platform === 'linux' && existsSync(libs)) {
    env.LD_LIBRARY_PATH = [libs, env.LD_LIBRARY_PATH].filter(Boolean).join(delimiter);
    const fonts = resolve('.qitu-tools/fonts.conf');
    if (existsSync(fonts)) env.FONTCONFIG_FILE = fonts;
  }
  const windows =
    process.platform === 'win32'
      ? [env.ProgramFiles, env['ProgramFiles(x86)'], env.LOCALAPPDATA]
          .filter(Boolean)
          .flatMap((dir) => [
            join(dir, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
            join(dir, 'Google', 'Chrome', 'Application', 'chrome.exe'),
          ])
      : [];
  const executablePath =
    env.QITU_BROWSER ??
    [
      ...windows,
      '/usr/bin/chromium',
      '/usr/bin/google-chrome',
      '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    ].find((file) => existsSync(file));
  return { executablePath, headless: true, env };
}

// Playwright creates a disposable profile. Never use the user's browser data.
export async function launchChromium() {
  return chromium.launch(chromiumOptions());
}
