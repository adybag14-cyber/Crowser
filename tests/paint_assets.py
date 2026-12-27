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


    page.write_text("""<!doctype html>
    <style>
      body{margin:0}
      .mask{position:absolute;background:red;width:40px;height:40px;top:0}
      .mask div{background:lime;width:60px;height:40px}
      #a{left:0;clip-path:circle(15px at 50% 50%)}
      #b{left:50px;clip-path:inset(5px 10px round 4px);transform:translateY(10px)}
      #c{left:100px;clip-path:polygon(0 0,100% 0,0 100%)}
      #d{top:60px;clip-path:path('M0 10 H30 V30 H0 Z')}
      img{position:absolute;top:60px;width:40px;height:20px;object-fit:contain;
          object-position:right center;background:blue;left:50px}
      #e{top:60px;left:100px;clip-path:ellipse(10px 15px)}
    </style>
    <div class=mask id=a><div></div></div><div class=mask id=b></div>
    <div class=mask id=c></div><div class=mask id=d></div><img src="tile.png">
    <div class=mask id=e></div>""")
    image=capture(page.as_uri())
    for (x,y), expected in {
        (1,1):(255,255,255),(20,20):(0,255,0),(45,20):(255,255,255),
        (61,12):(255,255,255),(70,41):(255,0,0),(84,35):(255,255,255),
        (103,3):(255,0,0),(134,31):(255,255,255),
        (4,68):(255,255,255),(10,80):(255,0,0),
        (55,63):(0,0,255),(81,65):(12,34,56),(120,68):(255,0,0),(106,80):(255,255,255)
    }.items():
        observed=image.getpixel((x,y))
        assert observed==expected, ((x,y),expected,observed)
    print("Path, circle, ellipse, polygon, inset, translated clipping and object fitting passed")


    page.write_text("""<!doctype html><style>
        body{margin:0} .circle{width:40px;height:40px;background:lime;border-radius:50%}
        main{width:100px;container-type:inline-size}
        main div{width:50cqw;height:30px;background:red}
        @container (min-width:90px){main div{background:lime}}
        .ring{position:absolute;top:0;left:70px;width:30px;height:30px;border:5px solid red;
              background:blue;border-radius:20px}
    </style>
    <div class=circle></div><main><div></div></main><div class=ring></div>""")
    image=capture(page.as_uri())
    for point,expect in {
        (0,0):(255,255,255),(23,12):(0,255,0),(46,54):(0,255,0),
        (56,54):(255,255,255),(72,1):(255,255,255),(90,2):(255,0,0),(90,20):(0,0,255)
    }.items():
        assert image.getpixel(point)==expect, (point,image.getpixel(point),expect)
    print("Rounded backgrounds, borders and size container queries passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}
        #filter{width:40px;height:40px;background:red;filter:invert(100%)}
        #filter div{width:20px;height:40px;background:blue}
        #row{line-height:32px;font-size:20px}
        span{color:transparent;background:#123456;margin-left:14px;padding:0 6px}
        #vertical{width:60px;height:30px;writing-mode:vertical-rl}
        #vertical div{height:30px;width:20px;background:lime}
        #vertical div+div{width:30px;background:blue}
    </style><div id=filter><div></div></div>
    <div id=row><span>test</span></div>
    <div id=vertical><div></div><div></div></div>""")
    image=capture(page.as_uri())
    for point,expect in {
        (5,10):(255,255,0),(31,9):(0,255,255),(42,10):(255,255,255),
        (5,56):(255,255,255),(15,56):(18,52,86),(32,56):(18,52,86),
        (4,84):(255,255,255),(20,84):(0,0,255),(54,84):(0,255,0)
    }.items():
        assert image.getpixel(point)==expect, (point,image.getpixel(point),expect)
    print("CSS filter composition, inline backgrounds and vertical flow passed")

    # A reflected tile at exact device-pixel scale must preserve its texels.
    page.write_text("""<!doctype html><style>body{margin:0}svg{width:40px;height:40px}</style>
    <svg><defs><pattern id='bands' patternUnits='userSpaceOnUse' width='10' height='10'>
      <rect width='5' height='10' fill='red'/><rect x='5' width='5' height='10' fill='blue'/>
    </pattern></defs><rect width='20' height='20' fill='url(#bands)' transform='matrix(-2 0 0 -2 40 40)'/></svg>""")
    image=capture(page.as_uri())
    for x in range(40):
        expected=(0,0,255) if (x//10)%2==0 else (255,0,0)
        assert image.getpixel((x,8))==expected,(x,image.getpixel((x,8)))
    print("Pixel-aligned SVG tiles passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}
        div{position:absolute;top:0;width:40px;height:40px;background:red}
        #a{mask-image:linear-gradient(to right,black 50%,transparent 50%)}
        #b{left:45px;mask-image:linear-gradient(to bottom,white 50%,black 50%);mask-mode:luminance}
        #c{left:90px;clip:rect(10px,35px,30px,5px)}
        #d{top:50px;width:100px;height:20px;background:blue;
           background-image:linear-gradient(lime,lime);background-repeat:space no-repeat;
           background-size:30px 20px}
        #e{top:80px;height:32px;mask-image:linear-gradient(to right,black 50%,transparent 50%),
           linear-gradient(to bottom,black 50%,transparent 50%);mask-composite:intersect}
    </style><div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div>""")
    image=capture(page.as_uri())
    red,white,blue,lime=(255,0,0),(255,255,255),(0,0,255),(0,255,0)
    for point,expect in {
        (3,15):red,(35,15):white,(56,6):red,(56,29):white,
        (95,5):white,(100,15):red,(128,14):white,
        (5,61):lime,(33,61):blue,(36,61):lime,(66,61):blue,(95,61):lime,
        (6,86):red,(25,86):white,(6,105):white
    }.items():
        assert image.getpixel(point)==expect, (point,image.getpixel(point),expect)
    print("Alpha and luminance masks, mask intersection, clip and separated repeats passed")

    page.write_text("""<!doctype html><style>body{margin:0}</style><svg width="60" height="60">
        <defs><clipPath id="limit"><rect width="40" height="40"/></clipPath>
        <clipPath id="union"><rect x="4" y="4" width="30" height="30"/>
          <rect x="15" y="15" width="42" height="42" clip-path="url(#limit)"/>
        </clipPath></defs>
        <rect width="60" height="60" fill="lime" clip-path="url(#union)"/></svg>""")
    image=capture(page.as_uri())
    for point,expect in {(9,9):lime,(20,20):lime,(37,37):lime,(8,37):white,(45,45):white}.items():
        assert image.getpixel(point)==expect,(point,image.getpixel(point),expect)
    print("Nested SVG clip union and intersection passed")

    for source in ("css","script"):
        animation = ("animation: grow 1s both linear paused" if source=="css" else "")
        handle=("box.getAnimations()[0]" if source=="css" else
            "box.animate({width:['20px','100px'],backgroundColor:['red','blue']},{duration:1000,fill:'both'})")
        page.write_text(f"""<!doctype html><style>
          body{{margin:0}}
          @keyframes grow{{from{{width:20px;background:red}}to{{width:100px;background:blue}}}}
          div{{height:30px;{animation}}}
        </style><div></div><script>
          const box=document.querySelector('div'),anim={handle};
          anim.pause();anim.currentTime=500;
        </script>""")
        image=capture(page.as_uri())
        for point,expect in {(5,5):(128,0,128),(59,12):(128,0,128),(60,12):white}.items():
            assert image.getpixel(point)==expect, (source,point,image.getpixel(point),expect)
    print("Captured CSS and script-created animation midpoints passed")

    # An imported stylesheet has its own encoding and base URL.
    css_dir=folder/"styles"
    css_dir.mkdir()
    (css_dir/"sub").mkdir()
    (css_dir/"start.css").write_text('@import "sub/leaf.css";',encoding="ascii")
    (css_dir/"sub"/"leaf.css").write_bytes(
        b'@charset "windows-1252"; .caf\xe9{background-image:url("pattern.png")}')
    Image.new("RGB",(5,5),(17,43,79)).save(css_dir/"sub"/"pattern.png")
    page.write_text("""<!doctype html><meta charset="utf-8">
      <link rel="stylesheet" href="styles/start.css">
      <div class="café" style="width:60px;height:30px"></div>""",encoding="utf8")
    image=capture(page.as_uri())
    assert image.getpixel((18,18))==(17,43,79),image.getpixel((18,18))
    print("External sheet encoding and nested import URL resolution passed")

    # One source can be reused in two differently sized viewports. A
    # percentage resolves against each viewport, fixed coordinates do not.
    (folder/"sizing.svg").write_text("""<svg xmlns="http://www.w3.org/2000/svg" width="8" height="32">
       <rect width="100%" height="50%" fill="lime"/>
       <rect y="50%" width="100%" height="50%" fill="aqua"/>
       <rect x="2" y="1" width="3" height="3" fill="red"/>
       </svg>""",encoding="ascii")
    (folder/"ratio.svg").write_text("""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 1">
       <rect width="2" height="1" fill="blue"/></svg>""",encoding="ascii")
    page.write_text("""<!doctype html><style>
      body{margin:0}div{position:absolute;width:40px;height:80px;
      background:url(sizing.svg) 0 0/16px auto no-repeat}
      #b{left:40px;background-size:32px 24px}
      #c{left:80px;background:url(ratio.svg) 0 0/contain no-repeat}
      </style><div></div><div id=b></div><div id=c></div>""")
    image=capture(page.as_uri())
    for point,expected in {
        (2,1):(255,0,0), (6,2):(0,255,0), (15,31):(0,255,0),
        (15,32):(0,255,255), (15,63):(0,255,255), (15,64):white, (16,8):white,
        (44,3):(255,0,0), (45,2):(0,255,0), (71,11):(0,255,0), (40,12):(0,255,255),
        (71,24):white, (119,19):(0,0,255), (119,20):white,
    }.items():
        assert image.getpixel(point)==expected, (point,image.getpixel(point),expected)
    print("SVG intrinsic ratios, per-layer viewports and exact tile boundaries passed")

    # The float reserves its full rectangle for clearance. Only inline
    # content can overlap the inset area.
    page.write_text("""<!doctype html><style>
      body{margin:0;line-height:0}
      main{width:140px}
      div{width:100px;height:60px;background:orange;float:left;
          shape-outside:inset(20px 50px 10px 0);shape-margin:5px}
      span{display:inline-block;width:10px;height:10px;background:blue}
      footer{height:10px;background:lime;clear:both}
      </style><main><div></div><span></span><br><span></span><br><span></span><footer></footer></main>""")
    image=capture(page.as_uri())
    for point,expected in {
        (3,3):(0,0,255),(54,18):(255,165,0),(56,18):(0,0,255),
        (56,25):(0,0,255),(88,25):(255,165,0),(15,63):(0,255,0),
    }.items():
        assert image.getpixel(point)==expected, (point,image.getpixel(point),expected)
    print("CSS shape margin, line wrapping and float clearance passed")

    page.write_text("""<!doctype html><style>
      body{margin:0}main{width:110px;height:80px;overflow:hidden}
      section{height:200px;background:lime}header{height:20px;position:sticky;top:5px;background:blue}
      div{height:40px;background:red}
      </style><main><section><div></div><header></header></section></main>
      <script>document.querySelector('main').scrollTop=60</script>""")
    image=capture(page.as_uri())
    for point,expected in {
        (6,2):(0,255,0),(6,6):(0,0,255),(6,24):(0,0,255),
        (6,25):(0,255,0),(6,79):(0,255,0),(6,80):white,
    }.items():
        assert image.getpixel(point)==expected, (point,image.getpixel(point),expected)
    print("Scroll offsets, sticky constraints and overflow clipping passed")

    Image.new("RGB",(24,12),(55,71,95)).save(folder/"dense.png")
    page.write_text("""<!doctype html><style>body{margin:0}img{display:block}</style>
        <picture><source media="(min-width: 100px)" srcset="dense.png 2x">
        <img src="tile.png"></picture>""")
    image=capture(page.as_uri())
    for point,expected in {(0,0):(55,71,95),(11,5):(55,71,95),(12,5):white,(11,6):white}.items():
        assert image.getpixel(point)==expected, (point,image.getpixel(point),expected)
    print("Picture media selection, source density and intrinsic layout passed")

    page.write_text("""<!doctype html><style>
      body{margin:0} main{position:relative;width:120px;height:60px;overflow:hidden}
      #under{position:absolute;width:30px;height:30px;background:red}
      td{padding:0;position:sticky;top:0;background:green;width:30px;height:30px}
      table{border-spacing:0}
      .blend{position:absolute;top:40px;width:30px;height:20px;background:cyan}
      .blend b{display:block;background:yellow;mix-blend-mode:multiply;width:100%;height:100%}
      #isolated{left:40px}#isolated div{isolation:isolate;height:100%}
      </style>
      <main><div id=under></div><table><tr><td></td></tr></table>
      <div class=blend><b></b></div>
      <div class=blend id=isolated><div><b></b></div></div></main>""")
    image=capture(page.as_uri())
    for point,expected in {(10,10):(0,128,0),(10,50):(0,255,0),(50,50):(255,255,0)}.items():
        assert image.getpixel(point)==expected, (point,image.getpixel(point),expected)
    print("Positioned table paint order, multiply blending and isolated groups passed")

    page.write_text("""<!doctype html>
      <style>body{margin:0}@media all{div{background:red;width:60px;height:30px}}</style>
      <div></div><script>
      document.styleSheets[0].cssRules[1].cssRules[0].style.backgroundColor='lime';
      const extra=new CSSStyleSheet();extra.replaceSync('div{width:30px}');
      document.adoptedStyleSheets=[extra];
      </script>""")
    image=capture(page.as_uri())
    for point,expected in {(0,0):(0,255,0),(29,29):(0,255,0),(30,5):white}.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Live rule declarations and adopted stylesheet pixels passed")

    page.write_text("""<!doctype html><style>body{margin:0}main::part(chip){background:blue}</style>
      <main></main><script>
      const root=document.querySelector("main").attachShadow({mode:"open"});
      root.innerHTML='<style>div{width:20px;height:18px;background:red}</style><div part="chip"></div>';
      </script>""")
    image=capture(page.as_uri())
    for point,expected in {(1,1):(0,0,255),(19,17):(0,0,255),(20,5):white,(2,18):white}.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Scoped shadow styles and part rule pixels passed")

    (folder/"fit.svg").write_text("""<svg xmlns="http://www.w3.org/2000/svg"
       width="4" height="2" viewBox="0 0 4 2" preserveAspectRatio="none">
       <rect width="2" height="2" fill="blue"/>
       <rect x="2" width="2" height="2" fill="lime"/></svg>""")
    page.write_text("""<!doctype html><style>body{margin:0}
       img,object,embed{position:absolute;width:40px;height:40px;top:0}
       img{object-fit:contain;object-position:right bottom}
       object{left:50px;object-fit:cover;object-position:center}
       embed{left:100px;object-fit:fill}
       </style><img src="fit.svg"><object data="fit.svg"></object><embed src="fit.svg">""")
    image=capture(page.as_uri())
    blue,lime=(0,0,255),(0,255,0)
    for point,expected in {
        (2,19):white,(2,20):blue,(19,22):blue,(20,22):lime,(39,39):lime,
        (49,10):white,(50,10):blue,(69,10):blue,(70,10):lime,(89,10):lime,(90,10):white,
        (100,8):blue,(119,8):blue,(120,8):lime,(139,39):lime,
    }.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Contain, cover and fill preserve SVG edges at the final object size")

    page.write_text("""<!doctype html><style>
       body{margin:0}table{border-collapse:collapse;border:2px solid red}
       td{width:32px;height:18px;padding:0;border:4px solid blue;background:lime}
       tr+tr td{border-top:6px solid green}
       col{border-left:8px solid black}
       tr:first-child td:first-child{border-right-style:hidden}
       tr:last-child td:last-child{border-bottom-style:hidden}
       </style><table><col><col><tr><td></td><td></td></tr><tr><td></td><td></td></tr></table>""")
    image=capture(page.as_uri())
    for point,expected in {
        (2,10):(0,0,0), (7,10):(0,0,0), (8,10):lime,
        (20,0):blue, (20,22):(0,128,0), (20,27):(0,128,0), (20,28):lime,
        (41,10):lime, (41,35):(0,0,0), (12,48):blue, (56,48):white,
    }.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Collapsed grid edges, hidden sides and column conflict priority passed")

    # A marker can include affixes. Generated counter text uses just the
    # number, including when a different style supplies the fallback.
    base="""<!doctype html><meta charset=utf-8><style>
      body{margin:0;font:14px/16px monospace}
      @counter-style bits {system:numeric;symbols:'A' 'B';prefix:'[';suffix:']';pad:5 'x'}
      @counter-style signed {system:extends bits;negative:'(' ')'}
      @counter-style small {system:fixed 2;symbols:'two' 'three';fallback:upper-roman}
      @counter-style a {system:fixed;symbols:'a';fallback:b}
      @counter-style b {system:fixed;symbols:'b';fallback:a}
      div::before{content:counter(n,bits)}
      div{counter-reset:n 5}
      .s{counter-reset:n -5}.s::before{content:counter(n,signed)}
      .f::before{content:counter(n,small)}.cycle::before{content:counter(n,a)}
      .binary::before{content:counter(n,binary)}
      ol{list-style:inside bits;margin:0;padding:0}
    </style>"""
    page.write_text(base+"""<div></div><div class=s></div><div class=f></div>
      <div class=cycle></div><div class=binary></div><ol start=5><li>ok</li></ol>""",encoding="utf8")
    counters=capture(page.as_uri())
    page.write_text(base+"xxBAB<br>(BAB)<br>V<br>5<br>101<br>[xxBAB]ok",encoding="utf8")
    reference=capture(page.as_uri())
    assert counters.tobytes()==reference.tobytes(), "Counter or marker representation"
    print("Counter affixes, negative padding, fallback cycles and binary digits passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}main{columns:2;column-gap:10px;height:50px;width:110px;
                           column-fill:auto;column-rule:2px solid blue}
        i,b{display:block;height:75px;background:lime}b{background:black;height:50px}
        </style><main><i></i><b></b></main>""")
    image=capture(page.as_uri())
    for point,expected in {
        (0,0):lime,(49,49):lime,(50,5):white,(54,10):blue,(55,48):blue,(56,5):white,
        (60,0):lime,(109,24):lime,(74,25):(0,0,0),(75,49):(0,0,0),
        (120,24):(0,0,0),(139,25):white,(45,51):white,
    }.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Multicolumn gaps, rules, clipped continuations and overflow columns passed")

    for layout in ("grid", "flex"):
        page.write_text("""<!doctype html><style>
          body{margin:0}main{width:110px;height:90px;gap:10px;
          grid-template:40px 40px / 50px 50px;flex-wrap:wrap;
          column-rule:4px solid blue;row-rule:6px solid lime}
          i{width:50px;height:40px;background:black}
          </style><main style="display:""" + layout + """"><i></i><i></i><i></i><i></i></main>""")
        image=capture(page.as_uri())
        for point,expected in {
            (0,0):(0,0,0),(52,5):white,(53,5):blue,(56,70):blue,(57,70):white,
            (5,41):white,(5,42):lime,(105,47):lime,(105,48):white,(55,45):lime,
        }.items():
            assert image.getpixel(point)==expected,(layout,point,image.getpixel(point),expected)
    page.write_text("""<!doctype html><style>
      body{margin:0}main{display:grid;grid-template:40px 40px / 50px 50px;gap:10px;
      column-rule:4px solid blue;column-rule-inset-cap:5px 7px}
      i{grid-column:span 2}
      </style><main><i></i><b></b><b></b></main>""")
    image=capture(page.as_uri())
    for point,expected in {(55,10):white,(55,51):blue,(55,82):blue,(55,83):white}.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Grid and flex decorations, overlap, spans and cap insets passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}
        main{display:grid;width:110px;grid-template-columns:repeat(6,10px);height:40px;
             grid-template-rows:40px;gap:10px;
             column-rule:4px solid red,repeat(auto,4px solid blue,4px solid lime),4px solid black}
        section{display:grid;width:140px;grid-template-columns:repeat(auto-fit,20px);height:40px;
                gap:10px;column-rule:4px solid blue}
        footer{display:grid;width:110px;grid-template-columns:repeat(6,10px);height:40px;
               grid-template-rows:40px;gap:10px;column-rule-style:solid;column-rule-width:4px;
               column-rule-color:repeat(100000000, blue, lime)}
        </style><main></main><section><i></i><i></i></section><footer></footer>""")
    image=capture(page.as_uri())
    for point,expected in {
        (15,15):(255,0,0),(35,15):blue,(55,15):lime,(75,15):blue,(95,15):(0,0,0),
        (25,50):blue,(50,50):white,(55,50):white,(85,50):white,
        (15,100):blue,(35,100):lime,(55,100):blue,(75,100):lime,
    }.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Finite and automatic rule patterns and collapsed grid tracks passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}main{width:120px;height:60px;transform-origin:0 0;
          transform:perspective(100px) rotateY(60deg);background:lime}
        section{width:60px;height:40px;transform:rotateY(180deg);
          background:red;backface-visibility:hidden}
        </style><main></main><section></section>""")
    image=capture(page.as_uri())
    for point,expected in {(4,10):lime,(23,17):lime,(6,45):lime,
                           (24,52):white,(48,18):white,(38,85):white}.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Perspective projection and hidden backface pixels passed")

    page.write_text("""<!doctype html><style>
        body{margin:0}main{position:fixed;inset:0;z-index:100;background:red}
        dialog{border:0;padding:0;margin:auto;background:lime}
        article{width:40px;height:40px}
        dialog::backdrop{background:var(--shade,blue)}
        #second::backdrop{inset:30px;background:black}
        #second{width:20px;height:20px;background:white}
        </style><main></main><dialog id=first><article></article></dialog>
        <dialog id=second></dialog><script>first.showModal();second.showModal()</script>""")
    image=capture(page.as_uri())
    for point,expected in {(5,5):blue,(35,35):(0,0,0),(64,45):(0,0,0),
                           (80,60):white,(110,98):blue}.items():
        assert image.getpixel(point)==expected,(point,image.getpixel(point),expected)
    print("Viewport backdrop boxes paint below their own modal in opening order")

