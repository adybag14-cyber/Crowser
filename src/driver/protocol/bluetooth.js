// Per-document simulated Bluetooth devices. Only the simulator resolves the
// pending operations. No host adapter or hardware is accessed.
() => {
  let state = "absent", sequence = 0;
  const devices = new Map(), grants = new Set(), pending = new Map(), events = [];
  const submit = (name, params, key) => new Promise((resolve, reject) => {
    if (pending.has(key)) return reject(new Error("Operation already pending"));
    pending.set(key, {resolve, reject});
    events.push({name, params});
  });
  const complete = (key, value, success) => {
    const op = pending.get(key);
    if (!op) return false;
    pending.delete(key);
    if (success) op.resolve(value);
    else op.reject(new Error("Bluetooth operation failed"));
    return true;
  };
  const api = {
    async getAvailability() { return state !== "absent"; },
    async getDevices() { return [...grants].map(id => devices.get(id).device); },
    requestDevice(options) {
      if (state !== "powered-on") return Promise.reject(new Error("No powered adapter"));
      const available = [...devices.values()].map(entry => entry.device)
        .filter(d => options.acceptAllDevices || options.filters?.some(f =>
          (!f.name || f.name === d.name) && (!f.namePrefix || d.name.startsWith(f.namePrefix))))
        .map(({id, name}) => ({id, name}));
      const prompt = "prompt-" + ++sequence;
      return submit("requestDevicePromptUpdated", {prompt, devices:available}, prompt);
    }
  };
  const lookup = (map, key) => {
    if (!map.has(key)) throw new DOMException("Unknown attribute", "NotFoundError");
    return map.get(key).value;
  };
  const all = map => [...map.values()].map(entry => entry.value);
  const peripheral = ({address, name}) => {
    const services = new Map(), device = new EventTarget();
    device.id = address;
    device.name = name;
    device.gatt = {
      connected:false, device,
      async connect() {
        await submit("gattConnectionAttempted", {address}, address);
        this.connected = true;
        return this;
      },
      disconnect() {
        this.connected = false;
        device.dispatchEvent(new Event("gattserverdisconnected"));
      },
      async getPrimaryService(uuid) { return lookup(services, uuid); },
      async getPrimaryServices() { return all(services); }
    };
    return {device, services};
  };
  const keyFor = (p, type) => JSON.stringify([
    p.address, p.serviceUuid, p.characteristicUuid, p.descriptorUuid, type
  ]);
  const attribute = (p, parent, descriptor) => {
    const {address, serviceUuid, characteristicUuid, descriptorUuid} = p;
    const params = {address, serviceUuid, characteristicUuid, descriptorUuid};
    const children = new Map();
    const transfer = (type, data) => {
      const name = descriptor ? "descriptorEventGenerated" : "characteristicEventGenerated";
      const bytes = data && Array.from(new Uint8Array(data.buffer ?? data, data.byteOffset, data.byteLength));
      return submit(name, {...params, type, data:bytes}, keyFor(params, type.startsWith("write") ? "write" : type));
    };
    const value = {
      uuid:descriptor ? descriptorUuid : characteristicUuid,
      async readValue() {
        const data = await transfer("read");
        return this.value = new DataView(Uint8Array.from(data).buffer);
      },
      writeValue(data) { return transfer("write", data); }
    };
    if (descriptor) value.characteristic = parent;
    else Object.assign(value, {
      service:parent, properties:p.characteristicProperties,
      async getDescriptors() { return all(children); },
      async getDescriptor(uuid) { return lookup(children, uuid); },
      writeValueWithResponse(data) { return transfer("write-with-response", data); },
      writeValueWithoutResponse(data) { return transfer("write-without-response", data); },
      async startNotifications() { await transfer("subscribe-to-notifications"); return this; },
      async stopNotifications() { await transfer("unsubscribe-from-notifications"); return this; }
    });
    return {value, children};
  };
  const modify = (map, key, type, make) => {
    if (type === "remove") return map.delete(key);
    if (map.has(key)) return false;
    map.set(key, make());
    return true;
  };
  function command(method, p) {
    if (method === "drain") return JSON.stringify(events.splice(0));
    if (method === "simulateAdapter") { state = p.state; return true; }
    if (method === "disableSimulation") {
      for (const key of pending.keys()) complete(key, null, false);
      delete navigator.bluetooth;
      delete window.__crowserBluetooth;
      return true;
    }
    if (method === "simulatePreconnectedPeripheral") {
      devices.set(p.address, peripheral(p));
      return true;
    }
    if (method === "handleRequestDevicePrompt") {
      if (!pending.has(p.prompt) || (p.accept && !devices.has(p.device))) return false;
      if (p.accept) grants.add(p.device);
      return complete(p.prompt, devices.get(p.device)?.device, p.accept);
    }
    const entry = devices.get(p.address);
    if (!entry) return false;
    if (method === "simulateGattConnectionResponse") return complete(p.address, undefined, !p.code);
    if (method === "simulateGattDisconnection") { entry.device.gatt.disconnect(); return true; }
    if (method === "simulateService") return modify(entry.services, p.uuid, p.type, () => {
      const children = new Map();
      const value = {
        uuid:p.uuid, device:entry.device, isPrimary:true,
        async getCharacteristics() { return all(children); },
        async getCharacteristic(uuid) { return lookup(children, uuid); }
      };
      return {value, children};
    });
    const service = entry.services.get(p.serviceUuid);
    if (!service) return false;
    if (method === "simulateCharacteristic") return modify(service.children, p.characteristicUuid, p.type,
      () => attribute(p, service.value, false));
    const characteristic = service.children.get(p.characteristicUuid);
    if (!characteristic) return false;
    if (method === "simulateDescriptor") return modify(characteristic.children, p.descriptorUuid, p.type,
      () => attribute(p, characteristic.value, true));
    if (p.descriptorUuid && !characteristic.children.has(p.descriptorUuid)) return false;
    return complete(keyFor(p, p.type), p.data, !p.code);
  }
  Object.defineProperty(navigator, "bluetooth", {configurable:true, value:api});
  Object.defineProperty(window, "__crowserBluetooth", {configurable:true, value:command});
}
