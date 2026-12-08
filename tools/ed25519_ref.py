"""Ed25519 (RFC 8032, PureEdDSA over edwards25519) in plain Python, for the release tools and the tests.

The algorithm of RFC 8032, section 5.1, in the shape of its reference code (section 6): slow, and not hardened
against timing, so it only ever VERIFIES on a release path (tools/release_sig.py, the publish job). It signs
only test fixtures, with a seed everyone can derive (tests/sign_fixture.py); real signatures are made by OpenSSL
on the maintainer's Mac (tools/sign-release.sh). Grimoire itself verifies with the ed25519-compact crate
(rust/src/sigs.rs); tests/test_release_sig.py holds both to the RFC's test vectors.
"""
import hashlib

P = 2 ** 255 - 19
L = 2 ** 252 + 27742317777372353535851937790883648493
D = -121665 * pow(121666, P - 2, P) % P
SQRT_M1 = pow(2, (P - 1) // 4, P)


def _sha512_int(*parts):
    return int.from_bytes(hashlib.sha512(b''.join(parts)).digest(), 'little')


def _add(a, b):
    # extended coordinates (X, Y, Z, T), x = X/Z, y = Y/Z, x*y = T/Z
    pa = (a[1] - a[0]) * (b[1] - b[0]) % P
    pb = (a[1] + a[0]) * (b[1] + b[0]) % P
    pc = 2 * a[3] * b[3] * D % P
    pd = 2 * a[2] * b[2] % P
    e, f, g, h = pb - pa, pd - pc, pd + pc, pb + pa
    return (e * f % P, g * h % P, f * g % P, e * h % P)


def _mul(s, pt):
    q = (0, 1, 1, 0)
    while s > 0:
        if s & 1:
            q = _add(q, pt)
        pt = _add(pt, pt)
        s >>= 1
    return q


def _equal(a, b):
    return (a[0] * b[2] - b[0] * a[2]) % P == 0 and (a[1] * b[2] - b[1] * a[2]) % P == 0


def _recover_x(y, sign):
    if y >= P:
        return None
    x2 = (y * y - 1) * pow(D * y * y + 1, P - 2, P) % P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (P + 3) // 8, P)
    if (x * x - x2) % P:
        x = x * SQRT_M1 % P
    if (x * x - x2) % P:
        return None
    if (x & 1) != sign:
        x = P - x
    return x


_GY = 4 * pow(5, P - 2, P) % P
_GX = _recover_x(_GY, 0)
G = (_GX, _GY, 1, _GX * _GY % P)


def _compress(pt):
    zinv = pow(pt[2], P - 2, P)
    x, y = pt[0] * zinv % P, pt[1] * zinv % P
    return (y | ((x & 1) << 255)).to_bytes(32, 'little')


def _decompress(b):
    if len(b) != 32:
        return None
    y = int.from_bytes(b, 'little')
    sign = y >> 255
    y &= (1 << 255) - 1
    x = _recover_x(y, sign)
    return None if x is None else (x, y, 1, x * y % P)


def _expand(seed):
    if len(seed) != 32:
        raise ValueError('an Ed25519 secret key is 32 bytes')
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], 'little')
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]


def public_key(seed):
    """The 32-byte public key of a 32-byte secret key (seed)."""
    a, _ = _expand(seed)
    return _compress(_mul(a, G))


def sign(seed, msg):
    """The 64-byte signature of msg by the secret key seed (deterministic, as RFC 8032 has it)."""
    a, prefix = _expand(seed)
    pub = _compress(_mul(a, G))
    r = _sha512_int(prefix, msg) % L
    rs = _compress(_mul(r, G))
    h = _sha512_int(rs, pub, msg) % L
    return rs + ((r + h * a) % L).to_bytes(32, 'little')


def verify(public, msg, signature):
    """Whether signature (64 bytes) is public's (32 bytes) over msg. Never raises on bad input."""
    if len(public) != 32 or len(signature) != 64:
        return False
    a = _decompress(public)
    r = _decompress(signature[:32])
    if a is None or r is None:
        return False
    s = int.from_bytes(signature[32:], 'little')
    if s >= L:
        return False
    h = _sha512_int(signature[:32], public, msg) % L
    return _equal(_mul(s, G), _add(r, _mul(h, a)))
