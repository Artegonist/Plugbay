"""Original, illustrative CMF, Huawei, Samsung, Sony and Nothing geometry.
Run: blender -b --factory-startup -P tools/models/headphones.py [-- cmf galaxy ...]
"""
import math
import sys
from pathlib import Path

import bpy
from mathutils import Euler, Matrix, Vector

sys.path.insert(0, str(Path(__file__).parent))
from export import Model

pi = math.pi
MM = Matrix.Scale(.001, 4)
selection = set(sys.argv[sys.argv.index('--') + 1:]) if '--' in sys.argv else set()


def wanted(name):
    return not selection or name in selection


def make(part, matrix, color, modifier=0):
    ob = bpy.context.object
    if modifier:
        bevel = ob.modifiers.new('Rounded edge', 'BEVEL')
        bevel.width, bevel.segments = modifier, 6
        ob.modifiers.new('Surface', 'WEIGHTED_NORMAL')
    for p in ob.data.polygons:
        p.use_smooth = True
    dg = bpy.context.evaluated_depsgraph_get()
    ob = ob.evaluated_get(dg)
    model.mesh(ob, MM @ base @ matrix @ ob.matrix_world, part, lambda _: color)


def shape(loc, scale, color, bevel=0, *, axis='Z', part=0, ball=False, torus=False):
    if ball:
        bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=28)
    elif torus:
        bpy.ops.mesh.primitive_torus_add(major_segments=80, minor_segments=32,
                                       major_radius=1, minor_radius=torus)
    else:
        bpy.ops.mesh.primitive_cylinder_add(vertices=12 if max(scale[:2]) < .15 else 64)
    rot = {'X': (0, pi / 2, 0), 'Y': (pi / 2, 0, 0), 'Z': (0, 0, 0)}[axis]
    make(part, Matrix.Translation(loc) @ Euler(rot).to_matrix().to_4x4()
         @ Matrix.Diagonal((*scale, 1)), color, bevel)


def label(caption, loc, angle, size, mat, part):
    bpy.ops.object.text_add()
    ob = bpy.context.object
    ob.data.body, ob.data.size = caption, size
    ob.data.align_x = ob.data.align_y = 'CENTER'
    ob.data.extrude = .035
    bpy.ops.object.convert(target='MESH')
    make(part, Matrix.Translation(loc) @ Euler(angle).to_matrix().to_4x4(), mat)


def rounded(loc, dimensions, bevel, material, part):
    bpy.ops.mesh.primitive_cube_add()
    ob = bpy.context.object
    ob.data.transform(Matrix.Diagonal((*[v / 2 for v in dimensions], 1)))
    make(part, Matrix.Translation(loc), material, bevel)


for name in ('sony', 'headset'):
    if not wanted(name):
        continue
    model = Model()
    base = Matrix.Identity(4)
    # Continuous padded headband with slim metal sliders.
    curve = bpy.data.curves.new('Band', 'CURVE')
    curve.dimensions, curve.bevel_depth, curve.bevel_resolution = '3D', 8, 8
    path = curve.splines.new('POLY')
    path.points.add(80)
    for i, pt in enumerate(path.points):
        a = math.radians(-92 + 184 * i / 80)
        pt.co = (80 * math.sin(a), 0, 15 + 80 * math.cos(a), 1)
        pt.radius = 1 - .24 * (abs(a) / 1.61) ** 8
    ob = bpy.data.objects.new('Band', curve)
    bpy.context.collection.objects.link(ob)
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    bpy.ops.object.convert(target='MESH')
    make(0, Matrix.Diagonal((1, 1.42, 1, 1)), 20)
    for side in (-1, 1):
        base = Matrix.Translation((side * 80, 0, 0))
        shape((0, 0, 13), (6.8, 9.1, 1.4), 21, .2)
        shape((0, 0, 6), (6.9, 9.2, 6), 22, .18)
        shape((0, 0, -5), (4.3, 6.6, 12), 21, .18)
        shape((0, 0, -12), (6.8, 8.4, 7.8), 22, .38)
        if name == 'sony':
            label('SONY', (side * 6.95, 0, 6), (pi / 2, 0, side * pi / 2), 4.3, 23, 0)
        base = Matrix.Translation((side * 72, 0, -59)) @ Euler((.12, side * .16, side * .09)).to_matrix().to_4x4()

        def cup(x, w, h, depth, mat, bevel):
            shape((side * x, 0, 0), (h, w, depth), mat, bevel, axis='X')

        cup(0, 42.4, 52.5, 13.2, 22, .56)
        cup(3, 40.4, 50, 11.3, 22, .87)
        cup(-10, 42.2, 52, 2, 9, .34)
        cup(-14, 42.7, 52.2, 3.6, 20, .28)
        cup(-19, 39, 49, 2, 9, .3)
        shape((-side * 25, 0, 0), (40, 32, 40), 20, axis='X', torus=.32)
        for y, z in [(-38.2, 1), (38.2, 1), (0, -47.5)]:
            shape((side * 10.5, y, z), (1.4, 3.3, 1.7), 9, ball=True)
        shape((0, -42.2, -3), (1.8, 1.4, 6.1), 9, ball=True)
    model.save(name)



