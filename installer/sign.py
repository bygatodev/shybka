#!/usr/bin/env python3
"""Підпис оновлення.
  python3 sign.py new ключ.txt                                  - створити новий ключ (лише один раз!)
  python3 sign.py ключ.txt Shybka-setup.exe 0.8.0 зміни.txt     - зробити Shybka-setup.sig поруч з інсталятором
зміни.txt: рядки `uk ...` та `en ...`, коротко, до чотирьох на мову."""
import sys, os, re, hashlib
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
def load(p): return Ed25519PrivateKey.from_private_bytes(bytes.fromhex(re.search(r'^[0-9a-f]{64}$', open(p, encoding='utf-8').read(), re.M)[0]))
if sys.argv[1] == 'new':
    assert not os.path.exists(sys.argv[2]), 'такий файл уже є'
    k = Ed25519PrivateKey.generate()
    open(sys.argv[2], 'w', encoding='utf-8').write('СЕКРЕТНИЙ ключ оновлень Shybka.\nНікому не надсилати й не викладати на GitHub. Зберегти копію на флешці.\nБез нього встановлені програми не зможуть оновитися самі.\n\n' + k.private_bytes_raw().hex() + '\n')
    os.chmod(sys.argv[2], 0o600); print(k.public_key().public_bytes_raw().hex()); sys.exit()
key, exe, ver, notes = sys.argv[1:5]
assert re.fullmatch(r'\d+\.\d+\.\d+', ver)
b = open(exe, 'rb').read()
lines = [l.rstrip() for l in open(notes, encoding='utf-8') if l.strip()]
assert lines and all(l[:3] in ('uk ', 'en ') for l in lines)
t = '\n'.join(['shybka-update 1', f'version {ver}', f'size {len(b)}', f'sha256 {hashlib.sha256(b).hexdigest()}'] + lines) + '\n'
s = load(key).sign(t.encode()).hex()
out = os.path.join(os.path.dirname(os.path.abspath(exe)), 'Shybka-setup.sig')
open(out, 'w', encoding='utf-8', newline='\n').write(t + f'sig {s}\n'); print(out)
