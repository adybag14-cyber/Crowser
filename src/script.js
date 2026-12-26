// A page method queues one JSON request. Rust services them in order between
// promise turns, so a script can await each action or use Promise.all.
let done = false, failure = null, output = null, last = null;
const queue = [];
function getCall() {
    if (!queue.length) return null;
    const { name, args, path } = queue[0];
    return { name, args, path };
}
function complete(error, value) {
    const { resolve, reject } = queue.shift();
    if (error) reject(new Error(value));
    else { last = value; resolve(value); }
}
function argumentsFor(name, x, y) {
    if (name === "extract") return x?.schema ? x : { schema: x };
    if (x && typeof x === "object") return x;
    if (x === undefined || name === "screenshot") return {};
    switch (name) {
        case "goto": return { url: x };
        case "press": return { key: x };
        case "tabs": case "cookies": return { action: x };
        case "search": return { query: x };
        case "scroll": return { y: x };
        case "evaluate":
            return { expression: typeof x === "function" ? "(" + String(x) + ")()" : x };
        case "fill": case "select": return { selector: x, value: y };
        case "check": return { selector: x, checked: y ?? true };
        case "wait": if (typeof x === "number") return { ms: x };
    }
    return { selector: x };
}
const page = Object.freeze(Object.fromEntries(toolNames.map(name => [
    name, (x,y) => new Promise((resolve,reject) => queue.push({
        name, args: argumentsFor(name,x,y),
        path: name === "screenshot" && typeof x === "string" ? x : null,
        resolve, reject
    }))
])));
