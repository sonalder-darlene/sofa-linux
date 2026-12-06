// SPDX-License-Identifier: GPL-3.0-only
//
// The video script: runs at the start of every document in every frame, in a world of its own that the page's
// scripts can't reach. It tells Sofa what the frame's videos do (through the console, each line marked with a tag
// only this script knows) and takes Sofa's commands for them through `sofaVideo`, a function only Sofa can call.
// "__TAG__" is replaced by the tag when the script is built.
(() => {
  "use strict";
  if (globalThis.sofaVideo) return;
  const TAG = "__TAG__";
  const say = line => console.log(TAG + line);
  // Reports don't say which frame sent them, so each frame names itself.
  const F = Math.random().toString(36).slice(2, 12) || "f";
  const flag = on => (on ? 1 : 0);
  const fsEl = () => document.fullscreenElement || document.webkitFullscreenElement || null;
  const isFrame = el => el.tagName === "IFRAME" || el.tagName === "FRAME";
  const area = v => {
    const r = v.getBoundingClientRect();
    return r.width * r.height;
  };

  // The video the commands are for. In full screen: the full-screen video, the one Watch chose, or the largest
  // inside the full-screen element. Else the one watched last, or the largest, a playing one counting four times.
  let chosen = null, watched = null;
  const pick = fe => {
    if (fe) {
      if (fe.tagName === "VIDEO") return fe;
      if (chosen && fe.contains(chosen)) return chosen;
      let inner = null, innerArea = 0;
      for (const v of fe.querySelectorAll("video")) {
        const a = area(v);
        if (a >= innerArea) { inner = v; innerArea = a; }
      }
      if (inner) return inner;
    }
    if (watched && watched.isConnected) return watched;
    let best = null, bestScore = 0;
    for (const v of document.querySelectorAll("video")) {
      const score = area(v) * (v.paused ? 1 : 4);
      if (score > bestScore) { best = v; bestScore = score; }
    }
    return best;
  };

  // Subtitles Sofa can switch: the video's own text tracks. Players that draw subtitles themselves aren't reachable.
  const textTracks = v => [...(v.textTracks || [])].filter(t => t.kind === "subtitles" || t.kind === "captions");
  const toggleSubtitles = v => {
    const tracks = textTracks(v);
    if (!tracks.length) return;
    if (tracks.some(t => t.mode === "showing")) { tracks.forEach(t => { t.mode = "disabled"; }); return; }
    const lang = (navigator.language || "").slice(0, 2);
    (tracks.find(t => (t.language || "").slice(0, 2) === lang) || tracks[0]).mode = "showing";
  };

  // The watched video's state: position, length (0: none, a live stream), paused, speed, how many subtitle tracks,
  // whether one shows, and this frame. Twice a second at most while it plays; at once when something changes.
  let last = 0;
  const report = force => {
    const v = watched;
    if (!v) return;
    const now = Date.now();
    if (!force && now - last < 500) return;
    last = now;
    const tracks = textTracks(v);
    say("s" + [v.currentTime || 0, isFinite(v.duration) ? v.duration : 0, flag(v.paused), v.playbackRate,
      tracks.length, flag(tracks.some(t => t.mode === "showing")), F].join(","));
  };
  const events = ["timeupdate", "play", "pause", "playing", "waiting", "seeked", "ratechange", "durationchange",
    "loadedmetadata"];
  const onEvent = e => report(e.type !== "timeupdate");

  // While Sofa's controls drive a video, the engine's own (always shown for a full-screen <video>) would sit under
  // them: hidden until done.
  let hideStyle = null;
  const setOwnControls = show => {
    if (show) { if (hideStyle) hideStyle.remove(); hideStyle = null; return; }
    if (hideStyle) return;
    hideStyle = document.createElement("style");
    hideStyle.textContent = "video::-webkit-media-controls{display:none!important}";
    (document.head || document.documentElement).appendChild(hideStyle);
  };
  // Video info's frame rate: the media times of the frames shown, about 5.5 s of them, once per watch. A time going
  // backwards or jumping (a seek, an ad, a new source) starts over.
  let sampler = null;
  const sample = v => {
    if (sampler) sampler.stop = true;
    sampler = null;
    if (!v.requestVideoFrameCallback) return;
    const s = { stop: false, done: false, times: [], video: v };
    sampler = s;
    const onFrame = (now, meta) => {
      if (s.stop) return;
      const t = meta.mediaTime, last = s.times[s.times.length - 1];
      if (last !== undefined && (t <= last || t - last > 1)) s.times = [];
      s.times.push(t);
      if (s.times.length >= 100 && t - s.times[0] >= 5.5) { s.done = true; return; }
      v.requestVideoFrameCallback(onFrame);
    };
    v.requestVideoFrameCallback(onFrame);
  };

  // Video info: whether the engine decodes the common codecs in hardware at the video's size. The page doesn't
  // expose the stream's codec, so each is asked for; the answers come later and are kept per size.
  const codecTypes = h => h > 1080
    ? [["H.264", 'video/mp4; codecs="avc1.640033"'], ["VP9", 'video/webm; codecs="vp09.00.51.08"'],
       ["AV1", 'video/mp4; codecs="av01.0.12M.08"'], ["HEVC", 'video/mp4; codecs="hvc1.1.6.L153.90"']]
    : [["H.264", 'video/mp4; codecs="avc1.640028"'], ["VP9", 'video/webm; codecs="vp09.00.40.08"'],
       ["AV1", 'video/mp4; codecs="av01.0.08M.08"'], ["HEVC", 'video/mp4; codecs="hvc1.1.6.L120.90"']];
  const support = new Map();
  const decoders = (w, h) => {
    const k = w + "x" + h;
    if (support.has(k)) return support.get(k);
    support.set(k, "");
    if (!navigator.mediaCapabilities) return "";
    Promise.all(codecTypes(h).map(([n, type]) => navigator.mediaCapabilities.decodingInfo({ type: "media-source",
      video: { contentType: type, width: w, height: h, bitrate: 8000000, framerate: 30 } })
      .then(r => n + ":" + flag(r.supported) + ":" + flag(r.powerEfficient), () => "")))
      .then(list => support.set(k, list.filter(Boolean).join(";")));
    return "";
  };

  const unwatch = () => {
    if (!watched) return;
    if (sampler) sampler.stop = true;
    sampler = null;
    events.forEach(e => watched.removeEventListener(e, onEvent));
    setOwnControls(true);
    watched = null;
  };
  const watch = v => {
    if (watched === v) { report(true); return; }
    unwatch();
    watched = v;
    setOwnControls(false);
    sample(v);
    events.forEach(e => v.addEventListener(e, onEvent));
    report(true);
  };

  // Whether a video plays anywhere in this frame, watched or not, so Sofa can keep the screen awake. Media events
  // don't bubble, hence the capture phase.
  const playing = new Set();
  let wasPlaying = false;
  const sendPlaying = () => {
    const now = playing.size > 0;
    if (now === wasPlaying) return;
    wasPlaying = now;
    say("p" + flag(now) + "," + F);
  };
  const onMedia = e => {
    if (!(e.target instanceof HTMLVideoElement)) return;
    if (e.type === "play" || e.type === "playing") playing.add(e.target); else playing.delete(e.target);
    sendPlaying();
  };
  ["play", "playing", "pause", "ended", "emptied"].forEach(t => document.addEventListener(t, onMedia, true));
  addEventListener("pagehide", () => { playing.clear(); sendPlaying(); });
  // A video taken off the page pauses, but its event no longer reaches the document: looked at now and then.
  setInterval(() => {
    if (!playing.size) return;
    for (const v of [...playing]) if (!v.isConnected || v.paused || v.ended) playing.delete(v);
    sendPlaying();
  }, 15000);

  // "Watch": the frame's largest video, and the box around it that holds the site's own controls (the outermost
  // ancestor about the video's size).
  const largest = () => {
    let best = null, bestArea = 0;
    for (const v of document.querySelectorAll("video")) {
      const a = area(v);
      if (a > bestArea) { best = v; bestArea = a; }
    }
    return best;
  };
  const playerBox = v => {
    const r = v.getBoundingClientRect();
    let box = v;
    for (let p = v.parentElement; p && p !== document.body; p = p.parentElement) {
      const pr = p.getBoundingClientRect();
      if (pr.width > r.width * 1.25 || pr.height > r.height * 1.25) break;
      box = p;
    }
    return box;
  };
  // A site's player that sizes its video in fixed pixels leaves it small in a full-screen box, since only its own
  // button knows to resize it: then the video alone fills the screen, until full screen ends.
  const fill = (v, box) => {
    if (fsEl() !== box) return;
    const r = v.getBoundingClientRect();
    if (r.width >= innerWidth * 0.6 || r.height >= innerHeight * 0.6) return;
    const old = v.getAttribute("style");
    for (const [p, val] of [["position", "fixed"], ["inset", "0"], ["width", "100%"], ["height", "100%"],
      ["object-fit", "contain"], ["background", "#000"], ["z-index", "2147483647"]]) v.style.setProperty(p, val, "important");
    const undo = () => {
      if (fsEl()) return;
      if (old === null) v.removeAttribute("style"); else v.setAttribute("style", old);
      document.removeEventListener("fullscreenchange", undo);
    };
    document.addEventListener("fullscreenchange", undo);
  };

  // Sofa's commands. The answer says where the command goes next: "-" nowhere (this frame took it, or it isn't for
  // the frames inside), "" to the frames inside, "fs:W:H" to the frame inside that fills this one (W × H), which is
  // the one in full screen. `fid` names the one frame a command is for; `under` is what the frame around answered.
  const STOP = "-", DOWN = "";
  globalThis.sofaVideo = (cmd, value, fid, under) => {
    switch (cmd) {
      case "unwatch": unwatch(); return DOWN;
      // What Watch could take here: the largest video's place and size (scrolled into sight first), whether it is muted, plays, loops, its length
      // (0 unknown, -1 live), and this frame.
      case "locate": {
        const v = largest();
        if (!v) return "";
        let r = v.getBoundingClientRect();
        const mid = [r.left + r.width / 2, r.top + r.height / 2];
        if (mid[0] < 0 || mid[1] < 0 || mid[0] > innerWidth || mid[1] > innerHeight) {
          v.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
          r = v.getBoundingClientRect();
        }
        return [r.left, r.top, r.width, r.height, flag(v.muted || v.volume === 0), flag(!v.paused), flag(v.loop),
          isFinite(v.duration) ? v.duration : v.duration === Infinity ? -1 : 0, F].join(",");
      }
      // "Play in…": whether this frame's largest video is protected, where it is, its size and its address.
      case "source": {
        const v = largest();
        if (!v) return "";
        return [flag(!!v.mediaKeys), v.currentTime || 0, area(v), v.currentSrc || v.src || ""].join(",");
      }
      // Video info: the watched video, else this frame's largest: how much of the frame it covers, the size of its
      // picture, the frames decoded and dropped so far, the page's pixel ratio, screen and viewport, the video's
      // width on the page, the codecs' hardware decoding at its size, and its frame times once there are enough.
      case "info": {
        const v = watched && watched.isConnected ? watched : largest();
        if (!v) return "";
        const w = v.videoWidth || 0, h = v.videoHeight || 0;
        const q = v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
        const times = sampler && sampler.video === v && sampler.done ? sampler.times.join(";") : "";
        return [area(v), w, h, q ? q.totalVideoFrames : -1, q ? q.droppedVideoFrames : -1, devicePixelRatio || 1,
          screen.width, screen.height, innerWidth, Math.round(v.getBoundingClientRect().width),
          w && h ? decoders(w, h) : "", times].join(",");
      }
      // Where the frame inside this one of that index is, for Watch's press: its content's left and top.
      case "where": {
        const inner = frames[value];
        if (!inner) return "";
        for (const el of document.querySelectorAll("iframe,frame,object,embed")) {
          if (el.contentWindow !== inner) continue;
          const r = el.getBoundingClientRect();
          return (r.left + el.clientLeft) + "," + (r.top + el.clientTop);
        }
        return "";
      }
      // Watch's choice: it plays, in full screen. The player box goes full screen, as the site's own button does:
      // many players choose their quality from their box's size.
      case "go": {
        if (fid !== F) return DOWN;
        const v = largest();
        if (!v) return STOP;
        const played = v.play();
        if (played) played.catch(() => {});
        chosen = v;
        const box = playerBox(v), fs = box.requestFullscreen || box.webkitRequestFullscreen;
        if (fs) Promise.resolve(fs.call(box)).then(() => setTimeout(() => fill(v, box), 600)).catch(() => {});
        return STOP;
      }
    }
    if (fid && fid !== F) return DOWN;
    const fe = fsEl();
    const inside = "fs:" + innerWidth + ":" + innerHeight;
    if (fe && isFrame(fe)) return inside;
    if (!fe && under) {
      // Under a frame in full screen and not in full screen itself: only the frame that fills it is meant.
      const size = under.split(":");
      if (innerWidth < size[1] * 0.9 && innerHeight < size[2] * 0.9) return STOP;
    }
    const v = pick(fe);
    if (!v) return fe || under ? inside : DOWN;
    switch (cmd) {
      case "watch": watch(v); break;
      case "toggle": if (v.paused) { const p = v.play(); if (p) p.catch(() => {}); } else v.pause(); break;
      case "play": { const p = v.play(); if (p) p.catch(() => {}); break; }
      case "pause": v.pause(); break;
      case "seekBy":
        v.currentTime = Math.max(0, Math.min(isFinite(v.duration) ? v.duration : 1e9, v.currentTime + value));
        break;
      case "seekTo": v.currentTime = value; break;
      case "rate": v.playbackRate = value; break;
      case "subs": toggleSubtitles(v); report(true); break;
    }
    return STOP;
  };
})();