# Nothing's short rectangular stem: a polished edge, inset dark electronics,
# ribbed coil, microphone grille, channel dot and lettering. Opaque cutaway
# illustration, so it also works with the single-pass depth buffer.
for name, shell, length, width, mark in [
        ('ear2', 24, 26.1, 6.6, 'NOTHING ear (2)'),
        ('ear-a', 25, 25.4, 7.4, 'NOTHING ear (a)'),
        ('ear', 27, 25.8, 6.9, 'NOTHING ear')]:
    if not wanted(name):
        continue
    model = Model()
    base = Matrix.Identity(4)
    for side in (-1, 1):
        part = 2 if side < 0 else 3

        def piece(*args, **kwargs):
            shape(*args, **kwargs, part=part)

        piece((0, 0, 0), (8.15, 7.95, 8.2), shell, ball=True)
        piece((0, 2, 0), (8.02, 7.95, .45), 21, .28, axis='Y')
        piece((0, 4.5, 0), (7.7, 5.8, 7.65), shell, ball=True)
        piece((0, 9.6, 0), (3.95, 4., 2.8), 21, .24, axis='Y')
        piece((0, 12.5, 0), (6.6, 4.7, 6.4), shell, ball=True)
        piece((0, 16.8, 0), (3.7, 3.7, .58), shell, .45, axis='Y')
        piece((0, 17.3, 0), (2.7, 2.7, .14), 9, .2, axis='Y')
        piece((-side * 6.5, -4.3, .2), (.61, .81, 1.65), 8, ball=True)
        x = side * 2.7
        z = 5.8 - length / 2
        rounded((x, -6.45, z), (width, 5.8, length), 1.65, 28, part)
        rounded((x, -8.57, z), (width - 1., 2.14, length - 1.4), .96, 8, part)
        rounded((x, -9.54, z - 2.35), (width - 2., .37, length - 7.9), .16, 9, part)
        for i in range(9):
            rounded((x + side * 1.38, -9.78, -.7 - i * .53), (1.28, .12, .26), .05, 21, part)
        piece((x - side * .9, -9.62, 2.65), (1.23, 1.23, .2), 26 if side == 1 else 24, .2, axis='Y')
        piece((x + side * 1.47, -9.68, 2.56), (.53, .53, .17), 9, .1, axis='Y')
        piece((x, -6.45, 5.8 - length), (1.45, .93, .22), 9, .25)
        for h in [-15, -17.8]:
            piece((x, -3.56, h), (1., 1., .19), 5, .25, axis='Y')
        label(mark, (x - side * .63, -9.78, -10.), (pi / 2, pi / 2, 0), 1.42, 3, part)
    model.save(name)


