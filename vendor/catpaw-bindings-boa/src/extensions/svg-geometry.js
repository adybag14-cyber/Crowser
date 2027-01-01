((api,parse,snapshot) => {
  "use strict";
  function requireType(el,C) {
    if (!(el instanceof C)) throw new TypeError("Illegal invocation");
  }
  function finite(v) {
    const n = Math.fround(+v);
    if (!Number.isFinite(n)) throw new TypeError("Expected a finite float");
    return n;
  }
  function members(C,obj) {
    Object.defineProperties(C.prototype,Object.getOwnPropertyDescriptors(obj));
  }
  function point(x,y) {
    const p = api.createSVGPoint();
    p.x = x;
    p.y = y;
    return p;
  }
  // Express basic shapes in local user units. Both hit testing and
  // distance queries use the same path, including implicit close segments.
  function path(el) {
    requireType(el,SVGGeometryElement);
    const length = k => el[k].animVal.value;
    switch (el.localName) {
      case "path": return el.getAttribute("d") || "";
      case "line": return "M"+[length("x1"),length("y1")]+"L"+[length("x2"),length("y2")];
      case "polygon": case "polyline": {
        const coords = el.getAttribute("points")?.trim();
        return coords ? "M"+coords+(el.localName === "polygon" ? "z" : "") : "";
      }
      case "rect": {
        const x = length("x"), y = length("y"), w = length("width"), h = length("height");
        if (w <= 0 || h <= 0) return "";
        const rx = Math.min(w/2,Math.max(0,length(el.hasAttribute("rx") ? "rx" : "ry")));
        const ry = Math.min(h/2,Math.max(0,length(el.hasAttribute("ry") ? "ry" : "rx")));
        if (!rx || !ry) return "M"+[x,y]+"h"+w+"v"+h+"h"+(-w)+"z";
        const arc = "A"+[rx,ry,0,0,1]+",";
        return "M"+[x+rx,y]+"H"+(x+w-rx)+arc+[x+w,y+ry]+"V"+(y+h-ry)+arc+[x+w-rx,y+h]+
          "H"+(x+rx)+arc+[x,y+h-ry]+"V"+(y+ry)+arc+[x+rx,y]+"z";
      }
      case "circle": case "ellipse": {
        const cx = length("cx"), cy = length("cy"), circle = el.localName === "circle";
        const rx = length(circle ? "r" : "rx"), ry = length(circle ? "r" : "ry");
        if (rx <= 0 || ry <= 0) return "";
        const arc = "A"+[rx,ry,0,0,1]+",";
        return "M"+[cx+rx,cy]+arc+[cx-rx,cy]+arc+[cx+rx,cy]+"z";
      }
      default: return "";
    }
  }
  function hit(el,p,stroke) {
    const data = path(el);
    const x = +(p?.x ?? 0), y = +(p?.y ?? 0);
    if (!data || !Number.isFinite(x) || !Number.isFinite(y)) return false;
    const ctx = document.createElement("canvas").getContext("2d"), shape = new Path2D(data);
    const style = getComputedStyle(el);
    if (!stroke) return ctx.isPointInPath(shape,x,y,style.fillRule === "evenodd" ? "evenodd" : "nonzero");
    const width = parseFloat(style.strokeWidth || el.getAttribute("stroke-width") || "1");
    if (width <= 0) return false;
    ctx.lineWidth = width;
    ctx.lineCap = style.strokeLinecap || "butt";
    ctx.lineJoin = style.strokeLinejoin || "miter";
    return ctx.isPointInStroke(shape,x,y);
  }
  function measure(el,distance) {
    const segments = parse(path(el));
    let x = 0, y = 0, sx = 0, sy = 0, total = 0, result;
    function line(u,v) {
      const dx = u-x, dy = v-y, size = Math.hypot(dx,dy);
      if (size && distance <= total+size) {
        const t = Math.max(0,(distance-total)/size);
        result = point(x+t*dx,y+t*dy);
      }
      total += size;
      x = u; y = v;
    }
    // Subdivide until the control polygon and chord agree to within
    // a fraction of a user unit. Bound recursion for extreme coordinates.
    function curve(a,b,c,d,u,v,depth) {
      const chord = Math.hypot(u-x,v-y);
      const hull = Math.hypot(a-x,b-y)+Math.hypot(c-a,d-b)+Math.hypot(u-c,v-d);
      if (depth === 10 || hull-chord < .0001) return line(u,v);
      const i = (a+c)/2, j = (b+d)/2;
      const ax = (x+a)/2, ay = (y+b)/2, bx = (u+c)/2, by = (v+d)/2;
      const l = (ax+i)/2, m = (ay+j)/2, r = (bx+i)/2, s = (by+j)/2;
      curve(ax,ay,l,m,(l+r)/2,(m+s)/2,depth+1);
      if (!result) curve(r,s,bx,by,u,v,depth+1);
    }
    for (const seg of segments) {
      const [a,b,c,d,u,v] = seg;
      switch (seg.length) {
        case 0: line(sx,sy); break;
        case 2: line(a,b); break;
        case 3: x = sx = a; y = sy = b; break;
        case 4: curve((x+2*a)/3,(y+2*b)/3,(c+2*a)/3,(d+2*b)/3,c,d,0); break;
        case 6: curve(a,b,c,d,u,v,0); break;
      }
      if (result) return result;
    }
    if (distance === undefined) return Math.fround(total);
    if (!segments.length) throw new DOMException("The path is empty","InvalidStateError");
    return point(x,y);
  }
  members(SVGGeometryElement,{
    isPointInFill(p = {}) { return hit(this,p,false); },
    isPointInStroke(p = {}) { return hit(this,p,true); },
    getTotalLength() { return measure(this); },
    getPointAtLength(distance) { return measure(this,finite(distance)); }
  });
  function root(el) { requireType(el,SVGSVGElement); return el; }
  const scales = new WeakMap(), translations = new WeakMap();
  function testBox(svg,el,rect,enclose) {
    root(svg);
    requireType(el,SVGElement);
    requireType(rect,api.SVGRect);
    if (!(el instanceof SVGGraphicsElement) || !svg.contains(el)) return false;
    const box = el.getBBox(), m = el.getCTM();
    if (!m) return false;
    const xs = [], ys = [];
    for (const x of [box.x,box.x+box.width]) for (const y of [box.y,box.y+box.height]) {
      xs.push(m.a*x+m.c*y+m.e);
      ys.push(m.b*x+m.d*y+m.f);
    }
    const right = rect.x+rect.width, bottom = rect.y+rect.height;
    return enclose ? Math.min(...xs)>=rect.x && Math.max(...xs)<=right &&
      Math.min(...ys)>=rect.y && Math.max(...ys)<=bottom :
      Math.max(...xs)>=rect.x && Math.min(...xs)<=right && Math.max(...ys)>=rect.y && Math.min(...ys)<=bottom;
  }
  function region(svg,rect,ref,enclose) {
    root(svg);
    requireType(rect,api.SVGRect);
    if (ref != null) requireType(ref,SVGElement);
    const elements = (ref ?? svg).querySelectorAll("path,rect,circle,ellipse,polygon,polyline,line,text,image,use");
    return snapshot(...Array.from(elements).filter(el => el instanceof SVGElement && testBox(svg,el,rect,enclose)));
  }
  members(SVGSVGElement,{
    getIntersectionList(rect,ref) { args(arguments.length,2); return region(this,rect,ref,false); },
    getEnclosureList(rect,ref) { args(arguments.length,2); return region(this,rect,ref,true); },
    checkIntersection(el,rect) { return testBox(this,el,rect,false); },
    checkEnclosure(el,rect) { return testBox(this,el,rect,true); },
    get currentScale() { return scales.get(root(this)) ?? 1; },
    set currentScale(v) { scales.set(root(this),finite(v)); },
    get currentTranslate() {
      if (!translations.has(root(this))) translations.set(this,point(0,0));
      return translations.get(this);
    },
    deselectAll() { root(this).ownerDocument.getSelection()?.removeAllRanges(); },
    getElementById(id) {
      if (!arguments.length || typeof id === "symbol") throw new TypeError("Expected an id");
      const key = String(id);
      for (const el of root(this).querySelectorAll("[id]")) if (key && el.id === key) return el;
      return null;
    },
    // SVG 2 keeps these no-op redraw controls for older content.
    suspendRedraw(ms) {
      root(this);
      if (!arguments.length) throw new TypeError("Expected a timeout");
      void (ms >>> 0);
      return 1;
    },
    unsuspendRedraw(handle) {
      root(this);
      if (!arguments.length) throw new TypeError("Expected a handle");
      void (handle >>> 0);
    },
    unsuspendRedrawAll() { root(this); },
    forceRedraw() { root(this); }
  });
  members(Document,{
    get rootElement() {
      requireType(this,Document);
      const el = this.documentElement;
      return el instanceof SVGSVGElement ? el : null;
    }
  });
  for (const C of [SVGImageElement,SVGScriptElement]) members(C,{
    get crossOrigin() {
      requireType(this,C);
      const v = this.getAttribute("crossorigin");
      return v === null ? null : v.toLowerCase() === "use-credentials" ? "use-credentials" : "anonymous";
    },
    set crossOrigin(v) {
      requireType(this,C);
      if (v == null) this.removeAttribute("crossorigin");
      else this.setAttribute("crossorigin",v);
    },
  });
  for (const C of [SVGImageElement,SVGScriptElement,SVGAElement]) members(C,{
    get referrerPolicy() {
      requireType(this,C);
      const value = (this.getAttribute("referrerpolicy") || "").toLowerCase();
      return ["no-referrer","no-referrer-when-downgrade","same-origin","origin","strict-origin",
        "origin-when-cross-origin","strict-origin-when-cross-origin","unsafe-url"].includes(value) ? value : "";
    },
    set referrerPolicy(v) { requireType(this,C); this.setAttribute("referrerpolicy",v); }
  });
  members(SVGStyleElement,{
    get disabled() { requireType(this,SVGStyleElement); return !!this.sheet?.disabled; },
    set disabled(value) { requireType(this,SVGStyleElement); if (this.sheet) this.sheet.disabled = !!value; }
  });

  function length(el) {
    requireType(el,SVGTextContentElement);
    return el.textContent.length;
  }
  // Map UTF-16 offsets through nested text spans, keeping the native
  // range's layout, glyph shaping and selection behavior.
  function span(el,start,count) {
    const size = length(el);
    start >>>= 0;
    if (start >= size) throw new DOMException("Character index out of bounds","IndexSizeError");
    const end = Math.min(size,start+(count>>>0));
    const doc = el.ownerDocument, walk = doc.createTreeWalker(el,4), range = doc.createRange();
    let offset = 0, active = false;
    for (let t = walk.nextNode(); t; t = walk.nextNode()) {
      const next = offset+t.length;
      if (!active && start < next) {
        range.setStart(t,start-offset);
        active = true;
      }
      if (active && end <= next) {
        range.setEnd(t,end-offset);
        break;
      }
      offset = next;
    }
    return range;
  }
  function bounds(el,index) {
    const r = span(el,index,1).getBoundingClientRect();
    const m = el.getScreenCTM().inverse();
    const p = m.transformPoint({x:r.x,y:r.y}), q = m.transformPoint({x:r.right,y:r.bottom});
    const box = api.createSVGRect();
    box.x = Math.min(p.x,q.x); box.y = Math.min(p.y,q.y);
    box.width = Math.abs(p.x-q.x); box.height = Math.abs(p.y-q.y);
    return box;
  }
  function args(n,required) { if (n < required) throw new TypeError("Missing required argument"); }
  members(SVGTextContentElement,{
    getNumberOfChars() { return length(this); },
    getComputedTextLength() { return length(this) ? this.getSubStringLength(0,length(this)) : 0; },
    getSubStringLength(start,count) {
      args(arguments.length,2);
      const r = span(this,start,count).getBoundingClientRect();
      return Math.fround(r.width / Math.abs(this.getScreenCTM().a || 1));
    },
    getStartPositionOfChar(i) { args(arguments.length,1); const r = bounds(this,i); return point(r.x,r.y+r.height); },
    getEndPositionOfChar(i) { args(arguments.length,1); const r = bounds(this,i); return point(r.x+r.width,r.y+r.height); },
    getExtentOfChar(i) { args(arguments.length,1); return bounds(this,i); },
    getRotationOfChar(i) {
      args(arguments.length,1);
      span(this,i,1);
      const list = this.rotate?.animVal;
      return list?.length ? list.getItem(Math.min(i>>>0,list.length-1)).value : 0;
    },
    getCharNumAtPosition(p = {}) {
      const size = length(this), x = +(p?.x ?? 0), y = +(p?.y ?? 0);
      for (let i=0; i<size; ++i) {
        const r = bounds(this,i);
        if (x>=r.x && x<r.x+r.width && y>=r.y && y<r.y+r.height) return i;
      }
      return -1;
    },
    selectSubString(start,count) {
      args(arguments.length,2);
      const range = span(this,start,count), sel = this.ownerDocument.getSelection();
      if (sel) { sel.removeAllRanges(); sel.addRange(range); }
    }
  });
})
