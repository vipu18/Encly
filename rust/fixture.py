"""Generate a synthetic Encly schema 6 fixture separately from RustCrypto."""
import hashlib
import json
import pathlib
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

def derive(key, salt, purpose):
    return HKDF(hashes.SHA256(), 32, salt, b"encly/backup/" + purpose + b"/v1").derive(key)

words = b"abandon " * 11 + b"about"
root = derive(hashlib.sha256(words).digest(), b"encly/backup/salt/v1", b"root")
salt, nonce = bytes(range(32)), bytes(range(12))
key = derive(root, salt, b"file")
note = dict(uid="n1", title="Sample", value="hello", description="", date=1,
            dateCreate=1, tagUids=[], isTrash=False, isPinned=False, isArchived=False,
            color="none", textSize=None, lineSpacing=None)
plain = json.dumps(dict(schema=6, exportedAt=1, tags=[], notes=[note], tasks=[], settings={})).encode()
header = b"ENCLYBAK\0\1\1 " + salt + b"\x0c" + nonce + (len(plain)+16).to_bytes(4, "big")
pathlib.Path("fixture.txt").write_text((header + AESGCM(key).encrypt(nonce, plain, header)).hex()+"\n")