# Case and stems use independent radii in plan and in section. The gently
# radiused, flat faces must not taper like bevelled unit cylinders.
def plate(loc, width, depth, height, radius, edge, color, part=0, pose=None, wells=()):
    vertices, faces = [], []
    # Roll the outside lip before the boolean pockets. A bevel modifier after
    # the cuts clamps all radii to the shortest edge inside any pocket.
    for sign in (-1, 1):
        r = edge if not wells or (sign > 0) == (part == 1) else min(.45, edge)
        for step in range(7):
            theta = (step if sign > 0 else 6-step) * pi/12
            z = sign * (height/2 - r + r*math.sin(theta))
            radial = radius - r * (1 - math.cos(theta))
            for j in range(4):
                x = (width/2 - radius) * (1 if j in (0, 3) else -1)
                y = (depth/2 - radius) * (1 if j < 2 else -1)
                for i in range(15):
                    a = (j + i/14) * pi/2
                    vertices.append((x + radial * math.cos(a), y + radial * math.sin(a), z))
    n = 60
    last = len(vertices) - n
    for ring in range(0, last, n):
        for i in range(n):
            k = ring + (i+1) % n
            faces.append((ring+i, k, n+k, n+ring+i))
    faces += [tuple(reversed(range(n))), tuple(range(last, last+n))]
    data = bpy.data.meshes.new('Shell')
    data.from_pydata(vertices, [], faces)
    ob = bpy.data.objects.new('Shell', data)
    bpy.context.collection.objects.link(ob)
    for center, radii, angle in wells:
        bpy.ops.mesh.primitive_uv_sphere_add(segments=40, ring_count=24)
        cutter = bpy.context.object
        cutter.location = Vector(center) - Vector(loc)
        cutter.scale, cutter.rotation_euler.z = radii, angle
        cut = ob.modifiers.new('Pocket', 'BOOLEAN')
        cut.operation, cut.object = 'DIFFERENCE', cutter
    bpy.context.view_layer.objects.active = ob
    bpy.context.view_layer.update()
    if wells:
        ob.modifiers.new('Planar faces', 'WEIGHTED_NORMAL')
    make(part, Matrix.Translation(loc) @ (pose or Matrix.Identity(4)), color)


def mark(x, y, z, r, color, part):
    # Ring, perforated circle and disc. Keep the tiny pads flat and legible.
    global base
    origin = base
    base = base @ Matrix.Translation((x, y, z)) @ Matrix.Diagonal((r, r, 1, 1))
    shape((-2.25, 0, 0), (.9, .9, .42), color, part=part, torus=.105)
    shape((2.25, 0, 0), (1, 1, .034), color, part=part)
    for i in range(-2, 3):
        for j in range(-2, 3):
            if i*i+j*j <= 5:
                shape((i*.43, j*.43, 0), (.116, .116, .026), color, part=part)
    base = origin


