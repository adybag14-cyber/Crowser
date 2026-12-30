"""Build a tested single-platform distribution from a locked Cargo release."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import sys
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf8", timeout=180)


def notices(dest, metadata):
    """Retain packaged dependency notices without leaking Cargo home paths."""
    names = {"license", "licence", "copying", "notice", "copyright", "unlicense",
             "third-party-notices", "third_party_licenses"}
    catalogue = []
    for package in sorted(metadata["packages"], key=lambda v:(v["name"], v["version"])):
        if package["name"] == "crowser":
            continue
        src = Path(package["manifest_path"]).parent
        label = package["name"] + "-" + package["version"]
        text = []
        for path in sorted(src.iterdir()):
            base = path.name.lower().split(".")[0]
            if not any(base == n or base.startswith(n + "-") for n in names):
                continue
            if path.is_file() and path.stat().st_size < 2048 * 1024:
                text.append(path.read_text(encoding="utf8", errors="replace"))
        url = "https://crates.io/crates/" + package["name"] + "/" + package["version"]
        entry = [label, package.get("license") or package.get("license_file") or "", url, *text]
        catalogue.append("\n".join(entry))
    (dest/"THIRD-PARTY.txt").write_text("\n\n".join(catalogue),encoding="utf8")


def since_preview(version, number):
    """Keep the checks introduced by each preview for later releases."""
    core, _, suffix = version.partition("-")
    release = tuple(map(int, core.split(".")))
    if release != (0, 3, 0):
        return release > (0, 3, 0)
    if suffix.startswith("dev."):
        return int(suffix[4:]) >= number
    return suffix != "dev"


def check_font_set(exe):
    """The packaged program must update layout when a loaded face leaves the set."""
    import base64
    encoded = base64.b64encode((ROOT/"tests"/"glyph-axis.ttf").read_bytes()).decode("ascii")
    script = """(async()=>{
      const row = document.createElement('div');
      row.style.cssText='position:absolute;display:block;font:100px/1 CrowserReleaseFixture';
      row.textContent='A';
      document.body.appendChild(row);
      const measure=()=>Math.round(row.getBoundingClientRect().width);
      const original=measure();
      const face=new FontFace('CrowserReleaseFixture','url(data:font/ttf;base64,DATA)');
      await face.load();
      document.fonts.add(face);
      const loaded=measure();
      if (!document.fonts.delete(face)) throw Error('Deletion failed');
      const after=measure();
      document.fonts.add(face);
      const again=measure();
      document.fonts.clear();
      return [original,loaded,after,again,measure()];
    })()""".replace("DATA",encoded)
    widths = json.loads(run(str(exe),"eval","--html","<!doctype html><body>","--script",script))
    assert widths[0] != 100 and widths == [widths[0],100,widths[0],100,widths[0]], widths
    print("Loaded, removed, re-added and cleared the document font", widths, flush=True)


def check_han(exe):
    """Exercise native macOS font discovery with the actual distributed binary."""
    style = '<!doctype html><html lang="zh"><meta charset="utf-8"><style>body{margin:0;font:48px/72px serif}</style><body>'
    groups = []
    for options in [[],["--block","font"]]:
        images = []
        for char in ["", "\u0378", "中", "文"]:
            data = subprocess.check_output([str(exe),"screenshot","--html",style+char,
                                            "--viewport","120x88",*options], timeout=45)
            assert data.startswith(b"\x89PNG\r\n\x1a\n")
            images.append(data)
        assert images[2] != images[3] and all(b not in images[:2] for b in images[2:]), options
        groups.append(images[2:])
    assert groups[0] == groups[1]
    print("Native Han screenshot checks passed, including blocked web fonts", flush=True)


def test(exe, version):
    assert run(str(exe),"version").strip() == "crowser " + version
    if tuple(map(int,version.partition("-")[0].split("."))) >= (0,3,2):
        check_font_set(exe)
        if sys.platform == "darwin":
            check_han(exe)
    if tuple(map(int, version.partition('-')[0].split('.'))) >= (0, 3, 1):
        large = "Promise.resolve(Array.from({length:3000},(_,i)=>[i,'row '+i]))"
        rows = json.loads(run(str(exe),"eval","--html","<body>","--script",large))
        assert rows == [[i, "row " + str(i)] for i in range(3000)]
    if tuple(map(int, version.partition('-')[0].split('.'))) >= (0, 3, 1) and '-' not in version:
        dom = "<!doctype html><style>.x{}</style><body><slot></slot>"
        script = """(() => {
          const svg = document.createElementNS('http://www.w3.org/2000/svg','slot');
          document.body.appendChild(svg);
          const styles = [document.body.style, document.styleSheets[0].cssRules[0].style];
          const urls = styles.map(s => {
            s.backgroundImage = 'url(before)';
            s.backgroundImage = 'url(after)';
            return s.backgroundImage;
          });
          return [...urls, getComputedStyle(document.querySelector('slot')).display,
                  getComputedStyle(svg).display];
        })()"""
        expected = ['url("after")', 'url("after")', 'contents', 'inline']
        assert json.loads(run(str(exe),"eval","--html",dom,"--script",script)) == expected
    assert run(str(exe),"markdown","--html","<h1>Mint</h1>").strip() == "# Mint"
    doc = "<h1>Early</h1><script>document.querySelector('h1').textContent='Late'</script>"
    result = json.loads(run(str(exe),"render","--outputs","text,data","--html",doc,
                            "--script","document.querySelector('h1').textContent"))
    assert result == {"text":"Late","data":"Late"}, result
    script = """(() => {
        const e=document.querySelector('h1');
        e.attributeStyleMap.set('width', CSS.px(18));
        const m=new DOMMatrix().translate(2,3).scale(4);
        const p=m.transformPoint({x:2,y:7});
        return [e.style.width, p.x, p.y, new Image(12).width, structuredClone({a:3}).a];
    })()"""
    assert json.loads(run(str(exe),"eval","--html",doc,"--script",script)) == ["18px",10,31,12,3]
    loop = "Array.from({length:3},(_,i)=>[new Image(i+2).width,CSS.px(i).value])"
    assert json.loads(run(str(exe),"eval","--html",doc,"--script",loop)) == [[2,0],[3,1],[4,2]]
    live = """<!doctype html><style>@media all {p{width:8px}}</style><p>preview</p>
      <script>window.results=[];function note(v){results.push(v)}</script>
      <iframe srcdoc="&lt;script>parent.note('ready')&lt;/script>"></iframe>"""
    probe = """(() => {
      const el=document.querySelector("p");
      document.styleSheets[0].cssRules[0].cssRules[0].style.width="21px";
      const c = new MessageChannel();
      const copied = structuredClone({p:c.port1},{transfer:[c.port1]});
      const xml = new Document().createCDATASection("ok");
      return [results.join(","), el.offsetWidth, copied.p instanceof MessagePort, xml.nodeType];
    })()"""
    assert json.loads(run(str(exe),"eval","https://example.test/","--html",live,"--script",probe)) == [
        "ready",21,True,4]
    if since_preview(version, 26):
        columns = """<!doctype html><style>
          main{width:110px;height:50px;columns:2;column-gap:10px;column-fill:auto}
          section{height:125px}
          </style><main><section></section></main><video></video>"""
        validate = """(() => {
          const media=document.querySelector("video");
          const track=media.addTextTrack("captions"),cue=new VTTCue(0,5,"<i>Check</i>");
          track.addCue(cue);
          const section=document.querySelector("section");
          const rects=Array.from(section.getClientRects(),r=>[r.width,r.height]);
          let text="x".repeat(512);
          const original=text;
          for(let i=0;i<2400;i++)text+="ab";
          return [track.cues[0]===cue,cue.getCueAsHTML().textContent,rects,text.length,original.length];
        })()"""
        assert json.loads(run(str(exe),"eval","--html",columns,"--script",validate)) == [
            True,"Check",[[50,50],[50,50],[50,25]],5312,512]
    if since_preview(version, 33):
        run(sys.executable, str(ROOT/"tests"/"frame_policy.py"), str(Path(exe).resolve()))
        grid = """<!doctype html><style>
            main{display:grid;width:270px;grid-template-columns:1fr 2fr}
            section{height:60px;width:100px;overflow:auto;scroll-snap-type:y mandatory}
            article{height:60px;scroll-snap-align:start}
            </style><main id="grid"></main>
            <section id="port"><article></article><article></article></section>"""
        scroll = "port.scrollBy(0,3);[port.scrollTop,getComputedStyle(grid).gridTemplateColumns]"
        assert json.loads(run(str(exe),"eval","--html",grid,"--script",scroll)) == [60,"90px 180px"]
    if since_preview(version, 40):
        root = """<!doctype html><main><template shadowrootmode="open" shadowrootcustomelementregistry>
                 <x-local></x-local></template></main>"""
        check = """const reg=new CustomElementRegistry();
            reg.define("x-local",class extends HTMLElement{});
            const host=document.querySelector("main"), sr=host.shadowRoot;
            reg.initialize(sr);
            host.style.rule='4px solid green';
            host.style.width='90px';host.style.aspectRatio='3/1';host.style.minHeight='0';
            [sr.querySelector('x-local') instanceof reg.get('x-local'),
             getComputedStyle(host).rowRuleWidth,host.offsetHeight,document.queryCommandSupported("bold")]"""
        assert json.loads(run(str(exe),"eval","--html",root,"--script",check)) == [True,"4px",30,True]
    if tuple(map(int, version.partition('-')[0].split('.'))) >= (0, 3, 0) and '-' not in version:
        content = """<!doctype html><style>
            main{position:relative;width:200px}
            header{width:30px;height:10px;anchor-name:--mark}
            aside{width:20px;position:absolute;left:calc(anchor(--mark right) + 8px)}
            </style><main><header></header><aside></aside></main>
            <input type=checkbox id=box>"""
        script = """(() => {
            const box = document.getElementById("box");
            box.indeterminate = true;
            const image = new ImageData(1,1);
            const copy = structuredClone([image, image.data]);
            return [document.querySelector("aside").offsetLeft,
                    box.cloneNode().indeterminate,copy[0].data===copy[1]];
        })()"""
        assert json.loads(run(str(exe),"eval","--html",content,"--script",script)) == [38, True, True]
    png = subprocess.check_output([str(exe),"screenshot","--html",doc,
                                   "--viewport","320x200"],timeout=60)
    assert png[:8] == b"\x89PNG\r\n\x1a\n"
    print(f"Native smoke passed on {platform.system()} {platform.machine()}",flush=True)


def main():
    global ROOT
    arg = argparse.ArgumentParser()
    arg.add_argument("platform")
    arg.add_argument("target")
    arg.add_argument("--source",type=Path,help="Use a separately checked-out build tree")
    arg.add_argument("--cross-apple-silicon",action="store_true",
                     help="Inspect an Apple silicon Mach-O cross-built on Intel macOS")
    args = arg.parse_args()
    if not __debug__:
        raise RuntimeError("enable assertions")
    if args.source:
        ROOT=args.source.resolve(strict=True)
    triple = args.target
    if args.cross_apple_silicon and (args.platform!="macos-arm64" or triple!="aarch64-apple-darwin"
            or platform.system()!="Darwin" or platform.machine()!="x86_64"):
        arg.error("--cross-apple-silicon requires an ARM64 target and Intel macOS host")
    windows = args.platform.startswith("windows")
    android = args.platform.startswith("android")
    metadata = json.loads(run("cargo","metadata","--format-version","1","--locked",
                              "--filter-platform",triple))
    crate = next(p for p in metadata["packages"] if p["name"] == "crowser")
    version = crate["version"]
    exe = Path(metadata["target_directory"])/triple/"release"/("crowser.exe" if windows else "crowser")
    dest = ROOT/"dist"
    dest.mkdir(exist_ok=True)
    name = f"crowser-{version}-{args.platform}"
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)/name
        folder.mkdir()
        shutil.copy2(exe,folder/exe.name)
        for file in ["LICENSE","NOTICE.md","README.md","COVERAGE.md"]:
            shutil.copyfile(ROOT/file,folder/file)
        shutil.copytree(ROOT/"licenses",folder/"licenses")
        shutil.copytree(ROOT/"examples",folder/"examples")
        notices(folder,metadata)
        info={"platform":args.platform, "target":triple, "version":version,
              "source":run("git","rev-parse","HEAD").strip(), "rustc":run("rustc","-Vv"),
              "rustflags":os.environ.get("RUSTFLAGS",""),
              "binary_sha256":hashlib.sha256(exe.read_bytes()).hexdigest()}
        assert "target-cpu=native" not in info["rustflags"] and info["rustflags"]
        if android:
            header=run("readelf","-h",str(exe))
            interpreter=run("readelf","-l",str(exe))
            assert "ELF64" in header and "/system/bin/linker64" in interpreter
            assert ("AArch64" if "arm64" in args.platform else "X86-64") in header
            info.update(validation="Android NDK cross-build and ELF inspection",android_min_api=int(os.environ["ANDROID_MIN_API"]))
        elif args.cross_apple_silicon:
            assert "host: x86_64-apple-darwin" in info["rustc"]
            arm=folder/exe.name
            assert run("lipo","-archs",str(arm)).strip()=="arm64"
            header=run("otool","-hv",str(arm))
            assert "ARM64" in header and "EXECUTE" in header
            linked=run("otool","-L",str(arm))
            assert "libSystem.B.dylib" in linked
            run("codesign","--verify",str(arm))
            info.update(validation="Intel macOS cross-build, ARM64 Mach-O and linker signature inspection",
                        host="x86_64-apple-darwin")
        else:
            assert "host: "+triple.split("-")[0]+"-" in info["rustc"]
            if "musl" in triple:
                assert "INTERP" not in run("readelf","-l",str(exe))
            test(folder/exe.name,version)
            info["validation"]="Native CLI, JavaScript DOM and PNG smoke"
        (folder/"BUILD.json").write_text(json.dumps(info,indent=2)+"\n",encoding="utf8")
        if windows:
            out=dest/(name+".zip")
            with zipfile.ZipFile(out,"w",zipfile.ZIP_DEFLATED,compresslevel=9) as zf:
                for path in sorted(folder.rglob("*")):
                    if path.is_file():
                        zf.write(path,path.relative_to(tmp))
        else:
            out=dest/(name+".tar.gz")
            with tarfile.open(out,"w:gz") as tf:
                tf.add(folder,arcname=name)
    digest=hashlib.sha256(out.read_bytes()).hexdigest()
    (dest/(out.name+".sha256")).write_text(digest+"  "+out.name+"\n",encoding="ascii")
    print(digest, out.name)


if __name__=="__main__":
    main()
