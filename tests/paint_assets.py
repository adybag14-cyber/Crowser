"""Pixel-level checks for SVG, background layers, opacity and CSS transforms."""
from io import BytesIO
from pathlib import Path
import subprocess
import sys
import tempfile
from PIL import Image

binary=Path(sys.argv[1]).resolve()


def capture(url):
    result=subprocess.run([binary,"screenshot",url,"--viewport","160x120"],
                          capture_output=True,timeout=12)
    if result.returncode != 0:
        raise RuntimeError(result.stderr[:600])
    return Image.open(BytesIO(result.stdout)).convert("RGB")


with tempfile.TemporaryDirectory() as root:
    folder=Path(root)
    page=folder/"index.html"
    Image.new("RGB",(4,4),(12,34,56)).save(folder/"tile.png")
    page.write_text("""<!doctype html><meta charset="utf-8">
    <style>
       body{margin:0}
       .box{width:40px;height:30px;background:white url('tile.png') no-repeat center/8px 10px}
       .ramp{width:80px;height:20px;background:linear-gradient(to right,red,blue)}
       .stack{position:absolute;left:80px;top:50px;width:40px;height:40px;background:red;opacity:.5}
       .stack b{display:block;width:20px;height:20px;background:blue}
       .bottom{position:absolute;top:5px;left:100px;background:red;z-index:1;width:20px;height:20px}
       .top{position:absolute;top:5px;left:90px;transform:translateX(10px);background:lime;z-index:2;width:20px;height:20px}
    </style>
    <div class="box"></div><div class="ramp"></div>
    <div class="stack"><b></b></div>
    <div class="top"></div><div class="bottom"></div>
    <svg width="60" height="50" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 50">
      <rect width="60" height="50" fill="green"/><circle cx="20" cy="20" r="12" fill="red"/>
    </svg>""")
    image=capture(page.as_uri())
    for (x,y), expected in {
        (0,0):(255,255,255), (20,15):(12,34,56), (25,15):(255,255,255),
        (109,12):(0,255,0), (91,12):(255,255,255),
        (85,55):(127,127,255), (109,80):(255,127,127),
        (20,70):(255,0,0), (5,80):(0,128,0)
    }.items():
        observed=image.getpixel((x,y))
        assert max(abs(a-b) for a,b in zip(expected,observed))<=1, ((x,y),expected,observed)
    left=image.getpixel((1,40))
    right=image.getpixel((78,40))
    assert left[0]>240 and left[2]<15 and right[0]<15 and right[2]>240, (left,right)
    print("Background positioning, gradient, stacking, opacity, translation and SVG pixels passed")