def cmf_case():
    global base
    base = Matrix.Identity(4)
    wells = []
    for x, y, side in [(-10., -5., -1), (5., 10., 1)]:
        wells += [((x+side*3.3, y+side*3.3, -.55), (9.4, 12.9, 11.8), -pi/4),
                  ((x+7.35, y-7.35, -.55), (5.2, 17., 5.2), pi/4)]
    plate((0, 0, -6.55), 53.4, 53.4, 12.9, 12.1, 3.3, 29, wells=wells)
    # Thin parting line, hinge, pair button, status LED and USB-C port.
    plate((0, 0, -.01), 51.5, 51.5, .22, 11.2, .08, 17, wells=wells)
    shape((15.3, -15.4, .11), (3.25, 3.25, .05), 17, part=0)
    shape((15.3, -15.4, .17), (3.13, 3.13, .06), 29, part=0)
    shape((0, -26.69, -5), (.55, .55, .12), 3, .15, axis='Y')
    rounded((0, 26.2, -1.1), (16.3, 1.35, 3.7), .5, 17, 0)
    face = Matrix.Rotation(pi/2, 4, 'X')
    plate((0, 26.69, -7.5), 9.4, 3.25, .25, 1.6, .1, 9, pose=face)
    rounded((0, 26.88, -7.5), (6.5, .25, .76), .12, 21, 0)
    label('CMF by NOTHING', (-11, 11, .16), (0, 0, -pi/4), 2.15, 31, 0)
    # Lid coordinates are relative to the hinge, not the centre of its box.
    base = Matrix.Translation((0, -25.7, 0))
    hollows = [((x, y, 0), (a, b, 7.6), r) for (x, y, _), (a, b, _), r in wells]
    plate((0, 0, 4.86), 53.4, 53.4, 9.48, 12.1, 3.2, 29, 1, wells=hollows)
    mark(8.4, -15., 9.62, 3., 31, 1)
    base = base @ Matrix.Translation((-14.2, 14.2, 9.55))
    shape((0, 0, -.08), (11.1, 11.1, .45), 17, .08, part=1)
    shape((0, 0, .45), (10.8, 10.8, .59), 30, .15, part=1)
    for i in range(84):
        a = 2*pi*i/84
        shape((10.78*math.cos(a), 10.78*math.sin(a), .48), (.094, .094, .42), 21, part=1)
    for x in (-6.15, 6.15):
        rounded((x, 0, 1.04), (6.2, .47, .08), .035, 21, 1)
        rounded((x, -.12, 1.09), (6.1, .2, .06), .02, 24, 1)


def cmf_pair(shell, tip, accent, print_color):
    global base
    for side, part in [(-1, 2), (1, 3)]:
        base = Matrix.Identity(4)
        def bud(loc, scale, color, **kw):
            shape(loc, scale, color, part=part, **kw)
        bud((side*1.1, 5.6, .15), (8.35, 8.05, 8.7), shell, ball=True)
        bud((.2*side, .55, 6.9), (.77, .59, .67), 9, ball=True)
        # Angled silicone tip with a recessed speaker grille.
        base = (Matrix.Translation((side*1.1, 5.6, .15))
                @ Euler((-.42, 0, -side*.69)).to_matrix().to_4x4())
        bud((0, 7.75, 0), (4.55, 4.55, .53), accent, axis='Y')
        bud((0, 9.7, 0), (5.9, 5.96, 2.4), tip, axis='Y', bevel=.9)
        bud((0, 11.9, 0), (4.04, 4.15, .35), tip, axis='Y', bevel=.26)
        bud((0, 12.25, 0), (2.98, 3.1, .08), accent, axis='Y')
        for i in (-1, 0, 1):
            for j in (-1, 0, 1):
                bud((1.42*i, 12.34, 1.42*j), (.54, .54, .05), 9, axis='Y')
        base = Matrix.Identity(4)
        plate((0, -.1, -10.55), 7.55, 27.7, 6.65, 3.76, 1.65, shell, part,
              pose=Matrix.Rotation(pi/2, 4, 'X'))
        bud((0, -3.43, .18), (1.78, 1.78, .04), accent, axis='Y')
        if side < 0:
            bud((0, -3.49, .18), (1., 1., .03), shell, axis='Y')
        for z in (-12.3, -18.3):
            bud((0, 3.22, z), (.85, .85, .09), 30, axis='Y')
        bud((side*3.72, -.35, -19.1), (.13, .33, .85), 9, ball=True)
        base = Matrix.Translation((0, -3.44, -17.55)) @ Euler((pi/2, pi/2, 0)).to_matrix().to_4x4()
        if print_color is not None:
            mark(0, 0, 0, 1.14, print_color, part)


for name in ('cmf', 'cmf-pair', 'buds'):
    if not wanted(name):
        continue
    model = Model()
    if name == 'cmf':
        cmf_case()
    if name == 'buds':
        cmf_pair(24, 3, 21, None)
    else:
        cmf_pair(16, 18, 17, 31)
    model.save(name)


