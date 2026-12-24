// SPDX-License-Identifier: AGPL-3.0-only
// Original small vector studies. The welcome illustration and optional sample library share them.
const series = (n: number, draw: (i: number) => string) =>
  Array.from({ length: n }, (_, i) => draw(i)).join('');
const gradient = (id: string, colors: string[], angle = 90) =>
  `<linearGradient id="${id}" gradientTransform="rotate(${angle} .5 .5)">${colors.map((c, i) => `<stop offset="${i / (colors.length - 1)}" stop-color="${c}"/>`).join('')}</linearGradient>`;
const text = (x: number, y: number, content: string, size: number, fill: string, weight = 700) =>
  `<text x="${x}" y="${y}" font-family="Arial,sans-serif" font-size="${size}" font-weight="${weight}" letter-spacing="${-size * 0.04}" fill="${fill}">${content}</text>`;
function art(w: number, h: number, bg: string, content: string) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="100%" height="100%" fill="${bg}"/>${content}</svg>`;
}
function hills(c: string[]) {
  return art(
    960,
    720,
    c[0],
    `
  ${gradient('sky', [c[0], c[1]])}<rect width="960" height="600" fill="url(#sky)"/>
  <circle cx="640" cy="262" r="118" fill="${c[2]}"/>
  <path d="M0 406L121 334 202 368 352 293 393 301 452 267 551 335 674 309 803 227 960 298V720H0Z" fill="${c[3]}"/>
  <path d="M0 292L195 364 349 416 495 378 560 387 703 340 960 417V720H0Z" fill="${c[4]}"/>
  <path d="M0 486Q272 410 549 451T960 388V720H0Z" fill="${c[5]}"/>
  <path d="M717 452C515 482 330 472 345 513S852 541 388 633L267 681H31L342 599C770 528 142 590 292 515Q363 479 717 452Z" fill="${c[1]}"/>
  <path d="M0 397Q58 391 323 525Q489 566 186 619L0 683Z M0 720Q152 629 610 570Q851 513 960 431V720Z" fill="${c[6]}"/>
  ${series(48, (i) => {
    const x = (i * 37) % 270;
    const y = i < 24 ? 402 + x * 0.42 : 564 - x * 0.36;
    const height = 40 + Math.sin(i * 43) * 35;
    return `<path transform="translate(${i < 24 ? x : 960 - x} ${y}) scale(${height / 60})" d="M0-60L-13-16H-7L-19 5H19L7-16H13Z" fill="${c[6]}"/>`;
  })}
  <g stroke="${c[6]}" stroke-width="3" fill="none">${series(4, (i) => `<path transform="translate(${281 + i * 34} ${150 + 14 * Math.sin(i * 5)})" d="M0 0Q9-3 14 5Q19-3 27-1"/>`)}</g>`,
  );
}
function print(paper: string, ink: string, accent: string, word: string) {
  return art(
    720,
    920,
    paper,
    `
  ${text(36, 145, word, 148, ink, 800)}${text(49, 186, 'Graphic studies    /    Exhibition  02', 22, ink, 500)}
  <path stroke="${ink}" stroke-width="3" d="M48 211H672M48 848H672"/>
  <g transform="translate(360 530) rotate(-28)">${series(13, (i) => `<ellipse rx="${260 - i * 5}" ry="${80 + i * 3}" transform="rotate(${i * 12}) translate(0 ${i * 3 - 24})" fill="none" stroke="${ink}" stroke-width="16"/>`)}</g>
  <circle cx="520" cy="352" r="122" fill="${accent}"/>
  ${text(48, 886, 'Objects in motion', 22, ink)}${text(573, 886, 'Q — 01', 22, ink)}`,
  );
}
function orb(a: string, b: string, c: string) {
  return art(
    920,
    800,
    c,
    `
  ${gradient('shine', [a, c, b, '#fff', a, b], 36)}
  <radialGradient id="light" cx=".3" cy=".2" r=".85"><stop stop-color="#fff"/><stop offset=".38" stop-color="${a}"/><stop offset=".77" stop-color="${b}"/><stop offset="1" stop-color="${a}"/></radialGradient>
  <ellipse cx="459" cy="694" rx="258" ry="29" fill="${b}" opacity=".14"/>
  <g transform="translate(460 392) rotate(-32)">
  ${series(26, (i) => `<ellipse cy="${i * 10 - 132}" rx="${270 + Math.cos(i * 0.26) * 50}" ry="${125 + Math.sin(i * 0.29) * 25}" fill="url(#shine)" stroke="${c}" stroke-width="2"/>`)}
  <circle cx="15" cy="-59" r="135" fill="url(#light)"/>
  <circle cx="-303" cy="-220" r="49" fill="url(#light)"/><circle cx="299" cy="212" r="71" fill="url(#light)"/></g>`,
  );
}
function coast(sea: string, wall: string, shade: string, sun: string) {
  return art(
    960,
    780,
    sea,
    `
  ${gradient('sea', [sea, '#b6dfec'])}<rect width="960" height="500" fill="url(#sea)"/>
  <circle cx="711" cy="230" r="94" fill="${sun}"/>
  <path d="M0 522L228 479L411 517L653 473L814 501L960 482V780H0Z" fill="${shade}" opacity=".5"/>
  <path fill="${wall}" fill-rule="evenodd" d="M0 155L376 76L668 206V780H0Z M190 780V414A140 140 0 0 1 470 414V780Z"/>
  <path fill="${shade}" d="M0 155L376 76L376 792H0Z" />
  <path fill="${wall}" d="M103 190L376 76L668 206V780H571V428A176 176 0 0 0 219 428V780H103Z"/>
  <path fill="${shade}" d="M668 206L777 164V780H668Z"/>
  <path fill="${wall}" d="M0 716L960 560V780H0Z"/>
  ${series(10, (i) => `<path fill="${wall}" d="M${460 + i * 57} ${729 - i * 36}l88 -41h320v86h-408Z"/><path fill="${shade}" d="M${460 + i * 57} ${729 - i * 36}h399v38h-399Z"/>`)}`,
  );
}
function botanical(bg: string, ink: string, color: string) {
  return art(
    720,
    900,
    bg,
    `
  <circle cx="352" cy="391" r="277" fill="${color}"/>
  ${series(
    3,
    (n) => `<g transform="translate(364 917) rotate(${-36 + n * 31}) scale(${n === 1 ? 1 : 0.74})">
  <path fill="none" stroke="${ink}" stroke-width="7" d="M0 0Q45-288 -12-731"/>
  ${series(9, (i) => `<path d="M0 ${-110 - i * 64}q${-232 + i * 15}-26 ${-265 + i * 18}-172q${159 - i * 10} 13 ${265 - i * 18} 161q${130 - i * 9}-135 ${258 - i * 19}-143q${-40 + i * 3} 114 ${-258 + i * 19} 154" fill="${ink}"/>`)}</g>`,
  )}
  ${text(36, 83, 'Botanica', 65, ink)}${text(529, 68, 'Issue 08', 29, ink, 500)}`,
  );
}
function tile(bg: string, c1: string, c2: string, c3: string) {
  return art(
    800,
    800,
    bg,
    series(
      16,
      (i) =>
        `<g transform="translate(${(i % 4) * 200 + 100} ${Math.floor(i / 4) * 200 + 100}) rotate(${((i * 7) % 4) * 90})"><rect x="-100" y="-100" width="200" height="200" fill="${[bg, c3, c1][i % 3]}"/>${i % 3 !== 1 ? `<path d="M-100-100A200 200 0 0 1 100 100H-100Z" fill="${i % 3 ? c3 : c1}"/><circle r="48" cx="-48" cy="48" fill="${c2}"/>` : series(5, (n) => `<circle r="${100 - n * 20}" fill="${n % 2 ? c2 : c1}"/>`)}</g>`,
    ),
  );
}
function waves(bg: string, a: string, b: string) {
  return art(
    1060,
    760,
    bg,
    `
  ${gradient('flow', [a, b, a], 9)}
  ${series(42, (i) => `<path d="M-40 ${420 + i * 12}C140 ${550 - i * 5} 100 ${100 - i * 5} 391 ${312 + i * 12}S800 ${540 - i * 9} 1100 ${60 + i * 9}" fill="none" stroke="url(#flow)" stroke-width="5" />`)}
  ${text(54, 92, 'Fluid', 60, a)}${text(58, 125, 'Wave series   /   003', 22, a, 400)}`,
  );
}
function citrus(bg: string, fruit: string, inside: string) {
  return art(
    800,
    920,
    bg,
    series(
      9,
      (i) =>
        `<g transform="translate(${(i % 3) * 300 + 88 + (i % 2) * 34} ${Math.floor(i / 3) * 335 + 115}) rotate(${i * 73})"><ellipse rx="172" ry="165" cy="18" opacity=".09" fill="#500"/><circle r="155" fill="${fruit}"/><circle r="140" fill="#fff3d1"/>${series(10, (n) => `<path d="M-2-15Q0-105 -4-134Q-40-137 -76-111L-9-13Z" fill="${inside}" transform="rotate(${n * 36})"/>`)}<path d="M28 -100Q141 -260 207 -224Q179-129 28-100Z" fill="#183c28"/></g>`,
    ),
  );
}
const sunrise = () =>
  hills(['#e2aed2', '#ffc590', '#ffefb4', '#d48191', '#aa506d', '#693d65', '#272942']);
const forest = () =>
  hills(['#abd4dc', '#fae6b8', '#fffcd8', '#9fbba5', '#5a9383', '#30716b', '#153c41']);
const shapes = () => tile('#f4f0da', '#f56839', '#151d2a', '#6184f4');
export const samples: [string, string, string, () => string][] = [
  ['薄暮山谷', '自然风景', '日落', sunrise],
  ['Forma — 02', '平面设计', '海报', () => print('#f7f4e8', '#14161c', '#fe5826', 'FORMA')],
  ['潮汐曲线', '三维与抽象', '渐变', () => orb('#c3fcff', '#5361da', '#c5baf8')],
  ['南岸午后', '建筑空间', '光影', () => coast('#4d98bf', '#ffe5c2', '#be7543', '#ffeeae')],
  ['果园采样', '插画', '植物', () => citrus('#ffbda7', '#ef7a19', '#ffa82b')],
  ['几何练习 01', '平面设计', '几何', shapes],
  ['静谧森林', '自然风景', '森林', forest],
  ['流动的线', '三维与抽象', '线条', () => waves('#0b3037', '#d8f484', '#3e9384')],
  ['植物志', '插画', '植物', () => botanical('#ebe2b9', '#204733', '#f78e53')],
  ['虹彩标本', '三维与抽象', '渐变', () => orb('#ffcf88', '#d94d7b', '#ffdbc9')],
  ['深蓝建筑', '建筑空间', '光影', () => coast('#0e3875', '#87bdcf', '#1f487a', '#ffada2')],
  ['Echo 2026', '平面设计', '海报', () => print('#acb5ff', '#161c59', '#edf685', 'ECHO')],
  [
    '北境雪线',
    '自然风景',
    '雪山',
    () => hills(['#749cce', '#e6deef', '#fffcee', '#a3b4da', '#7189bd', '#4764a6', '#1c345b']),
  ],
  ['几何练习 02', '平面设计', '几何', () => tile('#fbe5c4', '#065d51', '#f6b841', '#ed826f')],
  ['柚子汽水', '插画', '植物', () => citrus('#c8d99d', '#f3ab4f', '#e76651')],
  ['频率 03', '三维与抽象', '线条', () => waves('#f4dbca', '#c63732', '#52194d')],
];
export const covers = [shapes(), sunrise(), forest()].map(
  (svg) => 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg),
);