# A view transition paints the old image until the update has finished,
# blends it over time and leaves the rest of the viewport alone.
html = """<!doctype html><style>html{background:white}body{margin:0}
#target{background:red;width:40px;height:60px}</style>
<body><div id="target"></div>
<script>target.startViewTransition(()=>{target.style.background="blue"})</script>"""
for when in [0,125,300]:
    data = subprocess.check_output([binary,"screenshot","--html",html,"--viewport","80x60",
              "--wait-until","load","--advance-ms",str(when),"--animations","run"],timeout=12)
    im = Image.open(BytesIO(data)).convert("RGB")
    expected = {0:(255,0,0),125:(128,0,128),300:(0,0,255)}[when]
    actual = im.getpixel((12,20))
    assert all(abs(a-b) <= 1 for a,b in zip(actual,expected)), (when,actual)
    assert im.getpixel((60,20)) == (255,255,255), when
print("Scoped view transition paints old, blended and new content")

# A registry created by script must also reach the separate capture stylist.
registered = """<!doctype html><style>body {background-color:var(--shade)}</style>
<script>CSS.registerProperty({name:"--shade",syntax:"<color>",inherits:false,initialValue:"rgb(25, 90, 150)"})</script><body>"""
data = subprocess.check_output([binary,"screenshot","--html",registered,"--viewport","80x60"],timeout=16)
color = Image.open(BytesIO(data)).convert("RGB").getpixel((45,30))
assert color == (25,90,150), color
print("Registered custom color reaches the viewport")

scroll_box = """<!doctype html><style>
body{margin:0}
#port{container-type:scroll-state;width:60px;height:30px;overflow:scroll}
#t{height:300px;background:red}
@container scroll-state(scrollable: block-end){#t{background:green}}
</style><body><div id="port"><div id="t"></div></div>"""
data = subprocess.check_output([binary,"screenshot","--html",scroll_box,"--viewport","80x60"],timeout=15)
assert Image.open(BytesIO(data)).convert("RGB").getpixel((5,5))==(0,128,0)
print("Scroll container state reaches capture")
