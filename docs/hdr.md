# HDR video on Windows

Pellucid lets WebView2 select the video decoder and output for the current display. It leaves Windows HDR settings, color profiles and SDR pages alone. A website chooses which stream it sends. A browser setting cannot make a provider offer an HDR stream or turn SDR footage into HDR.

## Check the playback path

1. Move the Pellucid window onto the screen you want to test. Under **Windows Settings → System → Display**, select that screen and check **Use HDR**. [Microsoft’s HDR settings guide](https://support.microsoft.com/en-us/windows/hardware/display-graphics/hdr-settings-in-windows) covers supported displays and connections.
2. Open **Help and diagnostics** at `pellucid:support`. The HDR section tracks the [display range](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/At-rules/@media/dynamic-range) and [video range](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/At-rules/@media/video-dynamic-range) reported by WebView2. “Unknown” means that no range was reported. It is not proof of SDR.
3. Choose **Check 10-bit decoding** to query [Media Capabilities](https://www.w3.org/TR/media-capabilities/) locally for VP9 Profile 2 and AV1 Main 10 at 1920 × 1080, 30 fps and 8 Mbit/s, requesting Rec. 2020 and PQ. No test video is downloaded, no audio plays and no results are appended to the copied diagnostics. This is a capability estimate. Some runtimes ignore optional color metadata.
4. Use the player’s own statistics to confirm the actual stream. A positive estimate does not guarantee a 4K stream, smooth playback, hardware acceleration or HDR output. Protected content can require additional codecs and DRM support. See [Stream HDR video on Windows](https://support.microsoft.com/en-us/windows/hardware/display-graphics/stream-hdr-video-on-windows).

## Developer verification

Run `python tools/hdr_playback.py --exe path/to/pellucid.exe` with FFmpeg (libvpx-vp9) on PATH and the practice test dependencies installed. It generates silent SDR and 10-bit BT.2020/PQ test patterns locally. The test checks decoded dimensions and playback counters in an isolated WebView2 session. It cannot verify emitted luminance or color accuracy.

On Windows build 26300 with WebView2 159.0.4402.78, both 480 × 270 samples played 24 frames with zero reported drops. All three active Windows outputs were SDR. The capability query reported VP9 and AV1 support, while the video dynamic range query returned unknown.

Run `python tools/hdr.py` from the checkout on a Windows desktop. The read-only probe uses [QueryDisplayConfig](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-querydisplayconfig) and the [Windows SDK display structures](https://github.com/microsoft/win32metadata/blob/main/generation/WinSDK/RecompiledIdlHeaders/um/wingdi.h). It reports each active output without serial numbers or monitor names. Output numbers follow API enumeration order and may differ from Settings. The legacy query only exposes Advanced Color, which cannot reliably distinguish wide gamut from HDR.

For release testing, use the same known HDR stream on an HDR-enabled output and an SDR output. Compare the selected stream, highlights and shadows with Edge on the same display. Move the window between screens and check that diagnostics follow the display. Verify a separate SDR sample and normal page colors. Forcing a color profile in [WebView2 browser flags](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/webview-features-flags) would invalidate the comparison.
