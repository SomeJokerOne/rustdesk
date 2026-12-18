# Adaptive resolution for the Windows Sciter viewer

This RustDesk fork adds adaptive display selection and window handling to the Windows desktop viewer. It retains the upstream [README](README.md) and [licence](LICENCE).

## What changes

- Adaptive resolution chooses among the display modes advertised by the remote display driver as the viewer changes size. Manual resolution selection remains available.
- Window titles use the peer alias, hostname or ID. On Windows the viewer remembers its position and handles maximize and restore across displays.
- The launcher reports confirmed direct sessions separately from ID and relay readiness.
- A new local direct peer can start at Good image quality when there is no saved peer or global override.

## Build the external UI variant

Start at the root of this fork with the submodules initialized. The viewer needs four changes in the pinned `libs/hbb_common` dependency to expose the connected peer address and distinguish a new peer from a loaded configuration. Apply the included patch once to a clean checkout of `rustdesk/hbb_common` at `4aa4ed26519b15ede45ca3fa5b955c687b4cd3ae` before compiling.

```sh
git -C libs/hbb_common apply --check ../../patches/hbb_common.patch
git -C libs/hbb_common apply ../../patches/hbb_common.patch
node res/test-adaptive-resolution.cjs
```

The recorded build used the Rust `nightly-2023-10-13-i686-pc-windows-msvc` toolchain, x86 MSVC build tools, LLVM and the x86 static Windows dependencies. See `Cargo.lock`, `.cargo/config.toml` and `vcpkg.json`. With the required dependencies already cached, the recorded command is

```sh
cargo build --offline --locked --features vram,hwcodec --release --bin rustdesk
```

Use the resulting Windows executable with a compatible Sciter DLL and the matching external `src/ui` directory. Keep these beside `Launch-RustDesk.cmd`. The launcher changes to its own directory before starting the executable.

## Source scope

The source changes track the packaged Windows source snapshot and its external interface. The original executable was built before the final interface edits. The original build environment and complete dependency provenance were not preserved. This source update does not assert byte-for-byte reproduction of that executable. The binary and third-party Sciter DLL are outside this source update.
