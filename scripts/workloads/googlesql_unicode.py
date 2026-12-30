"""Pack the build Python's Unicode normalization and case folding data."""
from pathlib import Path
import struct
import sys
import unicodedata as u


def build():
    # Each scalar record holds NFD, NFKD and casefold offsets followed by
    # its combining class. Offset zero represents an identity mapping.
    data = bytearray(b"\0")
    offsets = {}

    def intern(value, original):
        if value == original:
            return 0
        if value not in offsets:
            offsets[value] = len(data)
            encoded = value.encode()
            data.append(len(encoded))
            data.extend(encoded)
        return offsets[value]

    entries = bytearray()
    pairs = []
    for i in range(0x110000):
        c = chr(i)
        nfd = u.normalize("NFD", c)
        nfkd = u.normalize("NFKD", c)
        folded = c.casefold()
        cc = u.combining(c)
        if cc == 0 and c == nfd == nfkd == folded:
            continue
        entries.extend(
            struct.pack(
                "<5I", i, intern(nfd, c), intern(nfkd, c), intern(folded, c), cc
            )
        )
        # Canonical decompositions of Hangul syllables are algorithmic
        # and omitted by UnicodeData.txt. Recover their last composition.
        if 0xAC00 <= i <= 0xD7A3:
            pairs.append((ord(u.normalize("NFC", nfd[:-1])), ord(nfd[-1]), i))
        else:
            seq = u.decomposition(c).split()
            if len(seq) == 2 and not seq[0].startswith("<"):
                left, right = (int(x, 16) for x in seq)
                if u.normalize("NFC", chr(left) + chr(right)) == c:
                    pairs.append((left, right, i))
    header = struct.pack("<II", len(entries), len(pairs) * 12)
    composition = b"".join(struct.pack("<III", *p) for p in sorted(pairs))
    return header + entries + composition + data


if __name__ == "__main__":
    Path(sys.argv[1], "unicode.bin").write_bytes(build())
    print(f"Packed Unicode {u.unidata_version} normalization and case folding")
