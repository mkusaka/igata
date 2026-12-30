"""Package TZif records and a searchable microsecond executor transition index."""

import datetime
import io
import json
import struct
import sys
import zipfile
from pathlib import Path
from zoneinfo import ZoneInfo

UTC = datetime.timezone.utc
EPOCH = datetime.datetime(1970, 1, 1, tzinfo=UTC)
START = -62135596800
END = int(datetime.datetime(2500, 1, 1, tzinfo=UTC).timestamp())


def explicit(raw):
    # Skip the legacy 32-bit section and read the full signed transition times.
    def header(offset):
        return struct.unpack_from(">6I", raw, offset + 20)

    utc, std, leaps, count, types, chars = header(0)
    offset = 44 + utc + std + 8 * leaps + 5 * count + 6 * types + chars
    count = header(offset)[3]
    return struct.unpack_from(f">{count}q", raw, offset + 44)


def changes(zone, after):
    # The recurring M rules in the pinned TZif tails have at most one change
    # per week. Bisect each change to the first second using Python zoneinfo.
    def offset(t):
        return int((EPOCH + datetime.timedelta(seconds=t)).astimezone(zone).utcoffset().total_seconds())

    old = offset(after)
    while after < END:
        end = min(after + 7 * 86400, END)
        new = offset(end)
        if old != new:
            lo, hi = after, end
            while hi - lo > 1:
                mid = (lo + hi) // 2
                if offset(mid) == old:
                    lo = mid
                else:
                    hi = mid
            yield hi, new
            old = new
        after = end


def main(wheel, dest):
    records = bytearray()
    known = {}
    tails = {}
    index = []
    with zipfile.ZipFile(wheel) as archive:
        for name in sorted(archive.namelist()):
            if not name.startswith("tzdata/zoneinfo/"):
                continue
            raw = archive.read(name)
            if not raw.startswith(b"TZif"):
                continue
            zone_name = name.removeprefix("tzdata/zoneinfo/")
            if raw not in known:
                zone = ZoneInfo.from_file(io.BytesIO(raw))
                times = [t for t in explicit(raw) if START < t < END]
                entries = [(START, int(datetime.datetime(1, 1, 2, tzinfo=zone).utcoffset().total_seconds()))]
                for t in times:
                    instant = EPOCH + datetime.timedelta(seconds=t)
                    entries.append((t, int(instant.astimezone(zone).utcoffset().total_seconds())))
                rule = raw.rsplit(b"\n", 2)[1]
                if b"," in rule:
                    if rule not in tails:
                        tails[rule] = list(changes(zone, max(entries[-1][0], 4102444800)))
                    # Use each zone's history until 2100. Later repetitions
                    # depend only on the recurring rule for that zone.
                    start = entries[-1][0]
                    assert start > -2208988800 and start < 4102444800
                    for t, shift in changes(zone, start):
                        if t >= 4102444800:
                            break
                        entries.append((t, shift))
                    entries.extend(tails[rule])
                address = len(records)
                records.extend(raw)
                for t, shift in entries:
                    records.extend(struct.pack("<qi", t, shift))
                known[raw] = address, len(raw), len(entries)
            pos, length, count = known[raw]
            index.append(f"({json.dumps(zone_name)},{pos},{length},{count}),")
    dest.joinpath("zones.bin").write_bytes(records)
    dest.joinpath("zones.rs").write_text("&[\n" + "\n".join(index) + "\n]\n")


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))
