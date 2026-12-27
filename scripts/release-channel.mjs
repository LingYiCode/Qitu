// SPDX-License-Identifier: AGPL-3.0-only
export function releaseChannel(tag) {
  const number = '(?:0|[1-9][0-9]*)';
  const item = `(?:${number}|[0-9]*[a-zA-Z-][a-zA-Z0-9-]*)`;
  const pre = `(-${item}(?:\\.${item})*)?`;
  const metadata = '(?:\\+[a-zA-Z0-9-]+(?:\\.[a-zA-Z0-9-]+)*)?';
  const version = new RegExp(`^v${number}\\.${number}\\.${number}${pre}${metadata}$`).exec(tag);
  if (!version) return 'none';
  return version[1] ? 'prerelease' : 'stable';
}
