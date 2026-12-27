// SPDX-License-Identifier: AGPL-3.0-only
// Both native programs tint these line drawings with GPUI at display time.
// Work in a 24-unit square, leaving room for the stroke outside the outline.
function box(x: number, y: number, w: number, h: number, r: number) {
  const right = x + w;
  const bottom = y + h;
  return (
    `M${x + r} ${y}H${right - r}Q${right} ${y} ${right} ${y + r}` +
    `V${bottom - r}Q${right} ${bottom} ${right - r} ${bottom}` +
    `H${x + r}Q${x} ${bottom} ${x} ${bottom - r}` +
    `V${y + r}Q${x} ${y} ${x + r} ${y}Z`
  );
}

function circle(x: number, y: number, r: number) {
  const arc = `a${r} ${r} 0 1 0 `;
  return `M${x - r} ${y}${arc}${2 * r} 0${arc}-${2 * r} 0Z`;
}

const ring = circle(12, 12, 9.5);
const panel = box(2.5, 3.5, 19, 17, 3);
const forward = 'M9 5.5l5.5 5.5q1 1 0 2L9 18.5';
const expand = 'M5.5 9l5.5 5.5q1 1 2 0L18.5 9';
// “download” is the existing name for exporting originals from the library.
const tray = 'M3 13v4.5Q3 21 6.5 21h11Q21 21 21 17.5V13';
const folderTab = 'M2.5 17.5v-11Q2.5 4 5 4h3q1 0 1.8.8l1.4 1.4Q12 7 13 7';
const folderTop = folderTab + 'H19Q21.5 7 21.5 9.5';
const folder = folderTop + 'v8Q21.5 20 19 20H5Q2.5 20 2.5 17.5Z';
const star =
  'M11 3.5Q12 1.5 13 3.5L15.3 8.1 20.5 8.9Q22.7 9.2 21.1 10.7L17.3 14.4 18.2 19.6Q18.6 21.8 16.6 20.7L12 18.3 7.4 20.7Q5.4 21.8 5.8 19.6L6.7 14.4 2.9 10.7Q1.3 9.2 3.5 8.9L8.7 8.1Z';

// Keep the four-unit gutters open at toolbar sizes. Swap the long axis
// to show the distinction between equal-height rows and equal-width columns.
const tile = (x: number, y: number, w: number, h: number) => box(x, y, w, h, 1.75);
// A circle with half the stroke width as its radius stays legible at 14 px.
const dot = (x: number, y: number) => circle(x, y, 0.875);

