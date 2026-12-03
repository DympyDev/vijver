---
title: From source
description: Build Vijver yourself with Rust.
---

Vijver is one Rust crate in [`native/`](https://github.com/DympyDev/vijver/tree/main/native), built on [NSH](https://nsh.dev) (Win32, Direct2D and DirectWrite, no WebView). It needs Rust (the MSVC toolchain, with the VS Build Tools' C++ workload) and LLVM for QuickJS (`winget install LLVM.LLVM`).

```powershell
git clone https://github.com/DympyDev/vijver
cd vijver\native
pwsh scripts/nsh.ps1                         # once: NSH at the pinned revision, with Vijver's patches, in .nsh\
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo run                                    # a debug build, logging to the terminal
cargo build --release                        # target\release\vijver.exe (takes several minutes)
```

Windows locks a running `vijver.exe`, so quit Vijver before rebuilding: `vijver ipc app quit`. A build run from a Cargo `target` folder looks for updates but doesn't install them; it updates with git and cargo.

For notifications, register the sparse package against the build folder: `pwsh scripts/identity.ps1` (debug) or `pwsh scripts/identity.ps1 -Release`.

More for development, such as test switches and the code layout, is in [`native/README.md`](https://github.com/DympyDev/vijver/blob/main/native/README.md). This site is in [`site/`](https://github.com/DympyDev/vijver/tree/main/site) (Astro and Starlight): `npm install`, then `npm run dev`.
