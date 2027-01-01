(() => {
  "use strict";
  const proto = ProcessingInstruction.prototype;
  const data = Object.getOwnPropertyDescriptor(CharacterData.prototype,"data");
  const target = Object.getOwnPropertyDescriptor(proto,"target").get;
  const start = ":A-Z_a-z\\xC0-\\xD6\\xD8-\\xF6\\xF8-\\u02FF\\u0370-\\u037D\\u037F-\\u1FFF\\u200C-\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD\\u{10000}-\\u{EFFFF}";
  const xmlName = new RegExp("^["+start+"]["+start+".0-9\\xB7\\u0300-\\u036F\\u203F-\\u2040-]*$","u");
  const char = /^[\t\n\r\x20-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]*$/u;
  const entities = {lt:"<",gt:">",quot:'"',apos:"'",amp:"&"};
  const invalid = () => { throw new DOMException("Invalid XML name or character","InvalidCharacterError"); };
  function string(value) {
    if (typeof value === "symbol") throw new TypeError("Expected a string");
    return String(value);
  }
  // XML stylesheet PseudoAtts is all-or-nothing. Preserve the original
  // CharacterData until an operation actually writes the attribute list.
  function parse(pi) {
    target.call(pi);
    const s = data.get.call(pi);
    const result = new Map();
    const attr = /([^ \t\r\n=]+)[ \t\r\n]*=[ \t\r\n]*(?:"([^"<]*)"|'([^'<]*)')/y;
    let at = 0;
    while (at < s.length) {
      const before = at;
      while (at < s.length && /[ \t\r\n]/.test(s[at])) ++at;
      if (at === s.length) break;
      if (at && at === before) return new Map();
      attr.lastIndex = at;
      const match = attr.exec(s);
      if (!match || !xmlName.test(match[1]) || result.has(match[1])) return new Map();
      const raw = match[2] ?? match[3];
      const text = raw.replace(/&(?:(amp|lt|gt|quot|apos|#[0-9]+|#x[0-9A-Fa-f]+);)?/g, (_,ref) => {
        if (!ref) return "\0";
        if (ref[0] !== "#") return entities[ref];
        const cp = ref[1] === "x" ? parseInt(ref.slice(2),16) : Number(ref.slice(1));
        return cp <= 0x10ffff ? String.fromCodePoint(cp) : "\0";
      });
      if (!char.test(text)) return new Map();
      result.set(match[1],text);
      at = attr.lastIndex;
    }
    return result;
  }
  function write(pi,attrs) {
    const tokens = [];
    for (const [k,v] of attrs) {
      const value = v.replace(/&/g,"&amp;").replace(/"/g,"&quot;").replace(/</g,"&lt;").replace(/>/g,"&gt;");
      tokens.push(k+'="'+value+'"');
    }
    data.set.call(pi,tokens.join(" "));
  }
  function key(args) {
    if (!args.length) throw new TypeError("Expected an attribute name");
    return string(args[0]);
  }
  const methods = {
    hasAttributes() { return parse(this).size !== 0; },
    getAttributeNames() { return Array.from(parse(this).keys()); },
    getAttribute(name) { const k = key(arguments); return parse(this).get(k) ?? null; },
    hasAttribute(name) { const k = key(arguments); return parse(this).has(k); },
    setAttribute(name,value) {
      if (arguments.length < 2) throw new TypeError("Expected a name and value");
      name = string(name);
      value = string(value);
      if (!xmlName.test(name) || !char.test(value)) invalid();
      write(this,parse(this).set(name,value));
    },
    removeAttribute(name) {
      const k = key(arguments), attrs = parse(this);
      if (attrs.delete(k)) write(this,attrs);
    },
    toggleAttribute(name,force = undefined) {
      const k = key(arguments);
      if (!xmlName.test(k)) invalid();
      const attrs = parse(this), present = attrs.has(k);
      if (force !== undefined && !!force === present) return present;
      if (present) attrs.delete(k);
      else attrs.set(k,"");
      write(this,attrs);
      return !present;
    }
  };
  Object.defineProperties(proto,Object.getOwnPropertyDescriptors(methods));
})()