export const paths = {
  menu: 'M3.5 5.5h17M3.5 12h17M3.5 18.5h17',
  settings:
    'M10.6 2.5h2.8q1 0 1.3 1l.5 1.6 1.8 1 1.6-.4q1-.2 1.5.7l1.3 2.3q.5.9-.2 1.6L20 11v2l1.2.7q.7.7.2 1.6l-1.3 2.3q-.5.9-1.5.7l-1.6-.4-1.8 1-.5 1.6q-.3 1-1.3 1h-2.8q-1 0-1.3-1l-.5-1.6-1.8-1-1.6.4q-1 .2-1.5-.7l-1.3-2.3q-.5-.9.2-1.6L4 13v-2l-1.2-.7q-.7-.7-.2-1.6l1.3-2.3q.5-.9 1.5-.7l1.6.4 1.8-1 .5-1.6q.3-1 1.3-1Z' +
    circle(12, 12, 3.25),
  import: tray + 'M12 3V14.5M7 10l4 4q1 1 2 0l4-4',
  pin: 'M7.5 3h9Q18 3 18 4.5L16 7v4l2.5 2.5Q20 16 17 16H7q-3 0-1.5-2.5L8 11V7L6 4.5Q6 3 7.5 3ZM12 16v5.5',
  backdrop: ring + 'M12 2.5v19M16 6.5v11',
  compare: 'M12 2.5v19M8 5H5.5Q2.5 5 2.5 8v8q0 3 3 3H8M16 5h2.5q3 0 3 3v8q0 3-3 3H16',
  link: 'M9 15l6-6M6.5 11.5l-2 2a4.25 4.25 0 0 0 6 6l2-2M17.5 12.5l2-2a4.25 4.25 0 0 0-6-6l-2 2',
  'library-case': box(2.5, 8.5, 19, 12, 2.5) + 'M5 4h14M9.5 13h5',
  'folder-open':
    folderTab +
    'H16Q18.5 7 18.5 9.5V11M2.5 17.5l2-5Q5 11 7 11h13q2.5 0 1.6 2.4l-1.8 4.8Q19.2 20 17.4 20H4.5Q2 20 2.5 17.5Z',
  'folder-plus': folder + 'M9 13.5h6M12 10.5v6',
  'chevron-right': forward,
  'chevron-down': expand,
  funnel:
    'M4 4h16q2 0 .7 1.6L15 12.4q-.5.6-.5 1.6v3.5q0 .8-.8 1.2l-3 1.5q-1.2.6-1.2-.8V14q0-1-.5-1.6L3.3 5.6Q2 4 4 4Z',
  landscape: box(2, 5, 20, 14, 3),
  portrait: box(5, 2, 14, 20, 3),
  square: box(3, 3, 18, 18, 3),
  wide: box(2, 7.5, 20, 9, 2.5),
  grid: tile(2, 2, 8, 8) + tile(14, 2, 8, 8) + tile(2, 14, 8, 8) + tile(14, 14, 8, 8),
  heart:
    'M12 6.5C8.4 1.1 2.5 3.9 2.5 8.8c0 4.3 4.5 8.2 8.3 11.1q1.2.9 2.4 0c3.8-2.9 8.3-6.8 8.3-11.1C21.5 3.9 15.6 1.1 12 6.5Z',
  picture: panel + 'M3 17l5-5q1-1 2 0l4.5 4.5 2.5-2.5q1-1 2 0l2 2' + circle(15.5, 8.5, 1),
  close: 'M5.5 5.5l13 13M18.5 5.5l-13 13',
  help: ring + 'M9 9.25a3 3 0 1 1 4.5 2.6q-1.5.8-1.5 1.65' + dot(12, 17.5),
  folder,
  smaller: 'M4.5 12h15',
  larger: 'M4.5 12h15M12 4.5v15',
  refresh: 'M20.5 10A8.5 8.5 0 1 0 19 17M20.5 4.5V9q0 1-1 1H15',
  previous: 'M15 5.5L9.5 11q-1 1 0 2l5.5 5.5',
  next: forward,
  play: 'M6 5.5Q6 3 8.3 4.3L19 10.5Q21.5 12 19 13.5L8.3 19.7Q6 21 6 18.5Z',
  pause: box(5, 4.5, 4.5, 15, 1.5) + box(14.5, 4.5, 4.5, 15, 1.5),
  'next-frame': 'M4 6Q4 3.5 6 5L15 11Q16.5 12 15 13L6 19Q4 20.5 4 18ZM20 4.5v15',
  fit:
    'M3 9V6q0-2 2-2h3m8 0h3q2 0 2 2v3m0 6v3q0 2-2 2h-3m-8 0H5q-2 0-2-2v-3' + box(8, 9, 8, 6, 1.5),
  fullscreen: 'M13.5 3.5h5q2 0 2 2v5M20 4l-6.5 6.5M10.5 20.5h-5q-2 0-2-2v-5M4 20l6.5-6.5',
  'exit-fullscreen': 'M20.5 10.5h-5q-2 0-2-2v-5M14 10l6.5-6.5M3.5 13.5h5q2 0 2 2v5M10 14l-6.5 6.5',
  lock: box(4.5, 10, 15, 11, 2.5) + 'M8 10V7a4 4 0 0 1 8 0v3M12 14v3',
  library:
    'M3.5 4v16M8 3v17m4.5-14 3.7-1q1-.3 1.3.7l3.6 13q.3 1-0.7 1.3l-2.7.7q-1 .3-1.3-.7L12.5 6Z',
  recent: ring + 'M12 6.5v5q0 .5.5.8l3.5 2',
  archive: box(2.5, 4, 19, 5, 1.5) + 'M4 9v9q0 2.5 2.5 2.5h11q2.5 0 2.5-2.5V9M10 13.5h4',
  tag: 'M10 3.5l-4 17M18 3.5l-4 17M4.5 9h16M3.5 15h16',
  'tag-tree':
    box(2.5, 2.5, 6, 5, 1.5) +
    box(13, 8, 8.5, 5, 1.5) +
    box(13, 16.5, 8.5, 5, 1.5) +
    'M5.5 7.5V17Q5.5 19 7.5 19H13M5.5 10.5H13',
  find:
    'M8 3H6Q3 3 3 6v2M16 3h2q3 0 3 3v2M3 16v2q0 3 3 3h2M14.5 14.5l5 5' + circle(11.5, 11.5, 4.5),
  trash:
    'M3 6h18M9 6V4q0-1.5 1.5-1.5h3Q15 2.5 15 4v2M5 6l.8 13q.2 2.5 2.7 2.5h7q2.5 0 2.7-2.5L19 6M10 11v5.5M14 11v5.5',
  'folder-line': folder + 'M2.5 11h19',
  quick: folderTop + 'v1M2.5 17.5Q2.5 20 5 20h3M18.5 18.5l3 3' + circle(15.5, 15.5, 4),
  smart:
    'M15 2.5Q16 8 21.5 9Q16 10 15 15.5Q14 10 8.5 9Q14 8 15 2.5ZM6.5 13.5Q7 17 10.5 17.5Q7 18 6.5 21.5Q6 18 2.5 17.5Q6 17 6.5 13.5Z',
  sort: 'M6.5 4.5V20M2.5 8l3-3q1-1 2 0l3 3M17.5 19.5V4m-4 12 3 3q1 1 2 0l3-3',
  asc: 'M12 20V4.5M6 10l5-5q1-1 2 0l5 5',
  desc: 'M12 4V19.5M6 14l5 5q1 1 2 0l5-5',
  down: expand,
  up: 'M5.5 15l5.5-5.5q1-1 2 0l5.5 5.5',
  switch: 'M7.5 9 11 5.5q1-1 2 0L16.5 9M7.5 15l3.5 3.5q1 1 2 0l3.5-3.5',
  check: 'M4 12l4.5 4.5q.5.5 1 0L20 6',
  done: ring + 'M7.5 12l3 3L17 8.5',
  star,
  rated: star,
  keyboard: box(2, 5, 20, 14, 2.5) + 'M5.5 9.5h1M9.5 9.5h1M13.5 9.5h1M17.5 9.5h1M8 14.5h8',
  sun:
    circle(12, 12, 4.5) +
    'M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5 19 19M5 19l1.5-1.5M17.5 6.5 19 5',
  moon: 'M10 3a9 9 0 1 0 11 11A8.5 8.5 0 0 1 10 3Z',
  search: circle(10.5, 10.5, 7.5) + 'M16 16l5.5 5.5',
  'left-panel': panel + 'M8.5 3.5v17',
  'right-panel': panel + 'M15.5 3.5v17',
  masonry: tile(2, 2, 8, 11) + tile(14, 2, 8, 5) + tile(2, 17, 8, 5) + tile(14, 11, 8, 11),
  list: 'M9 5h12M9 12h12M9 19h12' + dot(4, 5) + dot(4, 12) + dot(4, 19),
  justified: tile(2, 2, 11, 8) + tile(17, 2, 5, 8) + tile(2, 14, 5, 8) + tile(11, 14, 11, 8),
  filter: 'M3 7h3m5 0h10M3 17h10m5 0h3' + circle(8.5, 7, 2.5) + circle(15.5, 17, 2.5),
  bars: 'M3.5 6h17M6.5 12h11M9.5 18h5',
  download: tray + 'M12 15V3.5M7 8l4-4q1-1 2 0l4 4',
  undo: 'M8 4.5l-5 5q-.5.5 0 1l5 5M3.5 10h11q6.5 0 6.5 6.5V20',
  edit: 'M4.5 14.5 15 4a3.5 3.5 0 0 1 5 5L9.5 19.5l-5 1.3q-1.7.5-1.3-1.3ZM12.5 6.5l5 5',
  more: dot(5, 12) + dot(12, 12) + dot(19, 12),
  copy: box(8.5, 8.5, 13, 13, 2.5) + 'M5 15.5q-2.5 0-2.5-2.5V5Q2.5 2.5 5 2.5h8q2.5 0 2.5 2.5',
  info: ring + 'M12 11.5v5.25' + dot(12, 7),
  palette:
    'M21.5 11.5c0 4.5-6 1.5-6 5q0 1 .6 2.2Q17 21.5 13 21.5A9.5 9.5 0 1 1 21.5 11.5Z' +
    dot(7, 13) +
    dot(9, 8) +
    dot(14.5, 7.5),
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
