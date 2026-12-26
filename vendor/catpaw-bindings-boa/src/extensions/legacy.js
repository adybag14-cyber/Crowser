(name, proto, initializeOption) => {
  const factories = {
    Image: (width, height) => {
      const img = document.createElement("img");
      if (width !== undefined) img.width = width;
      if (height !== undefined) img.height = height;
      return img;
    },
    Audio: (src) => {
      const audio = document.createElement("audio");
      audio.setAttribute("preload", "auto");
      if (src !== undefined) audio.setAttribute("src", String(src));
      return audio;
    },
    Option: (text, value, defaultSelected, selected) => {
      const option = document.createElement("option");
      if (text !== undefined && String(text) !== "") option.textContent = String(text);
      if (value !== undefined) option.setAttribute("value", String(value));
      if (defaultSelected) option.setAttribute("selected", "");
      initializeOption(option,!!selected);
      return option;
    },
  };
  const Ctor = function (...args) {
    if (new.target === undefined) throw new TypeError("Use the new operator");
    return factories[name](...args);
  };
  Object.defineProperty(Ctor, "name", { value: name });
  Object.defineProperty(Ctor, "prototype", { value: proto, writable: false });
  return Ctor;
};
