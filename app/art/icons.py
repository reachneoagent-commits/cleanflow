"""Cleanflow's icons: original drawings, each a solid shape behind a frosted one.
Run: python3 icons.py ../src/art"""
import os, sys
R = lambda x, y, w, h, r: f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/>'
C = lambda x, y, r: f'<circle cx="{x}" cy="{y}" r="{r}"/>'
P = lambda d: f'<path d="{d}"/>'
L = lambda d, w=6: f'<path d="{d}" fill="none" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" class="l"/>'
def gear(cx, cy, r, n=8):
    import math
    pts = []
    for i in range(n):
        for a, q in ((-14, r * .8), (-9, r), (9, r), (14, r * .8)): t = math.radians(i * 360 / n + a); pts.append(f'{cx + q * math.cos(t):.1f} {cy + q * math.sin(t):.1f}')
    return f'<path d="M{" L".join(pts)}Z" stroke-width="5" stroke-linejoin="round" class="s"/>'
squares = R(12, 12, 34, 34, 10) + R(54, 12, 34, 34, 10) + R(12, 54, 34, 34, 10)
# name: deep colour, bright colour, back shape, front shape, detail
ICONS = {
 'clean': ('#F0266F', '#FF7DA6', R(36, 9, 28, 16, 7) + R(14, 19, 72, 15, 7.5) + C(65, 52, 21), P('M21 40H79L74 81Q73 91 63 91H37Q27 91 26 81Z'), L('M41 54L43 77M59 54L57 77')),
 'trash': ('#4B6592', '#A9C0E4', C(38, 24, 15) + R(50, 9, 26, 32, 7), P('M14 34H86L78 82Q76 92 66 92H34Q24 92 22 82Z'), L('M36 50L39 76M50 50V76M64 50L61 76', 5) ),
 'devai': ('#6A2BE8', '#B388FF', ''.join(R(*q, 3.5) for q in ((30, 8, 7, 84), (47, 8, 7, 84), (64, 8, 7, 84), (8, 30, 84, 7), (8, 47, 84, 7), (8, 64, 84, 7))) + R(32, 18, 50, 50, 14), R(18, 22, 60, 60, 16), L('M39 40L27 52L39 64M57 40L69 52L57 64')),
 'purge': ('#1F5BFF', '#74A7FF', P('M14 25Q14 14 25 14H40Q45 14 48 18L53 24H77Q88 24 88 35V60Q88 72 76 72H14Z'), R(8, 38, 76, 48, 14), L('M24 70H46')),
 'installers': ('#F2690D', '#FFB347', P('M40 14Q40 8 46 8H56Q62 8 62 14V36H72Q80 36 75 42L56 64Q51 69 46 64L27 42Q22 36 30 36H40Z'), R(10, 50, 82, 40, 14), L('M38 72H64')),
 'forgotten': ('#D98A00', '#FFD75E', R(14, 9, 50, 66, 12), C(58, 58, 33), L('M58 38V59L71 67', 7)),
 'apps': ('#3F3BEB', '#8C9BFF', squares, R(40, 40, 50, 50, 15), L('M65 54V76M54 65H76')),
 'gone': ('#07A58F', '#5EEBD0', squares, R(40, 40, 50, 50, 15), L('M57 57L73 73M73 57L57 73')),
 'analyze': ('#1273F0', '#5CC0FF', C(45, 54, 37), P('M52 50V17Q52 9 60 11Q86 17 91 42Q92 50 84 50Z'), C(36, 63, 7)),
 'optimize': ('#F0372E', '#FFA040', C(63, 41, 28), P('M55 10Q61 4 59 13L54 38H75Q82 38 78 44L43 90Q37 97 39 87L45 60H23Q15 60 20 54Z'), ''),
 'status': ('#0A9E62', '#5FE8A0', C(68, 34, 24), R(9, 26, 76, 58, 16), L('M21 56H34L41 43L51 70L58 56H72')),
 'settings': ('#6A3FE0', '#B9A2FF', gear(44, 44, 36), C(62, 62, 28), C(62, 62, 9)),
 'home': ('#A81FD0', '#FF8AE2', R(26, 10, 66, 50, 14) + P('M35 66H53L57 84H31Z') + R(24, 82, 40, 9, 4.5), R(8, 22, 72, 50, 14), P('M40 31Q42 45 56 47Q42 49 40 63Q38 49 24 47Q38 45 40 31Z') + P('M62 33Q63 39 69 40Q63 41 62 47Q61 41 55 40Q61 39 62 33Z')),
 'disk': ('#1F5BFF', '#74A7FF', R(18, 14, 64, 44, 14), R(8, 42, 84, 42, 14), L('M24 63H46') + C(74, 63, 5)),
 'mem': ('#C021A8', '#FF8FD0', ''.join(R(x, 70, 9, 18, 4) for x in (18, 37, 56, 75)) + R(22, 14, 68, 40, 12), R(8, 28, 84, 48, 13), L('M28 42V62M50 42V62M72 42V62', 7)),
 'bat': ('#0A9E62', '#5FE8A0', R(26, 14, 60, 44, 13) + R(76, 46, 16, 20, 6), R(8, 32, 74, 48, 14), L('M24 48V64M40 48V64M56 48V64', 7)),
 'cpu': ('#F0541E', '#FFB067', ''.join(R(*q, 3.5) for q in ((30, 8, 7, 84), (47, 8, 7, 84), (64, 8, 7, 84), (8, 30, 84, 7), (8, 47, 84, 7), (8, 64, 84, 7))) + R(32, 18, 50, 50, 14), R(18, 22, 60, 60, 16), R(37, 41, 22, 22, 6)),
 'net': ('#0789C9', '#5CD3FF', C(62, 38, 30), C(44, 54, 36), L('M23 48Q44 30 65 48M32 59Q44 49 56 59', 6.5) + C(44, 71, 5)),
 'gpu': ('#4A35EB', '#9A92FF', R(24, 14, 68, 42, 13) + R(18, 72, 9, 18, 4) + R(34, 72, 9, 18, 4), R(8, 30, 84, 48, 14), '<g fill="none" stroke="#fff" stroke-width="6"><circle cx="32" cy="54" r="10"/><circle cx="68" cy="54" r="10"/></g>'),
 'dev': ('#1273F0', '#5CC0FF', C(64, 36, 27), R(18, 22, 50, 68, 16), L('M32 45L54 67L43 78V34L54 45L32 67', 5.5)),
 'done': ('#08A57C', '#62EDB8', C(58, 40, 30), C(46, 54, 36), L('M31 55L42 66L63 43', 7.5)),
}
STYLE = '<style>.l{stroke:currentColor}.s{stroke:inherit}</style>'
def frost(n, a, b, back, front, mark):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="400" height="400">{STYLE}<defs>
<linearGradient id="b" x1=".15" y1="0" x2=".6" y2="1"><stop stop-color="{b}"/><stop offset=".55" stop-color="{a}"/><stop offset="1" stop-color="{a}"/></linearGradient>
<linearGradient id="f" x1="0" y1="0" x2=".9" y2="1"><stop stop-color="#fff" stop-opacity=".62"/><stop offset="1" stop-color="{b}" stop-opacity=".5"/></linearGradient>
<linearGradient id="e" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#fff" stop-opacity=".95"/><stop offset=".6" stop-color="#fff" stop-opacity=".15"/></linearGradient>
<filter id="blur" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="6"/></filter><clipPath id="c">{front}</clipPath></defs>
<g fill="url(#b)" stroke="{a}">{back}</g>
<g clip-path="url(#c)"><rect width="100" height="100" fill="{b}"/><g fill="{a}" stroke="{a}" filter="url(#blur)">{back}</g></g>
<g fill="url(#f)">{front}</g><g fill="none" stroke="url(#e)" stroke-width="1.4">{front}</g><g fill="#fff" color="#fff">{mark}</g></svg>'''
os.makedirs(sys.argv[1], exist_ok=True)
for n, v in ICONS.items(): open(f'{sys.argv[1]}/{n}.svg', 'w').write(frost(n, *v))
