((Event, init, read) => {
    class ToggleEvent extends Event {
        constructor(type, options = {}) {
            if (!arguments.length) throw new TypeError("Missing event type");
            super(type, options);
            init(this, options?.source, options?.oldState === undefined ? "" : options.oldState,
                options?.newState === undefined ? "" : options.newState, "");
        }
        get oldState() { return read(this, "oldState"); }
        get newState() { return read(this, "newState"); }
        get source() { return read(this, "source"); }
    }
    class CommandEvent extends Event {
        constructor(type, options = {}) {
            if (!arguments.length) throw new TypeError("Missing event type");
            super(type, options);
            init(this, options?.source, "", "", options?.command === undefined ? "" : options.command);
        }
        get command() { return read(this, "command"); }
        get source() { return read(this, "source"); }
    }
    for (const ctor of [ToggleEvent, CommandEvent]) {
        for (const name of Object.getOwnPropertyNames(ctor.prototype)) {
            if (name !== "constructor") Object.defineProperty(ctor.prototype, name, {enumerable: true});
        }
        Object.defineProperty(ctor.prototype, Symbol.toStringTag, {value: ctor.name, configurable: true});
    }
    return {ToggleEvent, CommandEvent};
})
