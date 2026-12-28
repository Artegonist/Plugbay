"""Original, illustrative CMF Buds Pro 2, WH-1000XM5 and Nothing Ear geometry.
Run: blender -b --factory-startup -P tools/models/headphones.py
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
        bpy.ops.mesh.primitive_cylinder_add(vertices=64)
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


model = Model()
base = Matrix.Identity(4)
for side in (-1, 1):
    part = 2 if side < 0 else 3

    def bud(*args, **kw):
        shape(*args, part=part, **kw)

    bud((0, 0, 0), (8.25, 7.9, 8.1), 16, ball=True)
    bud((0, 2.4, 0), (7.75, 7.6, 2.0), 17, .17, axis='Y')
    bud((0, 4, 0), (7.7, 5.85, 7.4), 16, ball=True)
    bud((0, 9, 0), (3.45, 3.45, 2.2), 17, .16, axis='Y')
    bud((0, 12.4, 0), (6.4, 4.1, 6.15), 18, ball=True)
    bud((0, 16, 0), (3.25, 3.1, .5), 17, .4, axis='Y')
    bud((0, 16.5, 0), (2.5, 2.45, .11), 9, .1, axis='Y')
    x = side * 2.4
    bud((x, -5.75, -8.6), (3.25, 3.25, 15.95), 16, .74)
    bud((x, -5.75, -23.12), (2.97, 2.97, .24), 17, .18)
    bud((x, -5.75, -23.52), (2.86, 2.86, .45), 16, .5)
    bud((x, -5.75, -24), (1.25, 1.25, .14), 4, .1)
    bud((x, -8.99, 2.2), (1.14, .15, .32), 9, ball=True)
    bud((x, -8.99, -19), (.37, .1, .37), 9, ball=True)
    bud((-side * 4, -6.5, -.85), (1.1, .46, .88), 9, ball=True)
    label('cmf', (x, -9.03, -12.1), (pi / 2, pi / 2, 0), 2.6, 19, part)
model.save('cmf')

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
model.save('sony')


def rounded(loc, dimensions, bevel, material, part):
    bpy.ops.mesh.primitive_cube_add()
    ob = bpy.context.object
    ob.data.transform(Matrix.Diagonal((*[v / 2 for v in dimensions], 1)))
    make(part, Matrix.Translation(loc), material, bevel)


# Nothing's short rectangular stem: a polished edge, inset dark electronics,
# ribbed coil, microphone grille, channel dot and lettering. Opaque cutaway
# illustration, so it also works with the single-pass depth buffer.
for name, shell, length, width, mark in [
        ('ear2', 24, 26.1, 6.6, 'NOTHING ear (2)'),
        ('ear-a', 25, 25.4, 7.4, 'NOTHING ear (a)'),
        ('ear', 27, 25.8, 6.9, 'NOTHING ear')]:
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
