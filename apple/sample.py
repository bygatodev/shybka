"""Проста модель для перевірки збірки: сходинки. sample.py вихід.stl"""
import struct, sys
t = []
def box(a, b):
    v = [[(a, b)[i >> k & 1][k] for k in range(3)] for i in range(8)]
    for q in ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)):
        t.extend(((v[q[0]], v[q[1]], v[q[2]]), (v[q[0]], v[q[2]], v[q[3]])))
for i in range(5): box((i * 12, 0, 0), (i * 12 + 12, 40, 10 + i * 10))
with open(sys.argv[1], "wb") as f:
    f.write(bytes(80) + struct.pack("<I", len(t)))
    for x in t: f.write(struct.pack("<12fH", 0, 0, 0, *[c for p in x for c in p], 0))
