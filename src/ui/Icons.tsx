// SPDX-License-Identifier: AGPL-3.0-only
// Both native programs tint these line drawings with GPUI at display time.
const star = 'M12 2l3.1 6.2 6.9 1-5 4.9 1.2 6.9-6.2-3.3L5.8 21 7 14.1 2 9.2l6.9-1z';
export const paths = {
  menu: 'M3 5h18M3 12h18M3 19h18',
  settings:
    'M10 2h4l.7 2.6 1.8 1 2.6-.7 2 3.5-1.9 1.9v3.4l1.9 1.9-2 3.5-2.6-.7-1.8 1L14 22h-4l-.7-2.6-1.8-1-2.6.7-2-3.5 1.9-1.9v-3.4L2.9 8.4l2-3.5 2.6.7 1.8-1zM15.5 12a3.5 3.5 0 11-7 0 3.5 3.5 0 017 0',
  import: 'M12 2v12m-5-5 5 5 5-5M3 12v7a2 2 0 002 2h14a2 2 0 002-2v-7',
  compare:
    'M12 2v20M8 5H4a2 2 0 00-2 2v10a2 2 0 002 2h4M16 5h4a2 2 0 012 2v10a2 2 0 01-2 2h-4M2 16l4-4 2 2M16 13l2-2 4 4',
  link: 'M9 15l6-6M7 12l-2 2a4 4 0 005.7 5.7l3.1-3.1M17 12l2-2a4 4 0 00-5.7-5.7l-3.1 3.1',
  'library-case':
    'M3 9h18a1 1 0 011 1v9a2 2 0 01-2 2H4a2 2 0 01-2-2v-9a1 1 0 011-1M4 6h16M6 3h12M9 13h6',
  'folder-open':
    'M3 19V6a2 2 0 012-2h4l3 3h7a1 1 0 011 1v3M3 19l3-8h16l-3 8a1 1 0 01-1 1H4a1 1 0 01-1-1',
  'folder-plus':
    'M2 6a2 2 0 012-2h5l3 3h8a2 2 0 012 2v9a2 2 0 01-2 2H4a2 2 0 01-2-2zM12 11v6M9 14h6',
  'chevron-right': 'M8 5l7 7-7 7',
  'chevron-down': 'M5 8l7 7 7-7',
  funnel: 'M3 5h18l-7 8v6l-4 2v-8z',
  landscape: 'M4 5h16a2 2 0 012 2v10a2 2 0 01-2 2H4a2 2 0 01-2-2V7a2 2 0 012-2z',
  portrait: 'M7 2h10a2 2 0 012 2v16a2 2 0 01-2 2H7a2 2 0 01-2-2V4a2 2 0 012-2z',
  square: 'M5 3h14a2 2 0 012 2v14a2 2 0 01-2 2H5a2 2 0 01-2-2V5a2 2 0 012-2z',
  wide: 'M3 7h18a1 1 0 011 1v8a1 1 0 01-1 1H3a1 1 0 01-1-1V8a1 1 0 011-1z',
  grid: 'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
  heart: 'M12 21C9 18 2 14 2 8a5 5 0 0110-1 5 5 0 0110 1c0 6-7 10-10 13Z',
  picture: 'M3 4h18v16H3z M3 17l6-6 5 5 3-3 4 4M16 8a1 1 0 11-2 0 1 1 0 012 0',
  close: 'M5 5l14 14M19 5L5 19',
  help: 'M22 12a10 10 0 11-20 0 10 10 0 0120 0 M9 9a3 3 0 116 0c0 3-3 2-3 5m0 3v.01',
  folder: 'M2 5h8l2 3h10v11H2z',
  smaller: 'M5 12h14',
  larger: 'M5 12h14M12 5v14',
  refresh: 'M21 10a9 9 0 10-1 7M21 4v6h-6',
  previous: 'M15 5l-7 7 7 7',
  next: 'M9 5l7 7-7 7',
  fit: 'M3 9V4h5m8 0h5v5m0 6v5h-5M8 20H3v-5M8 9h8v6H8z',
  lock: 'M5 10h14v11H5zM8 10V7a4 4 0 118 0v3M12 14v3',
  library: 'M3 5v14m4-16v18m4-16v14m3-14 4-1 4 14-4 1z',
  recent: 'M22 12a10 10 0 11-20 0 10 10 0 0120 0M12 6v6l4 2',
  archive: 'M2 4h20v5H2zM4 9v11h16V9M10 13h4',
  tag: 'M10 3 6 21M18 3l-4 18M4 9h17M3 15h17',
  find: 'M8 3H5a2 2 0 00-2 2v3m13-5h3a2 2 0 012 2v3M3 16v3a2 2 0 002 2h3m13-5v3a2 2 0 01-2 2h-3M15 11.5a3.5 3.5 0 11-7 0 3.5 3.5 0 017 0M14 14l3 3',
  trash: 'M3 6h18m-12 0V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7',
  'folder-line': 'M2 6a2 2 0 012-2h5l3 3h8a2 2 0 012 2v10a1 1 0 01-1 1H3a1 1 0 01-1-1zM2 10h20',
  quick:
    'M9 19H4a2 2 0 01-2-2V6a2 2 0 012-2h5l3 3h8a2 2 0 012 2v3m-3 5a4 4 0 11-8 0 4 4 0 018 0m-1 3 3 3',
  smart:
    'M14 2l2 5 5 2-5 2-2 5-2-5-5-2 5-2zm-8 11 1.5 3.5L11 18l-3.5 1.5L6 23l-1.5-3.5L1 18l3.5-1.5z',
  sort: 'M6 4v16M2 8l4-4 4 4m8 12V4m-4 12 4 4 4-4',
  asc: 'M12 4v16M5 11l7-7 7 7',
  desc: 'M12 4v16m-7-7 7 7 7-7',
  down: 'M5 9l7 7 7-7',
  up: 'M5 15l7-7 7 7',
  switch: 'M7 9l5-5 5 5M7 15l5 5 5-5',
  check: 'M4 12l5 5L20 6',
  done: 'M22 12a10 10 0 11-20 0 10 10 0 0120 0M7 12l3 3 7-7',
  star: star,
  rated: star,
  keyboard:
    'M2 5h20v14H2zM6 9h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M6 12h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M9 15h6',
  sun: 'M17 12a5 5 0 11-10 0 5 5 0 0110 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
  moon: 'M11 2a10 10 0 1011 12A9 9 0 0111 2',
  search: 'M18 10a8 8 0 11-16 0 8 8 0 0116 0m-2 6 6 6',
  'left-panel': 'M3 3h18v18H3zM10 3v18',
  'right-panel': 'M3 3h18v18H3zM14 3v18',
  masonry: 'M3 3h18v18H3zM9 3v18m6-18v18',
  list: 'M4 5h.1M4 12h.1M4 19h.1M9 5h12M9 12h12M9 19h12',
  justified: 'M3 3h18v18H3zM3 10h18M9 10v11',
  filter: 'M3 5h5m4 0h9M3 12h11m4 0h3M3 19h4m4 0h10M8 2v6m8 1v6m-7 1v6',
  bars: 'M3 6h18M6 12h12m-9 6h6',
  download: 'M12 3v12m-5-5 5 5 5-5M3 15v6h18v-6',
  undo: 'M8 4l-6 6 6 6M2 10h13a6 6 0 016 6v3',
  edit: 'M4 15 16 3l5 5L9 20l-6 1 1-6zM13 6l5 5',
  more: 'M4 12h.1M12 12h.1M20 12h.1',
  copy: 'M9 9h12v12H9zM15 6V3H3v12h3',
  info: 'M22 12a10 10 0 11-20 0 10 10 0 0120 0M12 11v6m0-10v.1',
  palette:
    'M22 10c0 5-7 1-7 5 0 2 3 7-3 7a10 10 0 110-20c6 0 10 4 10 8M7 14h.1M8 9h.1M12 6h.1M16 8h.1',
} as const;

export function LineIcon({ name }: { name: keyof typeof paths }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">
      <path
        d={paths[name]}
        stroke="black"
        strokeWidth={name === 'rated' ? 2.6 : 1.75}
        strokeLinecap="round"
        strokeLinejoin="round"
        fill="none"
      />
    </svg>
  );
}
