// The Pi 4 decodes H.264 in hardware, but not VP8, VP9 or AV1, and cannot show 60 frames a second in Full HD.
(() => {
  const unfit = type => /vp0?[89]|av01/i.test(type) || Number(/framerate=(\d+)/.exec(type)?.[1]) > 30;
  const refuse = (owner, name, no) => {
    const real = owner?.[name];
    if (!real) return;
    owner[name] = function (type, ...rest) {
      return unfit(String(type)) ? no : real.call(this, type, ...rest);
    };
  };
  refuse(window.MediaSource, "isTypeSupported", false);
  refuse(window.ManagedMediaSource, "isTypeSupported", false);
  refuse(HTMLMediaElement.prototype, "canPlayType", "");
})();
