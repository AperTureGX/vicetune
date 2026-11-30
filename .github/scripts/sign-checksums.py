"""Signs a release's checksums.txt for ViceTune's in-app updater.

The updater downloads checksums.txt and checksums.txt.sig, a raw 64-byte
Ed25519 signature over the exact bytes of checksums.txt, and checks it with
the public key built into the app (assets/vicetune-update-public-key.hex).

The private key comes from the VICETUNE_SIGNING_KEY secret as 64 hexadecimal
digits. Before writing, the signature is checked against the app's public key
so a wrong secret fails the build instead of publishing an update nobody can
install.

Usage: python sign-checksums.py checksums.txt checksums.txt.sig
"""

import os
import pathlib
import sys

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import (
    Ed25519PrivateKey,
    Ed25519PublicKey,
)

ROOT = pathlib.Path(__file__).resolve().parents[2]


def main() -> None:
    checksums, signature_path = map(pathlib.Path, sys.argv[1:3])
    secret = os.environ.get("VICETUNE_SIGNING_KEY", "").strip()
    if len(secret) != 64:
        sys.exit(
            "VICETUNE_SIGNING_KEY is missing or not 64 hexadecimal digits. "
            "Add it under Settings > Secrets and variables > Actions."
        )
    key = Ed25519PrivateKey.from_private_bytes(bytes.fromhex(secret))
    data = checksums.read_bytes()
    signature = key.sign(data)
    public_hex = (ROOT / "assets" / "vicetune-update-public-key.hex").read_text().strip()
    try:
        Ed25519PublicKey.from_public_bytes(bytes.fromhex(public_hex)).verify(signature, data)
    except InvalidSignature:
        sys.exit("VICETUNE_SIGNING_KEY does not match assets/vicetune-update-public-key.hex.")
    signature_path.write_bytes(signature)
    print(f"Signed {checksums.name} ({len(signature)} bytes)")


if __name__ == "__main__":
    main()
