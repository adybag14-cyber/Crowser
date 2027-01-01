(options, ...roots) => {
  const {locator, maxNodeCount, frame, ownerPath, matches} = JSON.parse(options);
  // Document nodes share the Classic computed role and name algorithms.
  // A shadow root supplied as a start node has its own tree scope.
  let accessible;
  if (matches) {
    const elements = document.querySelectorAll("*");
    accessible = new Set(matches.map(i => elements[i]));
  }
  const {type, value, ignoreCase, matchType, maxDepth} = locator;
  if (!roots.length) roots.push(document);
  const found = new Set();
  const text = s => ignoreCase ? s.toLowerCase() : s;
  const searchText = (el, depth) => {
    if (found.size >= maxNodeCount) return true;
    let matched = false;
    if (depth < (maxDepth ?? Infinity)) {
      for (const child of el.children)
        if (searchText(child, depth + 1)) matched = true;
    }
    if (matched) return true;
    const actual = text(el.innerText ?? el.textContent ?? "");
    if (matchType === "partial" ? actual.includes(text(value)) : actual === text(value)) {
      found.add(el);
      return true;
    }
    return false;
  };
  const role = el => {
    const explicit = el.getAttribute("role");
    if (explicit) return explicit;
    if (el.localName === "a") return el.hasAttribute("href") ? "link" : "generic";
    if (el.localName === "input") {
      return ({checkbox:"checkbox",radio:"radio",submit:"button",reset:"button",
               button:"button",range:"slider",number:"spinbutton"})[el.type] ?? "textbox";
    }
    return ({article:"article",button:"button",textarea:"textbox",
      select:"combobox",option:"option",img:"img",main:"main",li:"listitem",
      nav:"navigation",ul:"list",ol:"list",svg:"graphics-document"})[el.localName];
  };
  const name = el => {
    const refs = el.getAttribute("aria-labelledby");
    if (refs) return refs.trim().split(/\s+/)
      .map(id => el.getRootNode().getElementById(id)?.textContent.trim() ?? "").join(" ");
    const label = el.getAttribute("aria-label") ?? el.getAttribute("alt");
    if (label != null) return label;
    if (["button","link","option","heading"].includes(role(el))) return el.textContent.trim();
    return el.getAttribute("title");
  };
  for (const root of roots) {
    if (![1,9,11].includes(root.nodeType)) return "invalid argument";
    if (type === "css") {
      for (const el of root.querySelectorAll(value)) {
        found.add(el);
        if (found.size >= maxNodeCount) break;
      }
    } else if (type === "xpath") {
      const result = document.evaluate(value, root, null, 7, null);
      for (let i = 0; i < result.snapshotLength && found.size < maxNodeCount; ++i) {
        const node = result.snapshotItem(i);
        if (node.nodeType !== 1) return "invalid selector";
        found.add(node);
      }
    } else if (type === "innerText") {
      for (const child of root.children) searchText(child, 0);
    } else if (type === "context") {
      let owner = ownerPath && document;
      if (owner) {
        for (const index of ownerPath)
          owner = index === null ? owner?.shadowRoot : owner?.childNodes[index];
      }
      if (owner) {
        let node = owner;
        while (node && !root.contains(node)) node = node.getRootNode().host;
        if (node) found.add(owner);
      } else {
        for (const el of root.querySelectorAll("iframe,frame"))
          if (el.contentWindow === window[frame]) found.add(el);
      }
    } else {
      for (const el of root.querySelectorAll("*")) {
        if (el.getRootNode() === document ? accessible.has(el) :
              (value.role == null || role(el) === value.role) &&
              (value.name == null || name(el) === value.name)) found.add(el);
        if (found.size >= maxNodeCount) break;
      }
    }
    if (found.size >= maxNodeCount) break;
  }
  return Array.from(found);
}
