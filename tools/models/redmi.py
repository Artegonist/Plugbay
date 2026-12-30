"""Original REDMI Buds 8 Pro illustration, dimensions in mm. No external assets.
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/models/redmi.py
"""
from math import cos, pi, sin, radians, copysign
from pathlib import Path
import sys

import bpy
from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).parent))
from export import Model

model = Model()
mm = Matrix.Scale(.001, 4)
move = Matrix.Translation
identity = Matrix.Identity(4)
SHELL, LINER, METAL, CHROME, SILICONE, MESH, LED, MARK, GLASS = range(34, 43)


def rot(axis, angle):
    return Matrix.Rotation(radians(angle), 4, axis)


def emit(ob, transform, material):
    model.mesh(ob, mm @ transform, part, lambda _: material)


def spow(x, e):
    return copysign(abs(x)**e, x)


def ring(x, y, z, power=1, n=96):
    return [(x*spow(cos(i*2*pi/n), power), y*spow(sin(i*2*pi/n), power), z)
            for i in range(n)]


def loft(rows, material, transform=identity, reverse=False):
    n = len(rows[0])
    faces = []
    for j in range(len(rows)-1):
        for i in range(n):
            a, b = j*n+i, j*n+(i+1) % n
            face = (a, b, b+n, a+n)
            faces.append(face[::-1] if reverse else face)
    mesh = bpy.data.meshes.new('Shell')
    mesh.from_pydata([v for row in rows for v in row], [], faces=faces)
    for f in mesh.polygons:
        f.use_smooth = True
    mesh.update()
    emit(bpy.data.objects.new('Shell', mesh), transform, material)


def roundbox(position, dimensions, radius, material, transform=identity):
    bpy.ops.mesh.primitive_cube_add()
    ob = bpy.context.object
    ob.data.transform(Matrix.Diagonal((*[d/2 for d in dimensions], 1)))
    bevel = ob.modifiers.new('Edge', 'BEVEL')
    bevel.width, bevel.segments = radius, 8
    for f in ob.data.polygons:
        f.use_smooth = True
    ob.modifiers.new('Normals', 'WEIGHTED_NORMAL')
    emit(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()),
         transform @ move(position), material)


def sphere(position, radii, material, transform=identity):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=40, ring_count=26)
    ob = bpy.context.object
    for f in ob.data.polygons:
        f.use_smooth = True
    emit(ob, transform @ move(position) @ Matrix.Diagonal((*radii, 1)), material)


# The two halves share one continuous rounded silhouette. Cup rims transition
# into the outline at the seam; the centre bridge meets at x=0.
for part, depth in enumerate((27.4, 20.88)):
    d = 1 if part else -1
    rows = []
    for i in range(33):
        a = max(.00001, i*pi/64)
        k = sin(a)**.61
        rows.append(ring(30.5*k, 12.58*k, d*(.48+(depth-.48)*cos(a)**.65), .76))
    rows.extend([ring(30.42,12.5,d*.29,.76), ring(30.2,12.28,d*.19,.76)])
    loft(rows, SHELL, reverse=bool(part))
    loft([ring(30.2,12.28,d*.19,.76), ring(29.9,11.98,d*.18,.76),
          ring(29.82,11.9,d*.08,.76), ring(29.6,11.68,0,.76)], METAL, reverse=bool(part))
    rim = ring(29.6,11.68,0,.76,128)
    for side in (-1, 1):
        # Walk the perimeter of half of the tray, then its straight inside edge.
        edge = [Vector((side*x, y, z)) for x, y, z in [rim[i] for i in range(-32,33)]]
        edge += [Vector((0,11.68*(1-i/16),0)) for i in range(1,32)]
        rows = [edge]
        for angle in range(0, 91, 5):
            a = radians(angle)
            k = cos(a)**.76 if angle < 90 else 0
            h = (11 if part else 24.7)*sin(a)**1.4
            rows.append([(side*(14.7+12.95*k*cos((i-32)*pi/48)),
                          10.35*k*sin((i-32)*pi/48), d*h) for i in range(96)])
        loft(rows, LINER, reverse=side == d)
    roundbox((0,11.62,d*1.13),(19,1.2,2.2),.54,METAL)
    if not part:
        roundbox((0,-12.56,-4.0),(12.3,.32,.69),.15,LED)
        roundbox((0,0,-27.29),(9.2,3.3,.52),.25,MESH)
        roundbox((0,0,-27.54),(7.1,1.2,.21),.1,GLASS)


for part in (2,3):
    # Local +Y points into the ear. Model both lips of the silicone sleeve,
    # leaving a true opening down to the recessed grille.
    nozzle = rot('X', -106)
    sphere((0,0,0),(8.25,9.3,8.25),SHELL, rot('X',-16))
    loft([ring(r,r,z,n=56) for z,r in [(5,5.8),(6.1,6.18),(6.45,6.0),(6.6,5.6),
          (7.3,5.6),(8,4.6)]], METAL, nozzle)
    loft([ring(r,r,z,n=56) for z,r in [(6.65,5.28),(6.6,5.87),(6.88,6.19),
          (7.55,6.29),(9.4,6.08),(11.0,5.63),(12.35,4.85),(13.1,3.98),
          (13.4,3.15),(13.3,2.64),(12.95,2.39),(11.25,2.3)]], SILICONE, nozzle)
    sphere((0,0,11.24),(2.35,2.35,.18),MESH,nozzle)
    for i in range(9):
        roundbox((0,0,11.46),(4.42,.12,.1),.04,GLASS,nozzle @ rot('Z', i*20))
    # Capsule stems and inset polished touch strips.
    roundbox((0,-6.61,-9.27),(6.92,6.92,26.22),3.42,SHELL)
    roundbox((0,-8.78,-9.12),(5.7,3.25,24.6),1.61,GLASS)
    roundbox((0,-9.04,-9.12),(5.12,3.13,23.8),1.55,CHROME)
    bpy.ops.object.text_add()
    ob = bpy.context.object
    ob.data.body, ob.data.size = 'REDMI', 1.83
    ob.data.align_x = ob.data.align_y = 'CENTER'
    bpy.ops.object.convert(target='MESH')
    emit(bpy.context.object, move((0,-10.62,-16.67)) @ rot('X',90) @ rot('Z',90), MARK)
    sphere((0,-6.61,-22.35),(.66,.66,.14),MESH)
    sphere((0,0,8.21),(1.85,.35,.16),MESH)
    for side in (-1,1):
        sphere((side*4.47,-7.56,1.03),(.33,.31,1.09),MESH)

model.save('redmi')
