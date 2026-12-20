"""Offline integration check using the mobile ABI with generated pages."""
import ctypes as ct
import json
from pathlib import Path
import sys
import tempfile
import zipfile
from PIL import Image, ImageDraw

lib = ct.CDLL(sys.argv[1])
lib.fuki_run.restype = ct.c_void_p
lib.fuki_run.argtypes = [ct.c_char_p]
lib.fuki_free.argtypes = [ct.c_void_p]
lib.fuki_free.restype = None


def call(**req):
    ptr = lib.fuki_run(json.dumps(req).encode())
    assert ptr
    try:
        return json.loads(ct.string_at(ptr))
    finally:
        lib.fuki_free(ptr)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp).resolve()
    env = {"FUKIDASHI_STORAGE_ROOT": str(root), "FUKIDASHI_JOBS_ROOT": str(root/"jobs")}
    events = root/"events.jsonl"
    chapter = root/"chapter"
    chapter.mkdir()
    for n in [10, 2]:
        page = Image.new("RGB", (400+n, 600), "white")
        ImageDraw.Draw(page).text((100,100), "SFX", fill="black")
        page.save(chapter/f"{n}.png")
    assert not call(op="prepare", _env={"PATH":"bad"})["ok"]
    result = call(op="prepare",folder=str(chapter),automatic=False,_events=str(events),_env=env)
    assert result['ok'], result
    job = Path(result['job'])
    assert job.parent == root/'jobs'
    assert any(json.loads(line).get("checkpoint")==str(job) for line in events.read_text().splitlines())
    box = {"id":"a","bbox":{"x1":50,"y1":50,"x2":250,"y2":180},"text":"Test","translation":"Test","kind":"dialogue","font_size":24}
    edit = call(op="render", job=str(job), index=0,bubbles=[box], _env=env)
    assert edit['ok'], edit
    remove = call(op="render", job=str(job),index=0,bubbles=[],removed_bubbles=[{**box,"restore_source":True,"snapshot":box}],_env=env)
    assert remove['ok'], remove
    out = call(op="export",job=str(job),format="both",destination=str(root/"book.cbz"),_env=env)
    assert out['ok'], out
    with zipfile.ZipFile(root/"book.cbz") as comic:
        assert len(comic.namelist())==2
        assert [Image.open(comic.open(f)).width for f in comic.namelist()]==[402,410]
    assert (root/"book.pdf").read_bytes().startswith(b"%PDF-")
    print("Mobile FFI OK: import, natural order, events, render, restore, CBZ and PDF")
