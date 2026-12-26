// Element visibility follows the layout boxes and the ancestor styles.
if (!Element.prototype.checkVisibility) {
    Object.defineProperty(Element.prototype, "checkVisibility", {
        configurable: true, writable: true,
        value(options = {}) {
            if (!this.isConnected || !this.getClientRects().length) return false;
            if ((options.visibilityProperty || options.checkVisibilityCSS) &&
                getComputedStyle(this).visibility !== "visible") return false;
            for (let e = this; e; e = e.parentElement) {
                const style = getComputedStyle(e);
                if (style.display === "none" || style.contentVisibility === "hidden") return false;
                if ((options.opacityProperty || options.checkOpacity) && style.opacity === "0")
                    return false;
            }
            return true;
        }
    });
}