def tube(points, radius, color, part=0):
    curve = bpy.data.curves.new('Cable', 'CURVE')
    curve.dimensions, curve.bevel_depth, curve.bevel_resolution = '3D', radius, 3
    path = curve.splines.new('BEZIER')
    path.bezier_points.add(len(points)-1)
    for p, v in zip(path.bezier_points, points):
        p.co = v
        p.handle_left_type = p.handle_right_type = 'AUTO'
    ob = bpy.data.objects.new('Cable', curve)
    bpy.context.collection.objects.link(ob)
    bpy.ops.object.select_all(action='DESELECT')
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    bpy.ops.object.convert(target='MESH')
    make(part, Matrix.Identity(4), color)


# Compact pebble-shaped buds, blade stems and open clips have different
# silhouettes even at the 48-point size in the device list.
for name in ('galaxy', 'blade', 'clip'):
    if not wanted(name):
        continue
    model = Model()
    base = Matrix.Identity(4)
    for side, part in [(-1, 2), (1, 3)]:
        def pod(x, y, z, radii, mat):
            shape((side*x, y, z), radii, mat, ball=True, part=part)
        if name == 'clip':
            tube([(0, 0, 0), (6*side, 1, 1), (9*side, 7, 3), (6*side, 14, 6),
                  (-2*side, 15, 7)], 1.72, 21, part)
            pod(0, 0, 0, (6.4, 6.4, 6.4), 27)
            pod(-2, 15, 7, (6, 5.2, 9.4), 22)
            pod(-.3, -6.34, .3, (2.2, .18, 2.3), 8)
            for z in (6, 8.4):
                pod(-1, 10, z, (.69, .24, .69), 5)
        elif name == 'galaxy':
            pod(0, 0, 0, (9.6, 8.5, 10.4), 22)
            pod(0, -3.3, 0, (9.41, 6.1, 9.9), 8)
            pod(0, -3.78, 0, (9.28, 6.1, 9.7), 32)
            pod(2.8, -8.94, 3.9, (.63, .38, .64), 8)
            pod(0, -9.25, -3.5, (2.4, .33, .54), 9)
            pod(-7.7, 6, 0, (6.3, 5.8, 6.3), 20)
            pod(-12.7, 6, .15, (1.45, 3.41, 3.74), 8)
            for z in (-2., 2.):
                pod(4, 7.3, z, (.87, .42, .87), 5)
        else:
            pod(0, 0, 0, (8.4, 8.6, 8.9), 30)
            pod(-7.8, 5, .6, (6, 5.6, 6.2), 20)
            pod(-12.9, 5, .6, (1.2, 3.42, 3.6), 8)
            rounded((side*4.1, -5, -10), (5.3, 5.4, 29.8), .8, 30, part)
            rounded((side*4.1, -7.7, -14), (1.8, .32, 17), .12, 21, part)
            rounded((side*4.1, -7.88, -14), (1., .17, 15), .07, 24, part)
            pod(4.1, -5, -24.9, (1.2, 1.1, .19), 26 if side > 0 else 33)
    model.save(name)

if wanted('neckband'):
    model = Model()
    base = Matrix.Identity(4)
    tube([(-66, 0, -5), (-71, 8, 50), (-56, 12, 85), (0, 15, 102),
          (56, 12, 85), (71, 8, 50), (66, 0, -5)], 3.5, 20)
    for side in (-1, 1):
        base = Matrix.Diagonal((side, 1, 1, 1))
        rounded((66, 0, -27), (12, 11, 60), 5, 22, 0)
        rounded((66, -5.45, -24), (5, 1.7, 22), .82, 16 if side > 0 else 21, 0)
        tube([(66, 0, -55), (57, -4, -91), (27, -7, -95), (10, -10, -52),
              (16, -12, 0)], 1.52, 20)
        shape((16, -12, 5), (10, 10, 10), 22, ball=True)
        shape((7, -12, 5), (6.1, 6.1, 4), 9, .76, axis='X')
        shape((24, -12, 5), (6.6, 6.6, 2), 21, .3, axis='X')
    model.save('neckband')
