"""Replay the pinned existing binding script, changing only its resource jobs=2 to 1."""
import hashlib,sys
from pathlib import Path
PIN='36717aa972cebc5534440626d52345775d60c799bee7c33228090e4ffb0863c8'
def serial_source(raw):
    assert hashlib.sha256(raw).hexdigest()==PIN, 'unexpected binding script identity'
    old=b"CARGO_BUILD_JOBS='2'"
    assert raw.count(old)==1
    return raw.replace(old,b"CARGO_BUILD_JOBS='1'",1)
def main():
    source=Path(sys.argv[1]).resolve(strict=True)
    raw=source.read_bytes()
    rewritten=serial_source(raw)
    print('IGATA_ABI_SERIAL_RESOURCE_OVERRIDE original='+PIN+' executed='+hashlib.sha256(rewritten).hexdigest(),flush=True)
    sys.argv=sys.argv[1:]
    exec(compile(rewritten,str(source),'exec'),{'__file__':str(source),'__name__':'__main__'})
if __name__=='__main__':main()
