"""Decode local, synthetic VP9 SDR and 10-bit PQ samples on an invisible desktop."""
import argparse
import base64
import json
from pathlib import Path
import subprocess

from practice import evaluate, isolated, until


def sample(hdr):
    colors = (["-pix_fmt", "yuv420p10le", "-profile:v", "2", "-color_primaries", "bt2020",
               "-color_trc", "smpte2084", "-colorspace", "bt2020nc"] if hdr else ["-pix_fmt", "yuv420p"])
    return subprocess.check_output([
        "ffmpeg", "-v", "error", "-nostdin", "-f", "lavfi", "-i", "testsrc2=size=480x270:rate=24",
        "-t", "1", "-an", "-c:v", "libvpx-vp9", "-threads", "2", "-speed", "6",
        *colors, "-f", "webm", "pipe:1"], timeout=30)


def check(browser):
    browser.call("tab.new", url="about:blank")
    page = until(lambda: next((t for t in browser.targets() if t["url"] == "about:blank"
                              and t["type"] == "page"), None))
    for hdr in (False, True):
        data = base64.b64encode(sample(hdr)).decode("ascii")
        result = evaluate(page, """(async () => {
          const v = document.createElement('video');
          v.muted = true;
          v.src = 'data:video/webm;base64,' + %s;
          document.body.append(v);
          const ended = new Promise((resolve, reject) => {
            v.onended = resolve;
            v.onerror = () => reject(new Error(v.error.message));
          });
          await v.play();
          await ended;
          const q = v.getVideoPlaybackQuality();
          v.remove();
          return [v.videoWidth, v.videoHeight, q.totalVideoFrames, q.droppedVideoFrames];
        })()""" % json.dumps(data))
        print("PQ 10-bit" if hdr else "SDR", result)
        if result[:2] != [480, 270] or result[2] <= result[3]:
            raise RuntimeError("No video frames presented")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    args = parser.parse_args()
    with isolated(str(args.exe.resolve()), None, True) as (app, _):
        check(app)
