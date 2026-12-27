(read => {
    "use strict";
    const readers = new WeakSet();
    function load(reader, blob, method, label) {
        if (!readers.has(reader)) throw new TypeError("Invalid FileReaderSync receiver");
        return read(blob, method, label);
    }
    return class FileReaderSync {
        constructor() { readers.add(this); }
        readAsArrayBuffer(blob) { return load(this, blob, "array"); }
        readAsBinaryString(blob) { return load(this, blob, "binary"); }
        readAsText(blob, encoding = undefined) { return load(this, blob, "text", encoding); }
        readAsDataURL(blob) { return load(this, blob, "data"); }
        get [Symbol.toStringTag]() { return "FileReaderSync"; }
    };
})
