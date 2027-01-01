"""Read active Windows display modes without changing them or recording monitor IDs."""
import ctypes as c
import sys


class Path(c.Structure):
    # DISPLAYCONFIG_PATH_INFO. Only the target adapter LUID and ID are needed.
    _fields_ = [("source", c.c_uint32 * 5), ("adapter", c.c_uint32 * 2),
                ("target", c.c_uint32), ("rest", c.c_uint32 * 10)]


class Color(c.Structure):
    _fields_ = [("type", c.c_uint32), ("size", c.c_uint32), ("adapter", c.c_uint32 * 2),
                ("target", c.c_uint32), ("flags", c.c_uint32), ("encoding", c.c_uint32),
                ("bits", c.c_uint32), ("mode", c.c_uint32)]


def describe(user, path):
    # Windows SDK wingdi.h, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2.
    # Older Windows versions have only the generic Advanced Color flags.
    for kind, size in [(15, 36), (9, 32)]:
        info = Color(kind, size, path.adapter, path.target)
        error = user.DisplayConfigGetDeviceInfo(c.byref(info))
        if error:
            continue
        if kind == 15:
            mode = {0: "SDR", 1: "wide color gamut", 2: "HDR"}.get(info.mode, "unknown")
            return (f"mode={mode}, HDR supported={bool(info.flags & 16)}, "
                    f"HDR enabled by user={bool(info.flags & 32)}, bits/channel={info.bits}")
        return (f"Advanced Color supported={bool(info.flags & 1)}, "
                f"enabled={bool(info.flags & 2)}, bits/channel={info.bits}, HDR mode unknown")
    return f"display capabilities unavailable (Windows error {error})"


def main():
    if sys.platform != "win32":
        sys.exit("Windows only.")
    user = c.windll.user32
    active_only = 2
    for _ in range(3):
        count, modes = c.c_uint32(), c.c_uint32()
        error = user.GetDisplayConfigBufferSizes(active_only, c.byref(count), c.byref(modes))
        if error:
            raise c.WinError(error)
        paths = (Path * count.value)()
        # DISPLAYCONFIG_MODE_INFO is 64 bytes. Windows needs this buffer even though we skip the modes.
        data = (c.c_uint64 * (8 * modes.value))()
        error = user.QueryDisplayConfig(active_only, c.byref(count), paths, c.byref(modes), data, None)
        if error == 122:  # A display was added between the two calls.
            continue
        if error:
            raise c.WinError(error)
        for i in range(count.value):
            print(f"Output {i + 1}: {describe(user, paths[i])}")
        if not count.value:
            print("No active output visible to this session.")
        return
    raise c.WinError(122)


if __name__ == "__main__":
    main()
