"""Renders Cleanflow's glass objects. Original models, built here from simple shapes.
Run: Blender -b --factory-startup -P render.py -- <out folder> <size> <samples> [names…]"""
import bpy, math, re, sys
from mathutils import Vector

out, size, samples, *only = sys.argv[sys.argv.index('--') + 1:]
R = math.radians

def lin(hexa):
    c = [int(hexa[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return [x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4 for x in c] + [1]

def glass(tint, deep, rough=.06, density=1.1):
    """Tinted all the way through: thin edges glow, thick parts go deep."""
    m = bpy.data.materials.new('glass'); m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    p = n['Principled BSDF']
    for k, v in {'Base Color': lin(tint), 'Roughness': rough, 'IOR': 1.42, 'Transmission Weight': .86,
                 'Coat Weight': 1, 'Coat Roughness': .07, 'Coat IOR': 1.6}.items(): p.inputs[k].default_value = v
    # Colour runs from deep at the bottom to bright at the top, and the edges glow like a polished block.
    win, sep, run = n.new('ShaderNodeTexCoord'), n.new('ShaderNodeSeparateXYZ'), n.new('ShaderNodeValToRGB')
    l.new(win.outputs['Window'], sep.inputs[0]); mix2 = n.new('ShaderNodeMath'); mix2.operation = 'MULTIPLY_ADD'
    mix2.inputs[1].default_value = -.35; l.new(sep.outputs[0], mix2.inputs[0]); l.new(sep.outputs[1], mix2.inputs[2]); l.new(mix2.outputs[0], run.inputs[0])
    e = run.color_ramp.elements; run.color_ramp.interpolation = 'EASE'
    e[0].position, e[0].color = 0, lin(deep); e[1].position, e[1].color = .62, lin(tint)
    l.new(run.outputs[0], p.inputs['Base Color'])
    fr = n.new('ShaderNodeLayerWeight'); fr.inputs[0].default_value = .3
    mix = n.new('ShaderNodeMix'); mix.data_type = 'RGBA'; mix.inputs[7].default_value = [min(1, x * .55 + .45) for x in lin(tint)]
    l.new(fr.outputs['Facing'], mix.inputs[0]); l.new(run.outputs[0], mix.inputs[6]); l.new(mix.outputs[2], p.inputs['Emission Color'])
    p.inputs['Emission Strength'].default_value = .4
    v = n.new('ShaderNodeVolumeAbsorption'); v.inputs[0].default_value = lin(tint); v.inputs[1].default_value = density
    l.new(v.outputs[0], n['Material Output'].inputs['Volume'])
    return m

def frost(tint='#FFFFFF', glow=.02):
    m = bpy.data.materials.new('frost'); m.use_nodes = True
    p = m.node_tree.nodes['Principled BSDF']
    for k, v in {'Base Color': lin(tint), 'Roughness': .34, 'Subsurface Weight': .5, 'Subsurface Scale': .25,
                 'Coat Weight': .5, 'Coat Roughness': .18, 'Emission Color': lin(tint), 'Emission Strength': glow}.items(): p.inputs[k].default_value = v
    return m

def put(o, m, at=(0, 0, 0), turn=(0, 0, 0)):
    o.data.materials.clear(); o.data.materials.append(m)
    o.location = at; o.rotation_euler = [R(a) for a in turn]
    if o.type == 'MESH':
        for f in o.data.polygons: f.use_smooth = True
    return o

def bevel(o, w, seg=10):
    b = o.modifiers.new('b', 'BEVEL'); b.width = w; b.segments = seg; b.limit_method = 'ANGLE'
    o.modifiers.new('n', 'WEIGHTED_NORMAL').keep_sharp = False
    return o

def box(w, d, h, r, m, **k):
    bpy.ops.mesh.primitive_cube_add(size=1); o = bpy.context.object; o.scale = (w, d, h)
    bpy.ops.object.transform_apply(location=False, rotation=False)
    return put(bevel(o, r), m, **k)

def drum(r, h, b, m, r2=None, **k):
    bpy.ops.mesh.primitive_cone_add(vertices=160, radius1=r, radius2=r if r2 is None else r2, depth=h)
    return put(bevel(bpy.context.object, b), m, **k)

def ball(r, m, **k):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=r, segments=96, ring_count=48)
    return put(bpy.context.object, m, **k)

def slab(rings, thick, b, m, **k):
    """A flat outline with thickness and soft edges, facing the viewer."""
    c = bpy.data.curves.new('s', 'CURVE'); c.dimensions = '2D'; c.fill_mode = 'BOTH'
    c.extrude = thick / 2 - b; c.bevel_depth = b; c.bevel_resolution = 8
    for pts in rings:
        s = c.splines.new('POLY'); s.points.add(len(pts) - 1); s.use_cyclic_u = True
        for q, (x, y) in zip(s.points, pts): q.co = (x, y, 0, 1)
    o = bpy.data.objects.new('s', c); bpy.context.collection.objects.link(o)
    k['turn'] = (90 + k.get('turn', (0, 0, 0))[0], *k.get('turn', (0, 0, 0))[1:])
    return put(o, m, **k)

def soft(pts, r, n=10):
    """Rounds the corners of an outline."""
    res = []
    for i, p in enumerate(pts):
        p, a, b = Vector(p), Vector(pts[i - 1]), Vector(pts[(i + 1) % len(pts)])
        ra = min(r, (a - p).length / 2.05, (b - p).length / 2.05)
        s, e = p + (a - p).normalized() * ra, p + (b - p).normalized() * ra
        res += [((1 - t) ** 2 * s + 2 * t * (1 - t) * p + t * t * e)[:] for t in (j / n for j in range(n + 1))]
    return res

def tube(pts, r, m, **k):
    c = bpy.data.curves.new('t', 'CURVE'); c.dimensions = '3D'; c.bevel_depth = r; c.bevel_resolution = 12; c.use_fill_caps = True
    s = c.splines.new('POLY'); s.points.add(len(pts) - 1)
    for q, p in zip(s.points, pts): q.co = (*p, 1)
    o = bpy.data.objects.new('t', c); bpy.context.collection.objects.link(o)
    for e in (pts[0], pts[-1]): ball(r, m, at=e)
    return put(o, m, **k)

def brand():
    """The C from Cleanflow's logo."""
    d = re.search(r' d="([^"]+)"', open(__file__.rsplit('/', 1)[0] + '/../src-tauri/icon.svg').read()).group(1)
    pts, x, y, last = [], 0, 0, (0, 0)
    for cmd, body in re.findall(r'([MmCcSsHhVvLlZz])([^MmCcSsHhVvLlZz]*)', d):
        v = [float(n) for n in re.findall(r'-?(?:\d+\.\d*|\.\d+|\d+)', body)]
        if cmd == 'M': x, y = v; pts.append((x, y))
        elif cmd == 'V': y = v[0]; pts.append((x, y))
        elif cmd == 'v': y += v[0]; pts.append((x, y))
        elif cmd == 'h': x += v[0]; pts.append((x, y))
        elif cmd in 'cs':
            step = 6 if cmd == 'c' else 4
            for i in range(0, len(v), step):
                a = v[i:i + step]
                if cmd == 's': a = [*last, *a]
                p = [Vector((x, y))] + [Vector((x + a[j], y + a[j + 1])) for j in (0, 2, 4)]
                for t in (j / 14 for j in range(1, 15)):
                    pts.append(((1-t)**3*p[0] + 3*t*(1-t)**2*p[1] + 3*t*t*(1-t)*p[2] + t**3*p[3])[:])
                last = (p[3] - p[2])[:]; x, y = p[3]
        if cmd not in 'cs': last = (0, 0)
    clean = [pts[0]]
    for p in pts[1:]:
        if (Vector(p) - Vector(clean[-1])).length > .02: clean.append(p)
    if (Vector(clean[0]) - Vector(clean[-1])).length < .05: clean.pop()
    return [((px - 14.45) / 15.7, (15.67 - py) / 15.7) for px, py in clean]

def arc(r, a, b, n=60): return [(r * math.cos(R(a + (b - a) * i / n)), r * math.sin(R(a + (b - a) * i / n))) for i in range(n + 1)]

W = lambda: frost()
def hero():
    g = glass('#F0508A', '#5A1E9E', density=.7)
    drum(1.3, .62, .2, g, turn=(90, 0, 0))
    ring = bpy.ops.mesh.primitive_torus_add(major_radius=1.42, minor_radius=.055, major_segments=160, minor_segments=32)
    put(bpy.context.object, glass('#B9A2FF', '#6A4BE0'), turn=(90, 0, 0))
    slab([[(x * .72, y * .72) for x, y in brand()]], .26, .06, W(), at=(0, -.42, 0))
def clean():
    g = glass('#FF6C98', '#B01A62')
    drum(.74, 1.5, .16, g, r2=.98, at=(0, 0, -.25))
    for x, y, z, r in ((-.3, -.1, .05, .33), (.3, .05, .0, .36), (0, -.2, -.45, .34), (.08, .2, .35, .3)): ball(r, frost('#FFE3EC', .25), at=(x, y, z))
    drum(1.1, .2, .09, glass('#FF7FA5', '#B01E60'), at=(0, 0, .72))
    slab([soft([(-.34, 0), (.34, 0), (.34, .26), (-.34, .26)], .12), soft([(-.2, .0), (.2, .0), (.2, .14), (-.2, .14)], .06)], .2, .05, W(), at=(0, 0, .84))
def devai():
    for i in (-.46, 0, .46):
        for a in (0, 90): box(*((.2, 2.5, .16) if a else (2.5, .2, .16)), .07, W(), at=((i, 0, 0) if a else (0, i, 0)))
    box(1.95, 1.95, .52, .2, glass('#A56BFF', '#4A1AA8'))
    box(1.0, 1.0, .3, .13, frost('#F4ECFF', .35), at=(0, 0, .34))
    star = [(r * math.sin(R(a)), r * math.cos(R(a))) for a, r in ((i * 45, .36 if i % 2 == 0 else .11) for i in range(8))]
    o = slab([soft(star, .05)], .12, .03, glass('#8E4DFF', '#5B1FD0'), at=(0, 0, .52)); o.rotation_euler = (0, 0, 0)
def purge():
    back = soft([(-1.2, -.85), (1.2, -.85), (1.2, .72), (.05, .72), (-.18, .98), (-1.0, .98), (-1.2, .78)], .18)
    slab([back], .2, .08, glass('#4C86FF', '#123A9E'), at=(0, .34, 0))
    for x, z, t, y in ((-.2, .2, -5, .14), (.22, .12, 6, 0)): slab([soft([(-.72, -.7), (.72, -.7), (.72, .72), (-.72, .72)], .12)], .07, .03, W(), at=(x, y, z), turn=(0, t, 0))
    slab([soft([(-1.25, -.8), (1.25, -.8), (1.25, .42), (-1.25, .42)], .2)], .24, .1, glass('#6FA4FF', '#1C4CC4', rough=.12), at=(0, -.36, -.1), turn=(14, 0, 0))
def installers():
    outer, inner = soft([(-1.2, -.95), (1.2, -.95), (1.2, .05), (-1.2, .05)], .34), None
    tray = soft([(-1.25, .1), (-1.25, -1), (1.25, -1), (1.25, .1), (.8, .1), (.8, -.55), (-.8, -.55), (-.8, .1)], .2)
    slab([tray], .95, .14, glass('#FFC043', '#E0620A'))
    slab([soft([(-.24, 1.15), (.24, 1.15), (.24, .3), (.62, .3), (0, -.4), (-.62, .3), (-.24, .3)], .12)], .4, .12, W(), at=(0, 0, .02))
def tiles(tint, deep, away):
    for i, (x, z) in enumerate(((-.62, .62), (.62, .62), (-.62, -.62), (.62, -.62))):
        lone = away and i == 1
        box(1.06, .5, 1.06, .22, W() if lone else glass(tint, deep), at=(x + (.22 if lone else 0), -.5 if lone else 0, z + (.24 if lone else 0)), turn=(0, 16 if lone else 0, 0))
def gone(): tiles('#3FF0D0', '#0A9C98', True)
def apps():
    tiles('#7B93FF', '#4A35E0', False)
    slab([soft([(-.3, -.08), (.3, -.08), (.3, .08), (-.3, .08)], .07), ], .14, .04, W(), at=(.62, -.32, .62))
    slab([soft([(-.08, -.3), (.08, -.3), (.08, .3), (-.08, .3)], .07), ], .14, .04, W(), at=(.62, -.32, .62))
def analyze():
    def wedge(a, b, h, m, off):
        mid = R((a + b) / 2)
        o = slab([soft(arc(1.25, a, b) + arc(.42, b, a), .07, 3)], h, .09, m, at=(off * math.cos(mid), off * math.sin(mid), h / 2 - .4)); o.rotation_euler = (0, 0, 0)
    wedge(100, 330, .55, glass('#3FA7FF', '#0B3FA0'), .04); wedge(-26, 38, 1.0, glass('#C06BFF', '#5A1AA8'), .1); wedge(44, 94, .75, W(), .12)
def optimize():
    bolt = soft([(.3, 1.4), (-.85, -.22), (-.1, -.22), (-.32, -1.4), (.88, .3), (.1, .3)], .13)
    slab([bolt], .62, .17, glass('#FFA84A', '#E8343C'))
    slab([[(x * .5, y * .5) for x, y in bolt]], .1, .04, W(), at=(0, -.34, 0))
def status():
    slab([soft([(-1.35, -.95), (1.35, -.95), (1.35, .95), (-1.35, .95)], .4)], .42, .15, glass('#5CF0A0', '#0A9A6A'))
    tube([(x, -.32, z) for x, z in ((-.98, 0), (-.48, 0), (-.25, .5), (.08, -.52), (.32, .16), (.46, 0), (.98, 0))], .075, W())
def slim():
    box(2.35, .5, 2.35, .3, glass('#FF7AC0', '#6A1FA8'))
    for sx in (1, -1):
        head = soft([(.14, .14), (.72, .14), (.72, .34), (.48, .34), (.88, .74), (.74, .88), (.34, .48), (.34, .72), (.14, .72)], .05)
        slab([[(x * sx * .88, y * sx * .88) for x, y in head]], .2, .06, W(), at=(0, -.36, 0))
def settings():
    pts = []
    for i in range(8):
        for a, r in ((-15, 1.0), (-9.5, 1.32), (9.5, 1.32), (15, 1.0)): pts.append((r * math.cos(R(i * 45 + a)), r * math.sin(R(i * 45 + a))))
    slab([soft(pts, .1, 5)], .56, .13, glass('#B7A6FF', '#5A3FD0'))
    drum(.5, .3, .1, W(), at=(0, -.3, 0), turn=(90, 0, 0))
    drum(.24, .16, .06, glass('#A48DFF', '#5A3FD0'), at=(0, -.46, 0), turn=(90, 0, 0))
def done():
    drum(1.25, .55, .19, glass('#4FF0B4', '#0A9F88'), turn=(90, 0, 0))
    tube([(-.52, -.36, .0), (-.14, -.36, -.4), (.58, -.36, .42)], .13, W())

FLAT = {'devai', 'analyze'}
def studio(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene; s.render.engine = 'CYCLES'
    prefs = bpy.context.preferences.addons['cycles'].preferences; prefs.compute_device_type = 'METAL'; prefs.get_devices()
    for d in prefs.devices: d.use = True
    c = s.cycles; c.device = 'GPU'; c.samples = int(samples); c.use_denoising = True; c.max_bounces = 16; c.transmission_bounces = 14; c.film_transparent_glass = False
    c.sample_clamp_indirect = 6
    s.render.film_transparent = True; s.render.resolution_x = s.render.resolution_y = int(size)
    s.render.image_settings.file_format = 'PNG'; s.render.image_settings.color_mode = 'RGBA'
    s.view_settings.view_transform = 'Standard'; s.view_settings.look = 'None'
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True
    n, l = w.node_tree.nodes, w.node_tree.links
    co, ramp = n.new('ShaderNodeTexCoord'), n.new('ShaderNodeValToRGB'); sep = n.new('ShaderNodeSeparateXYZ'); mp = n.new('ShaderNodeMapRange'); mp.inputs[1].default_value = -1
    l.new(co.outputs['Generated'], sep.inputs[0]); l.new(sep.outputs[2], mp.inputs[0]); l.new(mp.outputs[0], ramp.inputs[0]); l.new(ramp.outputs[0], n['Background'].inputs[0])
    ramp.color_ramp.elements[0].color = lin('#3A1F66'); ramp.color_ramp.elements[1].color = lin('#D9D4FF'); n['Background'].inputs[1].default_value = .55
    def lamp(at, wide, high, power, color):
        d = bpy.data.lights.new('a', 'AREA'); d.shape = 'RECTANGLE'; d.size, d.size_y, d.energy, d.color = wide, high, power, lin(color)[:3]
        o = bpy.data.objects.new('a', d); bpy.context.collection.objects.link(o); o.location = at
        o.rotation_euler = (-Vector(at)).to_track_quat('-Z', 'Y').to_euler()
    lamp((-3.2, -3.6, 4.6), 3, 3, 215, '#FFFFFF')
    # A tall soft window in front: the broad sheen that slides over the faces.
    lamp((-5.5, -5.2, 2.6), 2.4, 6, 200, '#F2E9FF'); lamp((4.4, -1.2, 1.5), .7, 4, 190, '#FFC6E4')
    lamp((-4.2, 1.5, -.5), .8, 4, 170, '#B9C6FF'); flat = name in FLAT
    lamp((0, 3.8, 3), 4, 2, 45 if flat else 260, '#FFFFFF'); lamp((0, -1.5, -4.5), 3, 2, 60, '#FF9AD0')
    globals()[name]()
    # Everything turns together, like one object on a stand.
    hold = bpy.data.objects.new('hold', None); bpy.context.collection.objects.link(hold)
    for o in [o for o in bpy.context.collection.objects if o.type in ('MESH', 'CURVE')]: o.parent = hold
    hold.rotation_euler = (0, 0, R(38)) if name in FLAT else (R(-4), R(0), R(-24))
    cam = bpy.data.cameras.new('c'); cam.lens = 92; o = bpy.data.objects.new('c', cam); bpy.context.collection.objects.link(o); s.camera = o
    o.location = (0, -7.4, 7.0) if name in FLAT else (0, -9.7, 3.0)
    o.rotation_euler = (Vector((0, 0, -.02)) - o.location).to_track_quat('-Z', 'Y').to_euler()
    s.render.filepath = f'{out}/{name}.png'; bpy.ops.render.render(write_still=True)

for name in only or 'hero clean devai purge installers gone apps analyze optimize status slim settings done'.split(): studio(name)
