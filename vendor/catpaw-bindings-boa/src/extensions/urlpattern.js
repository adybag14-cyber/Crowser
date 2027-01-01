(() => {
  "use strict";
  const URLClass = URL, slots = new WeakMap();
  const keys = ["protocol","username","password","hostname","port","pathname","search","hash"];
  const special = ["ftp","file","http","https","ws","wss"];
  const defaults = {ftp:"21",http:"80",https:"443",ws:"80",wss:"443"};
  const invalid = () => { throw new TypeError("Invalid URL pattern"); };
  const usv = v => typeof v === "symbol" ? invalid() : String(v).toWellFormed();
  const escape = s => s.replace(/[\\:*?+{}()]/g, "\\$&");
  const quote = s => s.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&");
  const name = /^[$_\p{ID_Start}][$\u200c\u200d\p{ID_Continue}]*/u;
  const continuation = /^[$\u200c\u200d\p{ID_Continue}]/u;
  function components(url) {
    const result = {};
    for (const k of keys) result[k] = url[k];
    result.protocol = result.protocol.slice(0,-1);
    result.search = result.search.slice(1);
    result.hash = result.hash.slice(1);
    return result;
  }

  // The constructor string is split at token boundaries. A colon starting
  // a group and a question mark modifying a group are not URL separators.
  function regexEnd(text, i) {
    let depth = 1;
    while (i < text.length) {
      const c = text[i++];
      if (c === "\\") ++i;
      else if (c === "(") {
        if (text[i] !== "?") invalid();
        ++depth;
      } else if (c === ")" && !--depth) return i;
    }
    invalid();
  }
  function split(text, separators, host = false) {
    let modify = false, bracket = false, group = false;
    for (let i = 0; i < text.length;) {
      const start = i;
      let c = text[i++], escaped = c === "\\";
      if (escaped) c = text[i++];
      else if (c === "(") { i = regexEnd(text,i); modify = true; continue; }
      else if (c === "{") { if (group) invalid(); group = true; continue; }
      else if (c === "}") { group = false; modify = true; continue; }
      else if (c === ":") {
        const m = name.exec(text.slice(i));
        if (m) { i += m[0].length; modify = true; continue; }
      } else if (c === "?" && modify) { modify = false; continue; }
      if (group) continue;
      if (host && c === "[") bracket = true;
      if (host && c === "]") bracket = false;
      if (!bracket && separators.includes(c)) return [text.slice(0,start),c,text.slice(i)];
      modify = !escaped && c === "*";
    }
    return [text,"",""];
  }
  function parseString(text, baseURL) {
    const out = {baseURL};
    const [scheme, sep, tail] = split(text,":/?#");
    let standard = false;
    if (sep === ":") {
      out.protocol = scheme;
      const proto = compile("protocol",scheme,false,false);
      standard = special.some(s => proto.re.test(s));
      text = tail;
      out.port = out.hostname = "";
      if (text.startsWith("//") || standard) {
        if (text.startsWith("//")) text = text.slice(2);
        let [authority,end,rest] = split(text,"/?#");
        const [user,at,server] = split(authority,"@");
        if (at) {
          const [username,colon,password] = split(user,":");
          out.username = username;
          if (colon) out.password = password;
          authority = server;
        }
        const [hostname,,port] = split(authority,":",true);
        out.hostname = hostname;
        out.port = port;
        if (!end) return out;
        text = end + rest;
      } else if (!text) out.pathname = "";
    } else if (baseURL === undefined) invalid();
    const [path, delim, more] = split(text,"?#");
    if (path || !delim) out.pathname = path;
    else if (out.protocol !== undefined) out.pathname = standard ? "/" : "";
    if (delim === "?") {
      const [query, hash, fragment] = split(more,"#");
      out.search = query;
      if (hash) out.hash = fragment;
    } else if (delim) {
      if (out.pathname !== undefined) out.search = "";
      out.hash = more;
    }
    return out;
  }

  function dictionary(input) {
    const dict = {};
    if (input != null) for (const k of ["baseURL","hash","hostname","password","pathname","port","protocol","search","username"]) {
      const v = input[k];
      if (v !== undefined) dict[k] = usv(v);
    }
    return dict;
  }
  function process(init, pattern) {
    const out = {}, base = init.baseURL === undefined ? null : components(new URLClass(init.baseURL));
    let inherit = !!base;
    for (const k of ["protocol","hostname","port","pathname","search","hash"]) {
      if (init[k] !== undefined) inherit = false;
      out[k] = init[k] ?? (inherit ? (pattern ? escape(base[k]) : base[k]) : pattern ? "*" : "");
    }
    // Credentials have a separate inheritance chain for matching inputs.
    const credentials = !pattern && base && init.protocol === undefined && init.hostname === undefined && init.port === undefined;
    out.username = init.username ?? (credentials ? base.username : pattern ? "*" : "");
    out.password = init.password ?? (credentials && init.username === undefined ? base.password : pattern ? "*" : "");
    if (base && init.pathname !== undefined && base.pathname.startsWith("/") &&
        !out.pathname.startsWith("/") && !(pattern && /^(?:\\|\{)\//.test(out.pathname))) {
      const dir = base.pathname.slice(0,base.pathname.lastIndexOf("/") + 1);
      out.pathname = (pattern ? escape(dir) : dir) + out.pathname;
    }
    out.protocol = out.protocol.replace(/:$/, "");
    out.search = out.search.replace(/^\?/, "");
    out.hash = out.hash.replace(/^#/, "");
    if (defaults[out.protocol] === out.port) out.port = "";
    if (!pattern) {
      const standard = !out.protocol || special.includes(out.protocol.toLowerCase());
      for (const k of keys) out[k] = canonical(k,out[k],standard,false);
      if (defaults[out.protocol] === out.port) out.port = "";
    }
    return out;
  }

  // Encode fixed text only, never the metacharacters or group names.
  function canonical(key, value, standard, ipv6) {
    if (!value) return "";
    if (key === "protocol") {
      if (!/^[a-zA-Z][a-zA-Z0-9+.-]*$/.test(value)) invalid();
      return value.toLowerCase();
    }
    if (key === "port") {
      const m = /^\d+/.exec(value.replace(/[\t\n\r]/g,""));
      if (!m || +m[0] > 65535) invalid();
      return String(+m[0]);
    }
    if (key === "hostname") {
      if (ipv6) {
        if (/[^a-fA-F0-9:[\]]/.test(value)) invalid();
        return value.toLowerCase();
      }
      if (/[@]/.test(value) || (value.includes(":") && !value.startsWith("["))) invalid();
      return new URLClass("https://" + value + "/").hostname;
    }
    if (key === "pathname" && !standard) {
      return value.replace(/[\u0000-\u001f\u007f-\u{10ffff}]/gu,c => encodeURIComponent(c));
    }
    const u = new URLClass("https://example.invalid/");
    if (key === "pathname") {
      const relative = !value.startsWith("/");
      u.pathname = relative ? "/-" + value : value;
      return relative ? u.pathname.slice(2) : u.pathname;
    }
    u[key] = (key === "search" ? "?" : key === "hash" ? "#" : "") + value;
    return key === "search" || key === "hash" ? u[key].slice(1) : u[key];
  }

  function parseParts(text, key, standard) {
    const ipv6 = key === "hostname" && /^(?:\\|\{)?\[/.test(text);
    const encode = s => canonical(key,s,standard,ipv6);
    const parts = [];
    let i = 0, fixed = "";
    function flush() {
      if (fixed) parts.push({literal:encode(fixed),mod:""});
      fixed = "";
    }
    function literal() {
      let s = "";
      while (i < text.length && !/[:*?+{}()]/.test(text[i])) {
        if (text[i] === "\\" && ++i >= text.length) invalid();
        s += text[i++];
      }
      return s;
    }
    function modifier() { return /[?+*]/.test(text[i]) ? text[i++] : ""; }
    while (i < text.length) {
      const begin = i;
      fixed += literal();
      if (i === text.length) break;
      const braced = text[i] === "{";
      let prefix = "", suffix = "", id, source;
      if (braced) {
        ++i;
        prefix = literal();
      } else if (key === "pathname" && standard && i > begin && fixed.endsWith("/") && text[i-2] !== "\\") {
        fixed = fixed.slice(0,-1);
        prefix = "/";
      }
      if (text[i] === ":") {
        const match = name.exec(text.slice(++i));
        if (!match) invalid();
        id = match[0];
        i += id.length;
      }
      if (text[i] === "(") {
        const end = regexEnd(text,++i);
        source = text.slice(i,end-1);
        if (!source || source.startsWith("?") || /[^\x00-\x7f]/.test(source)) invalid();
        // UnicodeSets mode rejects identity escapes of ASCII letters.
        // Check explicitly for engines which accept legacy regexp escapes.
        for (const escape of source.matchAll(/\\(.)/g)) {
          if (/[a-z]/i.test(escape[1]) && !/[bBdDsSwWfnrtvcxuPpkq]/.test(escape[1])) invalid();
        }
        i = end;
      } else if (!id && text[i] === "*") {
        source = ".*";
        ++i;
      }
      if (braced) {
        suffix = literal();
        if (text[i++] !== "}") invalid();
      }
      const mod = modifier();
      if (!id && !source) {
        if (!braced) invalid();
        if (prefix && mod) { flush(); parts.push({literal:encode(prefix),mod}); }
        else fixed += prefix;
      } else {
        flush();
        parts.push({id,source,prefix:encode(prefix),suffix:encode(suffix),mod});
      }
    }
    flush();
    return parts;
  }
  function compile(key,text,standard,ignoreCase) {
    const parts = parseParts(text,key,standard);
    const segment = key === "hostname" ? "[^.]+?" : key === "pathname" && standard ? "[^\\/]+?" : ".+?";
    const names = [];
    let pattern = "", re = "^", custom = false, number = 0;
    for (let i=0; i<parts.length; ++i) {
      const p = parts[i], prev = parts[i-1], next = parts[i+1];
      const {literal,id,prefix,suffix,source,mod} = p;
      if (literal !== undefined) {
        pattern += mod ? "{" + escape(literal) + "}" + mod : escape(literal);
        re += mod ? "(?:" + quote(literal) + ")" + mod : quote(literal);
        continue;
      }
      const index = id ?? String(number++);
      if (names.includes(index)) invalid();
      names.push(index);
      const body = source ?? segment;
      const wildcard = source === ".*";
      const namedSegment = id && body === segment;
      if (source && !wildcard && body !== segment) custom = true;

      // Keep the canonical pattern reparsable when two tokens abut.
      const slash = key === "pathname" && standard;
      const braces = suffix || (prefix && !(slash && prefix === "/")) ||
        (!prefix && slash && prev?.literal?.endsWith("/")) ||
        (namedSegment && !mod && next && (continuation.test(next.literal ?? "") ||
          (next.source && !next.id && !next.prefix && !next.suffix)));
      let group = id ? ":" + id : "";
      if (!namedSegment) {
        const adjacent = prev && prev.literal === undefined && !prev.mod && !prefix && !braces;
        group += wildcard && !id && !adjacent ? "*" : "(" + body + ")";
      }
      group = escape(prefix) + group + (namedSegment && continuation.test(suffix) ? "\\" : "") + escape(suffix);
      pattern += (braces ? "{" + group + "}" : group) + mod;

      const pre = quote(prefix), post = quote(suffix);
      // One capture per part, including the separators between repetitions.
      if (mod === "+" || mod === "*") {
        const repeat = pre || post ? "(?:" + body + ")(?:" + post + pre + "(?:" + body + "))*" : "(?:" + body + ")+";
        re += "(?:" + pre + "(" + repeat + ")" + post + ")" + (mod === "*" ? "?" : "");
      } else {
        re += "(?:" + pre + "(" + body + ")" + post + ")" + mod;
      }
    }
    return {pattern,names,custom,re:new RegExp(re+"$",ignoreCase ? "iv" : "v")};
  }
  function state(self) {
    const s = slots.get(self);
    if (!s) throw new TypeError("Illegal invocation");
    return s;
  }
  function match(self,input,base,exec) {
    const parts = state(self), dict = input == null || Object(input) === input;
    if (dict && base !== undefined) invalid();
    const value = dict ? dictionary(input) : usv(input);
    const inputs = [value];
    if (base !== undefined) inputs.push(base = usv(base));
    let url;
    try {
      url = dict ? process(value,false) : components(new URLClass(value,base));
    } catch { return null; }
    const result = {inputs};
    for (const k of keys) {
      const part = parts[k], m = part.re.exec(url[k]);
      if (!m) return null;
      if (exec) {
        const groups = {};
        part.names.forEach((name,i) => Object.defineProperty(groups,name,
          {value:m[i+1],writable:true,enumerable:true,configurable:true}));
        result[k] = {input:url[k],groups};
      }
    }
    return result;
  }
  class URLPattern {
    constructor(input = {}, base = undefined, options = undefined) {
      if (base !== null && typeof base === "object" && arguments.length < 3) {
        options = base;
        base = undefined;
      }
      const dict = input == null || Object(input) === input;
      if (dict && base !== undefined || options != null && Object(options) !== options) invalid();
      const value = dict ? dictionary(input) : usv(input);
      if (base !== undefined) base = usv(base);
      const ignoreCase = !!options?.ignoreCase;
      try {
        const init = process(dict ? value : parseString(value,base),true);
        const parts = {};
        for (const k of keys) {
          const standard = k === "pathname" && special.some(s => parts.protocol.re.test(s));
          parts[k] = compile(k,init[k],standard,ignoreCase);
        }
        slots.set(this,parts);
      } catch { invalid(); }
    }
    get hasRegExpGroups() { const parts = state(this); return keys.some(k => parts[k].custom); }
    test(input = {},base = undefined) { return match(this,input,base,false) !== null; }
    exec(input = {},base = undefined) { return match(this,input,base,true); }
  }
  for (const key of keys) Object.defineProperties(URLPattern.prototype,Object.getOwnPropertyDescriptors({
    get [key]() { return state(this)[key].pattern; }
  }));
  for (const key of ["hasRegExpGroups","test","exec"])
    Object.defineProperty(URLPattern.prototype,key,{enumerable:true});
  Object.defineProperty(URLPattern.prototype,Symbol.toStringTag,{value:"URLPattern",configurable:true});
  return URLPattern;
})()
