(class TouchEvent extends Event {
  constructor(type, options = {}) {
    super(type, options);
    this.changedTouches = options.changedTouches ?? [];
    this.touches = options.touches ?? [];
    this.targetTouches = options.targetTouches ?? this.touches;
  }
});
